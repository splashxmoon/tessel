//! A link to a Bambu Lab printer over the local network: find it, watch it,
//! slice for it with Bambu's own profiles, and send it a print.
//!
//! - Discovery only listens: printers announce themselves every few seconds
//!   (SSDP NOTIFY on UDP 2021 and 1990).
//! - Status and commands: MQTT over TLS on port 8883, user `bblp`, password =
//!   the access code on the printer's screen.
//! - Files: FTP over implicit TLS on port 990, same login.
//!
//! Printers use certificates from Bambu's private authority, and new models
//! bring new ones, so the usual checks can't apply. Instead the certificate is
//! pinned: `Link::connect` accepts any certificate only while
//! `Printer::fingerprint` is None; store `Link::fingerprint()` there, and from
//! then on another certificate is refused before the access code is sent.
//!
//! Newer firmware ignores commands from other apps unless Developer Mode is on.
//! Reading the status works without it.

use crate::slicer::Settings;
use flate2::{Crc, read::DeflateDecoder};
use ring::{digest, signature as sig};
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{ClientConfig, ClientConnection, DigitallySignedStruct, SignatureScheme, StreamOwned};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::collections::BTreeMap;
use std::fs;
use std::io::{ErrorKind, Read, Write};
use std::net::{IpAddr, Ipv4Addr, SocketAddr, TcpStream, ToSocketAddrs};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

const DEV_MODE: &str = "The printer refused the command because Developer Mode is off. On the printer's screen open Settings, then the WLAN (network) page, turn on LAN Only Mode, then turn on Developer Mode just below it, and try again. If Developer Mode isn't there, update the printer's firmware first.";
const WRONG_CODE: &str = "The printer refused the access code. Read it again on the printer's screen (Settings, then WLAN or LAN Only Mode) and type it exactly as shown: it changes when LAN Only Mode is switched or the code is refreshed.";
const CHANGED: &str = "This printer's security certificate is not the one Tessel saved when you added it, so Tessel stopped before sending the access code. If you have just reset the printer or replaced its main board, remove the printer in Tessel and add it again. If not, another device may be using the printer's address: check the IP address on the printer's screen.";

/// A printer the person has added. `access_code` is a secret: this type has no
/// `Debug` on purpose, so it can't end up in a log.
#[derive(Clone, Serialize, Deserialize, Default)]
pub struct Printer {
    pub name: String,
    pub ip: String,
    pub serial: String,
    /// The readable name: "A1", "A1 mini", "P1S", "X1 Carbon"…
    pub model: String,
    pub access_code: String,
    /// SHA-256 of the printer's certificate, in hex, from `Link::fingerprint`.
    pub fingerprint: Option<String>,
    pub mqtt_port: Option<u16>,
    pub ftps_port: Option<u16>,
}

#[derive(Clone, Serialize, Default)]
pub struct Status {
    pub online: bool,
    /// "idle", "preparing", "printing", "paused", "finished", "failed"; empty
    /// until the printer has said.
    pub state: String,
    pub percent: i64,
    pub minutes_left: i64,
    pub layer: i64,
    pub layers: i64,
    pub nozzle: f64,
    pub nozzle_target: f64,
    pub bed: f64,
    pub bed_target: f64,
    pub file: String,
    /// Something for the person to act on, or empty.
    pub error: String,
    pub ams: Vec<Tray>,
    /// What the spool holder is set to, or empty.
    pub spool: String,
    /// The nozzle the printer says it has, mm; 0 until it has said.
    pub nozzle_size: f64,
    /// Seconds since it was last heard from.
    pub heard: u64,
}

/// One AMS slot. An empty slot has no material and no colour.
#[derive(Clone, Serialize, Default)]
pub struct Tray {
    /// 0-based across all AMS units; a single-spool AMS HT is 128 and up, as
    /// the printer itself numbers it.
    pub slot: i64,
    pub material: String,
    pub color: String,
}

// ---------------------------------------------------------------- models

/// Bambu's internal code and readable name of each printer.
const MODELS: [(&str, &str); 19] = [
    ("BL-P001", "X1 Carbon"),
    ("3DPrinter-X1-Carbon", "X1 Carbon"),
    ("BL-P002", "X1"),
    ("3DPrinter-X1", "X1"),
    ("C13", "X1E"),
    ("C11", "P1P"),
    ("C12", "P1S"),
    ("N7", "P2S"),
    ("N11", "P3C"),
    ("N1", "A1 mini"),
    ("N2S", "A1"),
    ("N9", "A2L"),
    ("O1D", "H2D"),
    ("O1E", "H2D Pro"),
    ("O1S", "H2S"),
    ("O1C", "H2C"),
    ("O1C2", "H2C"),
    ("N10", "H3C"),
    ("N6", "X2D"),
];

/// Any way of writing a model ("Bambu Lab P1S", "p1s", "C12", "X1C") as its
/// readable name.
fn model_name(s: &str) -> Option<&'static str> {
    let squash = |s: &str| s.to_lowercase().replace([' ', '-', '_'], "");
    let s = squash(s);
    let s = s.strip_prefix("bambulab").unwrap_or(&s);
    if s == "x1c" {
        return Some("X1 Carbon");
    }
    MODELS
        .iter()
        .find(|(code, name)| squash(code) == s || squash(name) == s)
        .map(|m| m.1)
}

// ---------------------------------------------------------------- discovery

/// Listens for printers on the local network for `seconds`. Sends nothing.
/// The access code is left empty: only the printer's screen shows it.
pub fn discover(seconds: f32) -> Result<Vec<Printer>, String> {
    discover_on(&[2021, 1990], seconds)
}

#[doc(hidden)]
pub fn discover_on(ports: &[u16], seconds: f32) -> Result<Vec<Printer>, String> {
    use socket2::{Domain, Protocol, Socket, Type};
    let open = |port: u16| -> std::io::Result<std::net::UdpSocket> {
        let s = Socket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP))?;
        // Bambu Studio may be listening on the same port.
        s.set_reuse_address(true)?;
        #[cfg(unix)]
        s.set_reuse_port(true)?;
        s.bind(&SocketAddr::from((Ipv4Addr::UNSPECIFIED, port)).into())?;
        // Announcements also come as broadcasts, so this one may fail.
        let _ = s.join_multicast_v4(&Ipv4Addr::new(239, 255, 255, 250), &Ipv4Addr::UNSPECIFIED);
        s.set_read_timeout(Some(Duration::from_millis(50)))?;
        Ok(s.into())
    };
    let (mut socks, mut why) = (Vec::new(), String::new());
    for &p in ports {
        match open(p) {
            Ok(s) => socks.push(s),
            Err(e) => why = e.to_string(),
        }
    }
    if socks.is_empty() {
        return Err(format!(
            "Tessel couldn't listen for printers on this network ({why}). Close other 3D printing apps and try again, or add the printer by the IP address on its screen."
        ));
    }
    let seconds = if seconds.is_finite() {
        seconds.clamp(0.2, 120.0)
    } else {
        5.0
    };
    let end = Instant::now() + Duration::from_secs_f32(seconds);
    let (mut found, mut buf) = (BTreeMap::new(), [0u8; 4096]);
    while Instant::now() < end {
        for s in &socks {
            if let Ok((n, _)) = s.recv_from(&mut buf)
                && let Some(p) = parse_announcement(&buf[..n])
            {
                found.insert(p.serial.clone(), p);
            }
        }
    }
    Ok(found.into_values().collect())
}

/// Reads one announcement, or None if it isn't from a Bambu printer.
#[doc(hidden)]
pub fn parse_announcement(packet: &[u8]) -> Option<Printer> {
    let text = String::from_utf8_lossy(packet);
    let h: BTreeMap<String, &str> = text
        .lines()
        .skip(1)
        .filter_map(|l| l.split_once(':'))
        .map(|(k, v)| (k.trim().to_lowercase(), v.trim()))
        .collect();
    let get = |k: &str| h.get(k).copied().unwrap_or("");
    let kind = if get("nt").is_empty() {
        get("st")
    } else {
        get("nt")
    };
    if !kind.starts_with("urn:bambulab-com:device:3dprinter") {
        return None;
    }
    // "192.168.1.20" on real printers; tolerate a full address.
    let ip = get("location")
        .trim_start_matches("http://")
        .split([':', '/'])
        .next()?;
    ip.parse::<Ipv4Addr>().ok()?;
    let serial = get("usn");
    if !good_serial(serial) {
        return None;
    }
    let code = get("devmodel.bambu.com");
    let model = model_name(code).unwrap_or(code).to_string();
    let name = match get("devname.bambu.com") {
        "" => format!("Bambu Lab {model}"),
        n => n.to_string(),
    };
    Some(Printer {
        name,
        ip: ip.into(),
        serial: serial.into(),
        model,
        ..Default::default()
    })
}

fn good_serial(s: &str) -> bool {
    (6..=32).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
}

// ---------------------------------------------------------------- pinned TLS

type Tls = StreamOwned<ClientConnection, TcpStream>;

fn hex(b: &[u8]) -> String {
    b.iter().map(|b| format!("{b:02x}")).collect()
}

/// Checks the certificate against the saved fingerprint, and that the printer
/// really holds that certificate's key.
#[derive(Debug)]
struct Pin {
    want: Option<String>,
    seen: Mutex<Option<String>>,
}

impl ServerCertVerifier for Pin {
    fn verify_server_cert(
        &self,
        cert: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        let got = hex(digest::digest(&digest::SHA256, cert).as_ref());
        let ok = self.want.as_ref().is_none_or(|w| *w == got);
        *lock(&self.seen) = Some(got);
        if ok {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("the certificate changed".into()))
        }
    }
    fn verify_tls12_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        use SignatureScheme as S;
        let bad = |why: &str| rustls::Error::General(why.into());
        let alg: &dyn sig::VerificationAlgorithm = match dss.scheme {
            S::RSA_PKCS1_SHA256 => &sig::RSA_PKCS1_2048_8192_SHA256,
            S::RSA_PKCS1_SHA384 => &sig::RSA_PKCS1_2048_8192_SHA384,
            S::RSA_PKCS1_SHA512 => &sig::RSA_PKCS1_2048_8192_SHA512,
            S::RSA_PSS_SHA256 => &sig::RSA_PSS_2048_8192_SHA256,
            S::RSA_PSS_SHA384 => &sig::RSA_PSS_2048_8192_SHA384,
            S::RSA_PSS_SHA512 => &sig::RSA_PSS_2048_8192_SHA512,
            S::ECDSA_NISTP256_SHA256 => &sig::ECDSA_P256_SHA256_ASN1,
            S::ECDSA_NISTP384_SHA384 => &sig::ECDSA_P384_SHA384_ASN1,
            _ => return Err(bad("unknown signature type")),
        };
        // Read here rather than with webpki, which rejects old (v1) and
        // otherwise unusual certificates that printers may carry.
        let key = public_key(cert).ok_or_else(|| bad("unreadable certificate"))?;
        sig::UnparsedPublicKey::new(alg, key)
            .verify(message, dss.signature())
            .map(|()| HandshakeSignatureValid::assertion())
            .map_err(|_| bad("the printer couldn't prove its identity"))
    }
    fn verify_tls13_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.3 is never offered".into()))
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        use SignatureScheme as S;
        vec![
            S::RSA_PKCS1_SHA256,
            S::RSA_PSS_SHA256,
            S::ECDSA_NISTP256_SHA256,
            S::RSA_PKCS1_SHA384,
            S::RSA_PSS_SHA384,
            S::ECDSA_NISTP384_SHA384,
            S::RSA_PKCS1_SHA512,
            S::RSA_PSS_SHA512,
        ]
    }
}

/// The key bits inside an X.509 certificate.
fn public_key(cert: &[u8]) -> Option<&[u8]> {
    fn tlv(d: &[u8]) -> Option<(u8, &[u8], &[u8])> {
        let (&tag, d) = d.split_first()?;
        let (&n, d) = d.split_first()?;
        let (len, d) = if n < 0x80 {
            (n as usize, d)
        } else {
            let (l, d) = d.split_at_checked((n & 0x7F) as usize)?;
            if l.is_empty() || l.len() > 4 {
                return None;
            }
            (l.iter().fold(0, |a, b| a << 8 | *b as usize), d)
        };
        let (body, rest) = d.split_at_checked(len)?;
        Some((tag, body, rest))
    }
    let mut d = tlv(tlv(cert)?.1)?.1;
    if d.first() == Some(&0xA0) {
        d = tlv(d)?.2; // the version, absent in v1
    }
    for _ in 0..5 {
        d = tlv(d)?.2; // serial, algorithm, issuer, validity, subject
    }
    let (_, bits, _) = tlv(tlv(tlv(d)?.1)?.2)?;
    bits.strip_prefix(&[0])
}

/// One printer's TLS settings. Connections sharing it can resume each other's
/// session, which some printers insist on for FTP data.
struct Dialer {
    ip: String,
    serial: String,
    pin: Arc<Pin>,
    config: Arc<ClientConfig>,
}

impl Dialer {
    fn new(p: &Printer, want: Option<String>) -> Result<Dialer, String> {
        let want = want
            .map(|f| f.to_lowercase().replace([':', ' '], ""))
            .filter(|f| !f.is_empty());
        let pin = Arc::new(Pin {
            want,
            seen: Mutex::new(None),
        });
        // TLS 1.2 only: every model speaks it, and the P2S never answers a
        // greeting that offers 1.3.
        #[allow(deprecated)] // for lacking post-quantum keys, which TLS 1.2 can't use anyway
        let provider = rustls::crypto::ring::default_provider();
        let config = ClientConfig::builder_with_provider(Arc::new(provider))
            .with_protocol_versions(&[&rustls::version::TLS12])
            .map_err(|e| e.to_string())?
            .dangerous()
            .with_custom_certificate_verifier(pin.clone())
            .with_no_client_auth();
        Ok(Dialer {
            ip: p.ip.trim().into(),
            serial: p.serial.trim().to_uppercase(),
            pin,
            config: Arc::new(config),
        })
    }

    fn tcp(&self, port: u16) -> Result<TcpStream, String> {
        let ip = &self.ip;
        let addr = (ip.as_str(), port)
            .to_socket_addrs()
            .ok()
            .and_then(|mut a| a.next())
            .ok_or_else(|| format!("\"{ip}\" isn't a printer address. Type the IP address shown on the printer's screen, such as 192.168.1.20."))?;
        let s = TcpStream::connect_timeout(&addr, Duration::from_secs(6)).map_err(|e| {
            if e.kind() == ErrorKind::ConnectionRefused {
                format!("Something answers at {ip}, but it doesn't accept a printer connection. Check that this is the IP address on the printer's screen, and turn on LAN Only Mode there (Settings, then WLAN).")
            } else {
                format!("No printer answers at {ip}. Check that it is on, that it is on the same network as this computer, and that its screen still shows this IP address.{}",
                    if cfg!(target_os = "macos") { " On a Mac, also allow Tessel in System Settings, Privacy & Security, Local Network." } else { "" })
            }
        })?;
        let _ = s.set_nodelay(true);
        let _ = s.set_read_timeout(Some(Duration::from_secs(10)));
        let _ = s.set_write_timeout(Some(Duration::from_secs(30)));
        Ok(s)
    }

    fn tls(&self, mut tcp: TcpStream) -> Result<Tls, String> {
        let name = ServerName::try_from(self.serial.clone())
            .or_else(|_| self.ip.parse::<IpAddr>().map(ServerName::from))
            .unwrap_or(ServerName::from(IpAddr::V4(Ipv4Addr::LOCALHOST)));
        let mut c = ClientConnection::new(self.config.clone(), name).map_err(|e| e.to_string())?;
        while c.is_handshaking() {
            if let Err(e) = c.complete_io(&mut tcp) {
                let seen = lock(&self.pin.seen).clone();
                if self.pin.want.is_some() && seen.is_some() && seen != self.pin.want {
                    return Err(CHANGED.into());
                }
                return Err(format!(
                    "The printer at {} answered but a secure connection couldn't be made ({e}). Turn the printer off and on, close other apps that are connected to it, and try again.",
                    self.ip
                ));
            }
        }
        Ok(StreamOwned::new(c, tcp))
    }

    fn dial(&self, port: u16) -> Result<Tls, String> {
        self.tls(self.tcp(port)?)
    }
}

// ---------------------------------------------------------------- MQTT

fn packet(kind: u8, body: &[u8]) -> Vec<u8> {
    let (mut out, mut n) = (vec![kind], body.len());
    loop {
        let b = (n % 128) as u8;
        n /= 128;
        out.push(if n > 0 { b | 128 } else { b });
        if n == 0 {
            break;
        }
    }
    out.extend(body);
    out
}

fn text(s: &str) -> Vec<u8> {
    let mut v = (s.len() as u16).to_be_bytes().to_vec();
    v.extend(s.as_bytes());
    v
}

/// Takes one whole packet off the front of `buf`, if there is one.
fn unpack(buf: &mut Vec<u8>) -> Result<Option<(u8, Vec<u8>)>, String> {
    let (mut n, mut at) = (0usize, 1);
    loop {
        let Some(&b) = buf.get(at) else {
            return Ok(None);
        };
        n |= ((b & 127) as usize) << (7 * (at - 1));
        at += 1;
        if b < 128 {
            break;
        }
        if at > 4 {
            return Err("The printer sent something Tessel can't read.".into());
        }
    }
    if buf.len() < at + n {
        return Ok(None);
    }
    let kind = buf[0];
    let body = buf[at..at + n].to_vec();
    buf.drain(..at + n);
    Ok(Some((kind, body)))
}

struct Mqtt {
    tls: Tls,
    buf: Vec<u8>,
    heard: Instant,
}

impl Mqtt {
    /// Connects, logs in and subscribes to the printer's reports.
    fn open(d: &Dialer, port: u16, code: &str) -> Result<Mqtt, String> {
        let tls = d.dial(port)?;
        let _ = tls.sock.set_read_timeout(Some(Duration::from_millis(100)));
        let mut m = Mqtt {
            tls,
            buf: Vec::new(),
            heard: Instant::now(),
        };
        let mut body = text("MQTT");
        body.extend([4, 0xC2, 0, 60]); // 3.1.1, user + password + clean session, 60 s
        body.extend(text(&format!("tessel-{:x}", unique())));
        body.extend(text("bblp"));
        body.extend(text(code));
        m.write(&packet(0x10, &body))?;
        // Some brokers just hang up on a bad login.
        let answer = m
            .wait(0x20)
            .map_err(|e| e.unwrap_or_else(|| WRONG_CODE.into()))?;
        match answer.get(1) {
            Some(0) => {}
            Some(4 | 5) => return Err(WRONG_CODE.into()),
            _ => return Err("The printer isn't accepting connections right now. Close other apps that are connected to it, wait a minute and try again.".into()),
        }
        let serial = &d.serial;
        let mut body = vec![0, 1];
        body.extend(text(&format!("device/{serial}/report")));
        body.push(0);
        m.write(&packet(0x82, &body))?;
        let wrong = format!(
            "The printer accepted the access code but not the serial number {serial}. Check the serial number on the printer's screen (Settings, then Device)."
        );
        let answer = m
            .wait(0x90)
            .map_err(|e| e.unwrap_or_else(|| wrong.clone()))?;
        if answer.get(2).is_none_or(|c| *c >= 128) {
            return Err(wrong);
        }
        m.publish(
            serial,
            &json!({"info": {"sequence_id": "1", "command": "get_version"}}),
        )?;
        m.publish(serial, &json!({"pushing": {"sequence_id": "2", "command": "pushall", "version": 1, "push_target": 1}}))?;
        Ok(m)
    }

    fn write(&mut self, b: &[u8]) -> Result<(), String> {
        self.tls
            .write_all(b)
            .and_then(|()| self.tls.flush())
            .map_err(|_| "The connection to the printer was lost.".to_string())
    }

    fn publish(&mut self, serial: &str, v: &Value) -> Result<(), String> {
        let mut body = text(&format!("device/{serial}/request"));
        body.extend(v.to_string().as_bytes());
        self.write(&packet(0x30, &body))
    }

    /// The next packet, None if nothing came in the last moment, Err when the
    /// connection is gone.
    fn next(&mut self) -> Result<Option<(u8, Vec<u8>)>, String> {
        if let Some(p) = unpack(&mut self.buf)? {
            return Ok(Some(p));
        }
        let mut b = [0u8; 16384];
        match self.tls.read(&mut b) {
            Ok(n) if n > 0 => {
                self.heard = Instant::now();
                self.buf.extend(&b[..n]);
                unpack(&mut self.buf)
            }
            Err(e)
                if matches!(
                    e.kind(),
                    ErrorKind::WouldBlock | ErrorKind::TimedOut | ErrorKind::Interrupted
                ) =>
            {
                Ok(None)
            }
            _ => Err("The connection to the printer was lost.".into()),
        }
    }

    /// Waits for an answer of this kind; Err(None) if the printer hung up.
    fn wait(&mut self, kind: u8) -> Result<Vec<u8>, Option<String>> {
        let end = Instant::now() + Duration::from_secs(10);
        while Instant::now() < end {
            match self.next() {
                Ok(Some((k, body))) if k & 0xF0 == kind => return Ok(body),
                Ok(_) => {}
                Err(_) => return Err(None),
            }
        }
        Err(Some(
            "The printer stopped answering. Turn it off and on, then try again.".into(),
        ))
    }
}

// ---------------------------------------------------------------- the link

#[derive(Default)]
struct State {
    online: bool,
    closed: bool,
    /// The printer's `print` object, partial updates merged in.
    print: Value,
    heard: Option<Instant>,
    /// The model name the printer gives itself.
    product: Option<&'static str>,
    /// Answers to our commands, by sequence number.
    answers: BTreeMap<String, Value>,
    /// Why the link gave up for good.
    note: String,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    changed: Condvar,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

fn unique() -> u64 {
    static N: AtomicU64 = AtomicU64::new(0);
    let t = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos() as u64;
    (t ^ (std::process::id() as u64) << 40).wrapping_add(N.fetch_add(1, Ordering::Relaxed))
}

/// A live connection to one printer. It keeps itself up to date and reconnects
/// by itself after a network hiccup; dropping it disconnects.
pub struct Link {
    serial: String,
    fingerprint: String,
    shared: Arc<Shared>,
    queue: Sender<Value>,
    sequence: AtomicU64,
}

impl Link {
    /// Connects and waits for the first status. With `p.fingerprint` None any
    /// certificate is accepted once: save `fingerprint()` in the printer.
    pub fn connect(p: &Printer) -> Result<Link, String> {
        let first = Dialer::new(p, p.fingerprint.clone())?;
        if !good_serial(&first.serial) {
            return Err("The serial number doesn't look right. It is on the printer's screen (Settings, then Device): 15 letters and digits.".into());
        }
        if p.access_code.trim().is_empty() {
            return Err("Enter the printer's access code. It is on the printer's screen: Settings, then WLAN or LAN Only Mode.".into());
        }
        let port = p.mqtt_port.unwrap_or(8883);
        let mqtt = Mqtt::open(&first, port, p.access_code.trim())?;
        let fingerprint = lock(&first.pin.seen).clone().unwrap_or_default();
        // From here on only this certificate will do.
        let dialer = Dialer::new(p, Some(fingerprint.clone()))?;
        let (serial, code) = (dialer.serial.clone(), p.access_code.trim().to_string());
        let shared = Arc::new(Shared::default());
        lock(&shared.state).online = true;
        let (queue, orders) = channel();
        let s = shared.clone();
        thread::Builder::new()
            .name("printer".into())
            .spawn(move || serve(mqtt, &dialer, port, &code, &s, &orders))
            .map_err(|e| e.to_string())?;
        let link = Link {
            serial,
            fingerprint,
            shared,
            queue,
            sequence: AtomicU64::new(1_000_000 + unique() % 1_000_000_000),
        };
        let ready = link.wait(Duration::from_secs(12), |s| {
            (!s.print.is_null() || !s.online).then_some(s.online)
        });
        match ready {
            Some(true) => Ok(link),
            _ => Err(format!(
                "The printer accepted the access code but sends no status for serial number {}. Check the serial number on the printer's screen (Settings, then Device). If it is right, turn the printer off and on.",
                link.serial
            )),
        }
    }

    pub fn status(&self) -> Status {
        read_status(&lock(&self.shared.state))
    }

    /// SHA-256 of the certificate the printer showed, in hex.
    pub fn fingerprint(&self) -> String {
        self.fingerprint.clone()
    }

    pub fn pause(&self) -> Result<(), String> {
        self.order(json!({"command": "pause", "param": ""}), &["PAUSE"])
    }

    pub fn resume(&self) -> Result<(), String> {
        self.order(json!({"command": "resume", "param": ""}), &["RUNNING"])
    }

    /// Ends the print for good.
    pub fn stop(&self) -> Result<(), String> {
        self.order(
            json!({"command": "stop", "param": ""}),
            &["FAILED", "IDLE", "FINISH"],
        )
    }

    fn wait<T>(&self, time: Duration, mut done: impl FnMut(&mut State) -> Option<T>) -> Option<T> {
        let end = Instant::now() + time;
        let mut s = lock(&self.shared.state);
        loop {
            if let Some(v) = done(&mut s) {
                return Some(v);
            }
            let left = end.checked_duration_since(Instant::now())?;
            s = self
                .shared
                .changed
                .wait_timeout(s, left)
                .unwrap_or_else(|e| e.into_inner())
                .0;
        }
    }

    /// What stands in the way of a print, before any time goes into slicing
    /// it: `wants` is each filament's kind and AMS slot, `used` the ones that
    /// are needed.
    pub fn look(
        &self,
        p: &Printer,
        nozzle: Option<f64>,
        wants: &[(String, Option<i64>)],
        used: &[usize],
    ) -> Look {
        let mut out = Look::default();
        let not = [self.check_ready(), free(self)];
        out.stop
            .extend(not.into_iter().filter_map(Result::err).take(1));
        let (print, product, late) = {
            let s = lock(&self.shared.state);
            let late = s.heard.map_or(0, |t| t.elapsed().as_secs());
            (s.print.clone(), s.product, late)
        };
        if let (Some(own), Some(said)) = (product, model_name(&p.model))
            && own != said
        {
            out.stop.push(format!("This printer is a {own}, but it is set up in Tessel as a {said}. Correct that first."));
        }
        if let (Some(a), Some(b)) = (nozzle, num(&print["nozzle_diameter"]))
            && (a - b).abs() > 0.01
        {
            out.stop.push(wrong_nozzle(a, b));
        }
        let trays = read_trays(&print);
        for i in used {
            let Some((kind, slot)) = wants.get(*i) else {
                continue;
            };
            match slot {
                Some(s) => out.stop.extend(tray_fits(&trays, *s, kind).err()),
                None if used.len() > 1 => out.stop.push(format!("Choose the AMS slot that holds the {kind}. A print of several filaments cannot take one from the spool holder.")),
                None => {
                    let held = word(&print["vt_tray"], "tray_type");
                    if !held.is_empty() && !held.eq_ignore_ascii_case(kind) {
                        out.warn.push(format!("The printer says the spool holder has {held}, and this print is for {kind}."));
                    }
                }
            }
        }
        if late > 60 && out.stop.is_empty() {
            out.warn.push(format!(
                "The printer was last heard from {late} seconds ago."
            ));
        }
        out
    }

    fn check_ready(&self) -> Result<(), String> {
        let s = lock(&self.shared.state);
        if !s.online {
            return Err(if s.note.is_empty() {
                "The printer isn't connected right now. Check that it is on and on the same network, then try again.".into()
            } else {
                s.note.clone()
            });
        }
        if locked(&s.print) {
            Err(DEV_MODE.into())
        } else {
            Ok(())
        }
    }

    /// Sends a command and waits until the printer confirms it, by answering or
    /// by moving to one of `states`.
    fn order(&self, mut command: Value, states: &[&str]) -> Result<(), String> {
        self.check_ready()?;
        let id = self.sequence.fetch_add(1, Ordering::Relaxed).to_string();
        command["sequence_id"] = json!(id);
        let (before, refused) = {
            let s = lock(&self.shared.state);
            (word(&s.print, "gcode_state"), refusal(&s.print))
        };
        self.queue
            .send(json!({"print": command}))
            .map_err(|_| "The printer isn't connected.")?;
        self.wait(Duration::from_secs(15), |s| {
            if let Some(a) = s.answers.remove(&id) {
                let result = word(&a, "result");
                if result.is_empty() || result.eq_ignore_ascii_case("success") {
                    return Some(Ok(()));
                }
                let reason = word(&a, "reason");
                return Some(Err(if reason.to_lowercase().contains("verif") {
                    DEV_MODE.into()
                } else {
                    format!("The printer refused the command{}. Look at the printer's screen for what it needs.",
                        if reason.is_empty() { String::new() } else { format!(" ({reason})") })
                }));
            }
            if !refused && refusal(&s.print) {
                return Some(Err(DEV_MODE.into()));
            }
            let now = word(&s.print, "gcode_state");
            if now != before && states.contains(&now.as_str()) {
                return Some(Ok(()));
            }
            (!s.online).then(|| Err("The connection dropped before the printer confirmed. Look at the printer before trying again: it may have received the command.".into()))
        })
        .unwrap_or_else(|| Err("The printer didn't confirm the command. Look at the printer before trying again: it may have received it.".into()))
    }
}

/// What was found before a print: things that stop it, and things to know.
#[derive(Default, Debug)]
pub struct Look {
    pub stop: Vec<String>,
    pub warn: Vec<String>,
}

fn wrong_nozzle(file: f64, own: f64) -> String {
    format!(
        "This file was sliced for a {file} mm nozzle, but the printer says it has a {own} mm one. Fit the {file} mm nozzle, or correct the nozzle size on the printer's screen."
    )
}

/// The AMS unit and place of a slot, if what it holds is what is wanted.
fn tray_fits(trays: &[Tray], slot: i64, material: &str) -> Result<(i64, i64), String> {
    let shown = slot + 1;
    let tray = trays
        .iter()
        .find(|t| t.slot == slot)
        .filter(|t| !t.material.is_empty())
        .ok_or_else(|| format!("AMS slot {shown} is empty, or its filament isn't set. Load it, set the material on the printer's screen, or choose another slot."))?;
    if !material.is_empty() && !tray.material.eq_ignore_ascii_case(material) {
        return Err(format!(
            "This file was sliced for {material}, but AMS slot {shown} holds {}. Choose another slot, or slice again for {}.",
            tray.material, tray.material
        ));
    }
    match slot {
        0..16 => Ok((slot / 4, slot % 4)),
        128..136 => Ok((slot, 0)),
        _ => Err("Tessel can't start prints from this kind of filament unit yet. Send the file without starting it, then start it on the printer's screen.".into()),
    }
}

impl Drop for Link {
    fn drop(&mut self) {
        lock(&self.shared.state).closed = true;
    }
}

/// The link's own thread: keeps one connection going until the link is dropped.
fn serve(mut mqtt: Mqtt, d: &Dialer, port: u16, code: &str, s: &Shared, orders: &Receiver<Value>) {
    loop {
        let mut pinged = Instant::now();
        loop {
            if lock(&s.state).closed {
                let _ = mqtt.write(&packet(0xE0, &[]));
                return;
            }
            let mut sent = Ok(());
            while let Ok(v) = orders.try_recv() {
                sent = sent.and_then(|()| mqtt.publish(&d.serial, &v));
            }
            if pinged.elapsed() > Duration::from_secs(20) {
                pinged = Instant::now();
                sent = sent.and_then(|()| mqtt.write(&packet(0xC0, &[])));
            }
            match sent.and_then(|()| mqtt.next()) {
                Ok(Some((k, body))) if k & 0xF0 == 0x30 => {
                    if let Some(v) = payload(k, &body) {
                        take(&mut lock(&s.state), v);
                        s.changed.notify_all();
                    }
                }
                Ok(_) if mqtt.heard.elapsed() > Duration::from_secs(60) => break,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        lock(&s.state).online = false;
        s.changed.notify_all();
        let mut pause = 2;
        mqtt = loop {
            for _ in 0..pause * 10 {
                if lock(&s.state).closed {
                    return;
                }
                thread::sleep(Duration::from_millis(100));
            }
            match Mqtt::open(d, port, code) {
                Ok(m) => break m,
                Err(e) if e == CHANGED || e == WRONG_CODE => {
                    lock(&s.state).note = e;
                    return;
                }
                Err(_) => pause = (pause * 2).min(60),
            }
        };
        // An order given while offline must not reach the printer later.
        while orders.try_recv().is_ok() {}
        lock(&s.state).online = true;
        s.changed.notify_all();
    }
}

fn payload(kind: u8, body: &[u8]) -> Option<Value> {
    let topic = u16::from_be_bytes([*body.first()?, *body.get(1)?]) as usize;
    let skip = 2 + topic + if kind & 6 > 0 { 2 } else { 0 };
    serde_json::from_slice(body.get(skip..)?).ok()
}

/// Takes in one report from the printer.
fn take(s: &mut State, mut v: Value) {
    s.heard = Some(Instant::now());
    if let Some(modules) = v["info"]["module"].as_array() {
        s.product = modules
            .iter()
            .find_map(|m| model_name(m["product_name"].as_str()?))
            .or(s.product);
    }
    let print = v["print"].take();
    if !print.is_object() {
        return;
    }
    match print["command"].as_str() {
        None | Some("push_status") => merge(&mut s.print, print),
        Some(_) if print.get("result").is_some() => {
            if s.answers.len() > 50 {
                s.answers.clear();
            }
            s.answers.insert(word(&print, "sequence_id"), print);
        }
        _ => {}
    }
}

/// P1 and A1 printers send only what changed. AMS units and slots are matched
/// by their id, and a slot that comes with nothing but its id is now empty.
fn merge(old: &mut Value, new: Value) {
    match (old, new) {
        (Value::Object(o), Value::Object(n)) => {
            for (k, v) in n {
                merge(o.entry(k).or_insert(Value::Null), v);
            }
        }
        (Value::Array(o), Value::Array(n))
            if !n.is_empty() && n.iter().all(|v| v.get("id").is_some()) =>
        {
            for v in n {
                let bare = |m: &Map<String, Value>| m.keys().all(|k| k == "id" || k == "state");
                match o.iter_mut().find(|x| x["id"] == v["id"]) {
                    Some(x) if v.as_object().is_some_and(bare) => *x = v,
                    Some(x) => merge(x, v),
                    None => o.push(v),
                }
            }
        }
        (o, n) => *o = n,
    }
}

/// Printers send numbers as numbers or as text, depending on the model.
fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())
}

fn word(v: &Value, key: &str) -> String {
    match &v[key] {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        v => v.to_string(),
    }
}

/// Whether the printer says it only takes signed commands (Developer Mode off).
fn locked(print: &Value) -> bool {
    u64::from_str_radix(&word(print, "fun"), 16).is_ok_and(|f| f & 0x2000_0000 != 0)
}

/// Whether the printer shows "MQTT command verification failed".
fn refusal(print: &Value) -> bool {
    word(print, "print_error") == 0x0502_4007u32.to_string()
        || alerts(print).contains(&(0x0500_0500, 0x0001_0007))
}

fn alerts(print: &Value) -> Vec<(u32, u32)> {
    let part = |v: &Value| num(v).unwrap_or(0.0) as u32;
    let list = print["hms"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    list.iter()
        .map(|h| (part(&h["attr"]), part(&h["code"])))
        .collect()
}

fn read_status(s: &State) -> Status {
    let p = &s.print;
    let n = |k: &str| num(&p[k]).unwrap_or(0.0);
    let state = match word(p, "gcode_state").as_str() {
        "RUNNING" => "printing",
        "PAUSE" => "paused",
        "PREPARE" | "SLICING" | "INIT" => "preparing",
        "FINISH" => "finished",
        "FAILED" => "failed",
        "IDLE" => "idle",
        _ => "",
    };
    let file = Some(word(p, "subtask_name"))
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| {
            word(p, "gcode_file")
                .rsplit('/')
                .next()
                .unwrap_or_default()
                .to_string()
        });
    Status {
        online: s.online,
        state: state.into(),
        percent: n("mc_percent") as i64,
        minutes_left: n("mc_remaining_time") as i64,
        layer: n("layer_num") as i64,
        layers: n("total_layer_num") as i64,
        nozzle: n("nozzle_temper"),
        nozzle_target: n("nozzle_target_temper"),
        bed: n("bed_temper"),
        bed_target: n("bed_target_temper"),
        file,
        error: if s.note.is_empty() {
            read_error(p)
        } else {
            s.note.clone()
        },
        ams: read_trays(p),
        spool: word(&p["vt_tray"], "tray_type"),
        nozzle_size: n("nozzle_diameter"),
        heard: s.heard.map_or(0, |t| t.elapsed().as_secs()),
    }
}

fn read_error(p: &Value) -> String {
    if refusal(p) {
        return DEV_MODE.into();
    }
    let e = num(&p["print_error"]).unwrap_or(0.0) as u32;
    let known = match e {
        // The person cancelled it.
        0 | 0x0300_400C | 0x0500_400E => "",
        0x0300_8000 | 0x0300_8001 => "The print was paused at the printer.",
        0x0300_8003 => {
            "The printer's camera saw the print coming loose (\"spaghetti\"). Check it, then resume or stop."
        }
        0x0300_8004 | 0x0700_8011 | 0x07FF_8011 => {
            "The filament has run out. Load more, then resume."
        }
        0x0500_4037 => {
            "This file was sliced for another printer model. Slice it again for this one."
        }
        0x0700_8006 | 0x0700_8010 => {
            "The AMS can't feed the filament. Check for a tangled or stuck spool."
        }
        _ => &format!(
            "The printer reports error {:04X}-{:04X}. Its screen says what to do, or search for that code on wiki.bambulab.com.",
            e >> 16,
            e & 0xFFFF
        ),
    };
    if e != 0 {
        return known.to_string();
    }
    // Severity is the code's upper half: 1 fatal, 2 serious, then only advice.
    match alerts(p)
        .iter()
        .find(|(_, code)| matches!(code >> 16, 1 | 2))
    {
        Some((a, c)) => format!(
            "The printer reports problem {:04X}-{:04X}-{:04X}-{:04X}. Its screen says what to do, or search for that code on wiki.bambulab.com.",
            a >> 16,
            a & 0xFFFF,
            c >> 16,
            c & 0xFFFF
        ),
        None => String::new(),
    }
}

fn read_trays(p: &Value) -> Vec<Tray> {
    let bits = |k: &str| u64::from_str_radix(&word(&p["ams"], k), 16).ok();
    let (units, spools) = (bits("ams_exist_bits"), bits("tray_exist_bits"));
    let gone = |bits: Option<u64>, i: i64| bits.is_some_and(|b| b >> i & 1 == 0);
    let mut out = Vec::new();
    for unit in p["ams"]["ams"].as_array().into_iter().flatten() {
        let Some(id) = num(&unit["id"]).map(|n| n as i64) else {
            continue;
        };
        if (0..4).contains(&id) && gone(units, id) {
            continue; // unplugged since
        }
        for tray in unit["tray"].as_array().into_iter().flatten() {
            let Some(t) = num(&tray["id"]).map(|n| n as i64) else {
                continue;
            };
            let slot = if id >= 128 { id } else { id * 4 + t };
            let mut material = word(tray, "tray_type");
            if (0..16).contains(&slot) && gone(spools, slot) {
                material.clear();
            }
            let color = word(tray, "tray_color");
            let color = match color.get(..6) {
                Some(c) if !material.is_empty() => format!("#{}", c.to_lowercase()),
                _ => String::new(),
            };
            out.push(Tray {
                slot,
                material,
                color,
            });
        }
    }
    out.sort_by_key(|t| t.slot);
    out
}

// ---------------------------------------------------------------- sending

/// Copies a sliced file (.gcode.3mf) to the printer, and starts printing it
/// only if `start`. `ams_slot` is a `Tray::slot`; None is the spool holder.
/// Before starting, the file is checked against this printer: model, nozzle,
/// filament and whether it is free.
pub fn send(
    p: &Printer,
    link: &Link,
    file: &Path,
    start: bool,
    ams_slot: Option<i64>,
) -> Result<(), String> {
    send_from(p, link, file, start, &[ams_slot])
}

/// The same for a print of several filaments: a slot for each, in their order.
pub fn send_from(
    p: &Printer,
    link: &Link,
    file: &Path,
    start: bool,
    slots: &[Option<i64>],
) -> Result<(), String> {
    if p.serial.trim().to_uppercase() != link.serial {
        return Err(
            "That connection belongs to another printer. Connect to this one first.".into(),
        );
    }
    let data = fs::read(file).map_err(|e| format!("Couldn't read {}: {e}.", file.display()))?;
    let job = Job::read(&data)?;
    let name = remote_name(file);
    let command = if start {
        Some(plan(p, link, &job, &name, slots)?)
    } else {
        None
    };
    upload(p, link, &name, &data)?;
    match command {
        Some(c) => {
            free(link)?; // someone may have started a print during the upload
            link.order(c, &["PREPARE", "RUNNING", "SLICING"])
        }
        None => Ok(()),
    }
}

/// A name every printer's storage and command parser accepts.
fn remote_name(file: &Path) -> String {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let low = name.to_lowercase();
    let cut = [".gcode.3mf", ".3mf"]
        .iter()
        .find(|e| low.ends_with(*e))
        .map_or(0, |e| e.len());
    let stem: String = name
        .get(..name.len() - cut)
        .unwrap_or("print")
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .take(80)
        .collect();
    let stem = stem.trim_start_matches(['.', '-']);
    format!("{}.gcode.3mf", if stem.is_empty() { "print" } else { stem })
}

/// What a sliced file says about itself.
struct Job {
    plate: u32,
    model: String,
    nozzle: Option<f64>,
    /// How many filaments the project lists.
    filaments: usize,
    /// The ones this print uses: 0-based index and material.
    used: Vec<(usize, String)>,
}

impl Job {
    fn read(data: &[u8]) -> Result<Job, String> {
        let z = Zip::read(data)
            .ok_or("This isn't a 3MF file, or it is damaged. Slice the model again.")?;
        let plates: Vec<u32> = z
            .entries
            .iter()
            .filter_map(|e| {
                e.name
                    .strip_prefix("Metadata/plate_")?
                    .strip_suffix(".gcode")?
                    .parse()
                    .ok()
            })
            .collect();
        let [plate] = plates[..] else {
            return Err(if plates.is_empty() {
                "This file hasn't been sliced, so the printer can't print it. Slice it for this printer first.".into()
            } else {
                "This file holds several plates. Slice one plate at a time and send each by itself."
                    .into()
            });
        };
        let get = |n: &str| z.get(n).unwrap_or_default();
        let set: Value =
            serde_json::from_slice(&get("Metadata/project_settings.config")).unwrap_or_default();
        let types = set["filament_type"].as_array().cloned().unwrap_or_default();
        let info = String::from_utf8_lossy(&get("Metadata/slice_info.config")).into_owned();
        let mut used: Vec<(usize, String)> = info
            .split("<filament ")
            .skip(1)
            .filter_map(|f| {
                let f = f.split('>').next()?;
                let at = |k: &str| f.split_once(&format!("{k}=\""))?.1.split('"').next();
                Some((
                    at("id")?.parse::<usize>().ok()?.checked_sub(1)?,
                    at(" type")?.to_string(),
                ))
            })
            .collect();
        if used.is_empty() {
            used.push((
                0,
                types
                    .first()
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .into(),
            ));
        }
        Ok(Job {
            plate,
            model: word(&set, "printer_model"),
            nozzle: num(&set["nozzle_diameter"][0]),
            filaments: types
                .len()
                .max(used.iter().map(|u| u.0 + 1).max().unwrap_or(1)),
            used,
        })
    }
}

fn free(link: &Link) -> Result<(), String> {
    match link.status().state.as_str() {
        "printing" | "paused" | "preparing" => Err(
            "The printer is busy with another print. Wait until it is done, or stop it first."
                .into(),
        ),
        _ => Ok(()),
    }
}

/// Checks that this print can start on this printer, and writes the command.
fn plan(
    p: &Printer,
    link: &Link,
    job: &Job,
    name: &str,
    slots: &[Option<i64>],
) -> Result<Value, String> {
    link.check_ready()?;
    free(link)?;
    let (product, print) = {
        let s = lock(&link.shared.state);
        (s.product, s.print.clone())
    };
    let model = product.or_else(|| model_name(&p.model)).ok_or(
        "Choose this printer's model in Tessel first, so the file can be checked against it.",
    )?;
    if model_name(&job.model) != Some(model) {
        return Err(format!(
            "This file was sliced for {}, but this printer is a {model}. Printing it could damage the printer: slice it again for the {model}.",
            if job.model.is_empty() {
                "an unknown printer"
            } else {
                &job.model
            }
        ));
    }
    if let (Some(a), Some(b)) = (job.nozzle, num(&print["nozzle_diameter"]))
        && (a - b).abs() > 0.01
    {
        return Err(wrong_nozzle(a, b));
    }
    let mut mapping = vec![-1i64; job.filaments];
    let mut mapping2 = vec![json!({"ams_id": 255, "slot_id": 255}); job.filaments];
    let trays = read_trays(&print);
    let one = job.used.len() == 1;
    for (index, material) in &job.used {
        // A single filament has a single slot, wherever the file lists it.
        let slot = if one && slots.len() == 1 {
            slots[0]
        } else {
            slots.get(*index).copied().flatten()
        };
        let Some(slot) = slot else {
            if one {
                break;
            }
            return Err(format!(
                "This print uses several filaments. Choose the AMS slot that holds the {}, then start it again.",
                if material.is_empty() {
                    "other one"
                } else {
                    material
                }
            ));
        };
        let (unit, place) = tray_fits(&trays, slot, material)?;
        mapping[*index] = slot;
        mapping2[*index] = json!({"ams_id": unit, "slot_id": place});
    }
    // Where the printer finds its own upload: older models by path, newer ones by FTP.
    let sd = ["X1", "X1 Carbon", "X1E", "P1P", "P1S", "A1", "A1 mini"].contains(&model);
    Ok(json!({
        "command": "project_file",
        "param": format!("Metadata/plate_{}.gcode", job.plate),
        "url": format!("{}{name}", if sd { "file:///sdcard/" } else { "ftp:///" }),
        "file": name,
        "subtask_name": name.trim_end_matches(".gcode.3mf"),
        "project_id": "0",
        "profile_id": "0",
        "task_id": "0",
        "subtask_id": "0",
        "bed_type": "auto",
        "bed_leveling": true,
        "auto_bed_leveling": 1,
        "flow_cali": true,
        "extrude_cali_flag": 1,
        "vibration_cali": true,
        "layer_inspect": true,
        "timelapse": false,
        "use_ams": mapping.iter().any(|m| *m >= 0),
        "ams_mapping": mapping,
        "ams_mapping2": mapping2,
    }))
}

struct Ftp {
    tls: Tls,
    buf: Vec<u8>,
}

impl Ftp {
    /// Reads one answer: its number and text.
    fn answer(&mut self) -> Result<(u16, String), String> {
        let lost = "The printer stopped answering while the file was being sent. Try again; if it keeps failing, turn the printer off and on.";
        loop {
            if let Some(end) = self.buf.iter().position(|b| *b == b'\n') {
                let line: Vec<u8> = self.buf.drain(..=end).collect();
                let line = String::from_utf8_lossy(&line).trim().to_string();
                // "226-…" lines are the start of a longer answer.
                if line.as_bytes().get(3).is_none_or(|b| *b == b' ')
                    && let Some(Ok(n)) = line.get(..3).map(str::parse)
                {
                    return Ok((n, line.get(4..).unwrap_or_default().to_string()));
                }
                continue;
            }
            let mut b = [0u8; 1024];
            match self.tls.read(&mut b) {
                Ok(n) if n > 0 && self.buf.len() < 65536 => self.buf.extend(&b[..n]),
                _ => return Err(lost.into()),
            }
        }
    }

    fn ask(&mut self, line: &str) -> Result<(u16, String), String> {
        self.tls
            .write_all(format!("{line}\r\n").as_bytes())
            .and_then(|()| self.tls.flush())
            .map_err(
                |_| "The connection to the printer was lost while sending the file. Try again.",
            )?;
        self.answer()
    }
}

fn upload(p: &Printer, link: &Link, name: &str, data: &[u8]) -> Result<(), String> {
    let storage = |code: u16, why: &str| {
        format!(
            "The printer couldn't save the file (it said {code} {why}). Check that a microSD card or USB stick is in the printer, that it isn't full or write-protected, then try again."
        )
    };
    // The same certificate as the MQTT side, always.
    let d = Dialer::new(p, Some(link.fingerprint.clone()))?;
    let tls = d.dial(p.ftps_port.unwrap_or(990))?;
    let _ = tls.sock.set_read_timeout(Some(Duration::from_secs(60)));
    let mut f = Ftp {
        tls,
        buf: Vec::new(),
    };
    let hello = f.answer()?;
    if hello.0 != 220 {
        return Err("The printer isn't accepting files right now. Close other apps that are connected to it, wait a minute and try again.".into());
    }
    let mut login = f.ask("USER bblp")?;
    if login.0 == 331 {
        login = f.ask(&format!("PASS {}", p.access_code.trim()))?;
    }
    if login.0 != 230 {
        return Err(WRONG_CODE.into());
    }
    for (line, want) in [("PBSZ 0", 200), ("PROT P", 200), ("TYPE I", 200)] {
        let a = f.ask(line)?;
        if a.0 != want {
            return Err(format!(
                "The printer didn't accept a secure file transfer (it said {} {}). Update its firmware and try again.",
                a.0, a.1
            ));
        }
    }
    let a = f.ask("PASV")?;
    let numbers: Vec<u16> =
        a.1.split(|c: char| !c.is_ascii_digit())
            .filter_map(|n| n.parse().ok())
            .collect();
    let (227, Some([hi @ 0..256, lo @ 0..256])) = (a.0, numbers.last_chunk::<2>()) else {
        return Err(storage(a.0, &a.1));
    };
    // The printer's own idea of its address can be wrong; its port isn't.
    let tcp = d.tcp(hi * 256 + lo)?;
    let a = f.ask(&format!("STOR {name}"))?;
    if !matches!(a.0, 125 | 150) {
        return Err(storage(a.0, &a.1));
    }
    let mut out = d.tls(tcp)?;
    let sent = data
        .chunks(64 * 1024)
        .try_for_each(|c| out.write_all(c))
        .and_then(|()| {
            out.conn.send_close_notify();
            out.flush()
        });
    // Say "that's all" but don't wait for the goodbye: many printers never send it.
    let _ = out.sock.shutdown(std::net::Shutdown::Write);
    let a = f.answer()?;
    drop(out);
    if !matches!(a.0, 226 | 250) {
        return Err(storage(a.0, &a.1));
    }
    sent.map_err(|_| "The connection dropped while the file was being sent. Try again.")?;
    // Not every printer can tell the size; one that can must agree.
    let a = f.ask(&format!("SIZE {name}"))?;
    if a.0 == 213 && a.1.trim().parse() != Ok(data.len()) {
        return Err("The file arrived damaged on the printer. Send it again.".into());
    }
    let _ = f.ask("QUIT");
    Ok(())
}

// ---------------------------------------------------------------- zip files

struct Entry {
    name: String,
    method: u16,
    crc: u32,
    packed: u32,
    size: u32,
    /// Where its (still packed) bytes start.
    at: usize,
}

pub(crate) struct Zip<'a> {
    data: &'a [u8],
    entries: Vec<Entry>,
}

impl<'a> Zip<'a> {
    pub(crate) fn read(data: &'a [u8]) -> Option<Zip<'a>> {
        let u16_at = |i: usize| Some(u16::from_le_bytes(data.get(i..i + 2)?.try_into().ok()?));
        let u32_at = |i: usize| Some(u32::from_le_bytes(data.get(i..i + 4)?.try_into().ok()?));
        let tail = data.len().saturating_sub(66_000);
        let end = tail + data[tail..].windows(4).rposition(|w| w == b"PK\x05\x06")?;
        let mut at = u32_at(end + 16)? as usize;
        let mut entries = Vec::new();
        for _ in 0..u16_at(end + 10)? {
            if u32_at(at)? != 0x0201_4B50 {
                return None;
            }
            let (n, extra, note) = (u16_at(at + 28)?, u16_at(at + 30)?, u16_at(at + 32)?);
            let local = u32_at(at + 42)? as usize;
            let e = Entry {
                name: String::from_utf8_lossy(data.get(at + 46..at + 46 + n as usize)?).into(),
                method: u16_at(at + 10)?,
                crc: u32_at(at + 16)?,
                packed: u32_at(at + 20)?,
                size: u32_at(at + 24)?,
                at: local + 30 + u16_at(local + 26)? as usize + u16_at(local + 28)? as usize,
            };
            data.get(e.at..e.at + e.packed as usize)?;
            entries.push(e);
            at += 46 + n as usize + extra as usize + note as usize;
        }
        Some(Zip { data, entries })
    }

    fn packed(&self, e: &Entry) -> &'a [u8] {
        &self.data[e.at..e.at + e.packed as usize]
    }

    pub(crate) fn names(&self) -> Vec<String> {
        self.entries.iter().map(|e| e.name.clone()).collect()
    }
    pub(crate) fn size(&self, name: &str) -> usize {
        (self.entries.iter().find(|e| e.name == name)).map_or(0, |e| e.size as usize)
    }
    pub(crate) fn get(&self, name: &str) -> Option<Vec<u8>> {
        let e = self.entries.iter().find(|e| e.name == name)?;
        match e.method {
            0 => Some(self.packed(e).to_vec()),
            8 => {
                let mut out = Vec::new();
                let limit = e.size as u64 + 1;
                DeflateDecoder::new(self.packed(e))
                    .take(limit)
                    .read_to_end(&mut out)
                    .ok()?;
                (out.len() == e.size as usize).then_some(out)
            }
            _ => None,
        }
    }

    /// The same archive with one file's contents replaced.
    fn replace(&self, name: &str, new: &[u8]) -> Vec<u8> {
        let (mut out, mut dir) = (Vec::with_capacity(self.data.len() + new.len()), Vec::new());
        for e in &self.entries {
            let (method, crc, body, size) = if e.name == name {
                let mut c = Crc::new();
                c.update(new);
                (0, c.sum(), new, new.len() as u32)
            } else {
                (e.method, e.crc, self.packed(e), e.size)
            };
            let at = out.len() as u32;
            let mut h = vec![20, 0, 0, 8]; // version 2.0, names in UTF-8
            h.extend(method.to_le_bytes());
            h.extend([0, 0, 0x21, 0x5A]); // 2025-01-01
            h.extend(crc.to_le_bytes());
            h.extend((body.len() as u32).to_le_bytes());
            h.extend(size.to_le_bytes());
            h.extend((e.name.len() as u16).to_le_bytes());
            h.extend([0, 0]);
            out.extend(b"PK\x03\x04");
            out.extend(&h);
            out.extend(e.name.as_bytes());
            out.extend(body);
            dir.extend(b"PK\x01\x02\x14\x00");
            dir.extend(&h);
            dir.extend([0; 10]);
            dir.extend(at.to_le_bytes());
            dir.extend(e.name.as_bytes());
        }
        let (start, n) = (out.len() as u32, self.entries.len() as u16);
        out.extend(&dir);
        out.extend(b"PK\x05\x06\0\0\0\0");
        out.extend(n.to_le_bytes());
        out.extend(n.to_le_bytes());
        out.extend((dir.len() as u32).to_le_bytes());
        out.extend(start.to_le_bytes());
        out.extend([0, 0]);
        out
    }
}

// ---------------------------------------------------------------- slicing

fn home() -> PathBuf {
    let k = if cfg!(windows) { "USERPROFILE" } else { "HOME" };
    std::env::var_os(k).map(PathBuf::from).unwrap_or_default()
}

/// Bambu Studio, or else OrcaSlicer, if this computer has one.
pub fn slicer() -> Option<PathBuf> {
    let mut at: Vec<PathBuf> = Vec::new();
    if cfg!(target_os = "macos") {
        for app in [
            "BambuStudio.app/Contents/MacOS/BambuStudio",
            "OrcaSlicer.app/Contents/MacOS/OrcaSlicer",
        ] {
            at.push(Path::new("/Applications").join(app));
            at.push(home().join("Applications").join(app));
        }
    } else if cfg!(windows) {
        for app in [
            "Bambu Studio\\bambu-studio.exe",
            "OrcaSlicer\\orca-slicer.exe",
        ] {
            for k in ["ProgramFiles", "ProgramW6432", "ProgramFiles(x86)"] {
                at.extend(std::env::var_os(k).map(|d| Path::new(&d).join(app)));
            }
        }
    } else {
        let path = std::env::var_os("PATH").unwrap_or_default();
        for app in ["bambu-studio", "BambuStudio", "orca-slicer", "OrcaSlicer"] {
            at.extend(std::env::split_paths(&path).map(|d| d.join(app)));
            at.push(Path::new("/opt").join(app).join(app));
        }
        // AppImages keep the version in their name.
        for dir in [
            home().join("Applications"),
            home().join("Downloads"),
            home().join(".local/bin"),
            "/opt".into(),
        ] {
            let mut found: Vec<PathBuf> = fs::read_dir(dir)
                .into_iter()
                .flatten()
                .flatten()
                .map(|e| e.path())
                .filter(|p| {
                    let n = p
                        .file_name()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_lowercase();
                    n.ends_with(".appimage") && (n.contains("bambu") || n.contains("orca"))
                })
                .collect();
            found.sort(); // "Bambu…" before "Orca…"
            at.extend(found);
        }
    }
    at.into_iter().find(|p| p.is_file())
}

/// Slices a 3MF for a printer with Bambu's own settings for that printer (its
/// default quality, 0.4 mm nozzle) and writes a .gcode.3mf that `send` takes.
/// `material` is a type such as "PLA" or a full name such as "Bambu PLA Basic".
pub fn slice(threemf: &Path, model: &str, material: &str, out: &Path) -> Result<(), String> {
    slice_for(threemf, model, &[material], None, out)
}

/// Like `slice`, with the quality the person chose in place of the default.
pub fn slice_for(
    threemf: &Path,
    model: &str,
    materials: &[&str],
    quality: Option<&Settings>,
    out: &Path,
) -> Result<(), String> {
    let app = slicer().ok_or("To print on a Bambu Lab printer, Tessel needs Bambu Studio (free) for its printer settings. Install it from bambulab.com/download, open it once, then try again. OrcaSlicer works too.")?;
    slice_parts(&app, threemf, model, materials, quality, out)
}

/// What Bambu's slicer says about a file it made: minutes and grams.
pub fn estimate(file: &Path) -> Option<[f64; 2]> {
    let data = fs::read(file).ok()?;
    let info = Zip::read(&data)?.get("Metadata/slice_info.config")?;
    let info = String::from_utf8(info).ok()?;
    let at = |k: &str| -> Option<f64> {
        let rest = info.split_once(&format!("key=\"{k}\" value=\""))?.1;
        rest.split('"').next()?.parse().ok()
    };
    Some([at("prediction")? / 60.0, at("weight")?])
}

/// Tessel's settings under the names Bambu's process files use.
fn tune(process: &mut Value, q: &Settings) {
    let layer = q.layer.clamp(0.08, 0.28);
    for (k, v) in crate::plate::files::bambu_words(&Settings { layer, ..q.clone() }, false) {
        process[k] = json!(v);
    }
    if q.first > 0.0 {
        process["initial_layer_print_height"] = json!(format!("{:.2}", q.first.clamp(0.1, 0.3)));
    }
}

/// A scratch folder that is removed again.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[doc(hidden)]
pub fn slice_with(
    app: &Path,
    threemf: &Path,
    model: &str,
    material: &str,
    out: &Path,
) -> Result<(), String> {
    slice_quality(app, threemf, model, material, None, out)
}

#[doc(hidden)]
pub fn slice_quality(
    app: &Path,
    threemf: &Path,
    model: &str,
    material: &str,
    quality: Option<&Settings>,
    out: &Path,
) -> Result<(), String> {
    slice_parts(app, threemf, model, &[material], quality, out)
}

/// With a filament for each number the parts in the file ask for.
#[doc(hidden)]
pub fn slice_parts(
    app: &Path,
    threemf: &Path,
    model: &str,
    materials: &[&str],
    quality: Option<&Settings>,
    out: &Path,
) -> Result<(), String> {
    // Checked here, and absolute because the slicer runs in another folder.
    let input = fs::metadata(threemf)
        .and_then(|_| std::path::absolute(threemf))
        .map_err(|e| format!("Couldn't read {}: {e}.", threemf.display()))?;
    let name = model_name(model)
        .ok_or_else(|| format!("\"{model}\" isn't a Bambu Lab printer Tessel knows. Choose the model, such as A1 mini, P1S or X1 Carbon."))?;
    let set = Profiles::find(app)?;
    let printer = format!("Bambu Lab {name}");
    let machine_name = format!("{printer} 0.4 nozzle");
    let machine = set.flat("machine", &machine_name)?;
    // Without its start sequence a printer would not heat, home or level.
    if word(&machine, "machine_start_gcode").len() < 100 {
        return Err(set.broken(&machine_name));
    }
    let mut process = set.flat("process", &word(&machine, "default_print_profile"))?;
    if let Some(q) = quality {
        tune(&mut process, q);
    }
    let filaments = (materials.iter())
        .map(|m| set.filament(m, &machine_name, name))
        .collect::<Result<Vec<_>, _>>()?;
    let plate = set
        .raw("machine", &printer)
        .map(|v| word(&v, "default_bed_type"));
    let plate = plate
        .filter(|b| !b.is_empty())
        .unwrap_or("Textured PEI Plate".into());

    let tmp = Scratch(std::env::temp_dir().join(format!("tessel-slice-{:x}", unique())));
    let write = |name: &str, v: &Value| {
        let f = tmp.0.join(name);
        fs::write(&f, v.to_string())
            .map(|()| f)
            .map_err(|e| format!("Couldn't prepare slicing: {e}."))
    };
    // The slicer only reports what went wrong if this folder is there already.
    let results = tmp.0.join("out");
    fs::create_dir_all(&results).map_err(|e| format!("Couldn't prepare slicing: {e}."))?;
    let mut loads = std::ffi::OsString::new();
    for (i, f) in filaments.iter().enumerate() {
        if i > 0 {
            loads.push(";");
        }
        loads.push(write(
            &if i == 0 {
                "filament.json".into()
            } else {
                format!("filament{i}.json")
            },
            f,
        )?);
    }
    let mut settings = write("machine.json", &machine)?.into_os_string();
    settings.push(";");
    settings.push(write("process.json", &process)?);
    let log = tmp.0.join("log.txt");
    let file = fs::File::create(&log).map_err(|e| e.to_string())?;
    let copy = file.try_clone().map_err(|e| e.to_string())?;
    let mut run = Command::new(app);
    run.args([
        "--slice",
        "0",
        // With settings of its own the file is also laid out: leave it so.
        "--arrange",
        if quality.is_some() { "0" } else { "1" },
        "--ensure-on-bed",
        "--debug",
        "1",
    ])
    .arg("--curr-bed-type")
    .arg(&plate)
    .arg("--load-settings")
    .arg(settings)
    .arg("--load-filaments")
    .arg(loads)
    .arg("--outputdir")
    .arg(&results)
    .args(["--export-3mf", "job.gcode.3mf"])
    .arg(&input)
    .current_dir(&tmp.0)
    .stdin(Stdio::null())
    .stdout(file)
    .stderr(copy);
    if cfg!(target_os = "macos") {
        // Keeps the person's own settings, and any "reopen windows?" question, out of it.
        run.env("HOME", &tmp.0).env("CFFIXED_USER_HOME", &tmp.0);
    }
    let mut child = run.spawn().map_err(|e| {
        format!(
            "Couldn't run {}: {e}. Open it once by hand, then try again.",
            app.display()
        )
    })?;
    let end = Instant::now() + Duration::from_secs(20 * 60);
    let status = loop {
        match child.try_wait().map_err(|e| e.to_string())? {
            Some(s) => break s,
            None if Instant::now() > end => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(
                    "Slicing took more than 20 minutes, so Tessel stopped it. Try a simpler model."
                        .into(),
                );
            }
            None => thread::sleep(Duration::from_millis(50)),
        }
    };
    let report: Value = fs::read(results.join("result.json"))
        .ok()
        .and_then(|b| serde_json::from_slice(&b).ok())
        .unwrap_or_default();
    let code = num(&report["return_code"]).map_or(status.code().unwrap_or(-1), |c| c as i32);
    // Exit codes are negative numbers; some systems show them as 256 minus that.
    let code = if (129..256).contains(&code) {
        code - 256
    } else {
        code
    };
    let made = fs::read(results.join("job.gcode.3mf")).ok();
    let Some(made) = made.filter(|_| code == 0) else {
        return Err(match code {
            -50 | -52 => format!(
                "The model doesn't fit on the {name}'s plate. Make it smaller, or turn or split it."
            ),
            _ => {
                let why = match word(&report, "error_string") {
                    w if !w.is_empty() => w,
                    _ => {
                        let log = fs::read_to_string(&log).unwrap_or_default();
                        let last = log
                            .lines()
                            .rfind(|l| l.contains("[error]"))
                            .unwrap_or_default();
                        last.rsplit("] ")
                            .next()
                            .unwrap_or_default()
                            .trim()
                            .to_string()
                    }
                };
                format!(
                    "The slicer couldn't slice this model{} (code {code}). Open the model in Bambu Studio to see the problem.",
                    if why.is_empty() {
                        String::new()
                    } else {
                        format!(": {}", why.trim_end_matches('.'))
                    }
                )
            }
        });
    };
    Job::read(&made)?;
    let made = name_printer(
        &made,
        &word(
            &set.raw("machine", &printer).unwrap_or_default(),
            "model_id",
        ),
    );
    if let Some(dir) = out.parent() {
        let _ = fs::create_dir_all(dir);
    }
    fs::write(out, made).map_err(|e| format!("Couldn't save {}: {e}.", out.display()))
}

/// Run from the command line, Bambu Studio leaves the printer's code out of the
/// file; from its window it writes it. Put it in, so both files are alike.
fn name_printer(file: &[u8], id: &str) -> Vec<u8> {
    const INFO: &str = "Metadata/slice_info.config";
    let empty = "key=\"printer_model_id\" value=\"\"";
    let patched = Zip::read(file).and_then(|z| {
        let info = String::from_utf8(z.get(INFO)?).ok()?;
        let new = info.replace(empty, &format!("key=\"printer_model_id\" value=\"{id}\""));
        (new != info).then(|| z.replace(INFO, new.as_bytes()))
    });
    patched.unwrap_or_else(|| file.to_vec())
}

/// The slicer's folder of Bambu Lab settings.
///
/// Those files build on each other (`inherits`, `include`), and the command
/// line does not follow that: given one directly it slices without complaint
/// and leaves out the printer's start sequence. So they are merged here first.
struct Profiles {
    dir: PathBuf,
    /// Kind and name of each one, and its file: not all are where the name suggests.
    index: BTreeMap<(&'static str, String), PathBuf>,
}

impl Profiles {
    fn find(app: &Path) -> Result<Profiles, String> {
        let real = fs::canonicalize(app).unwrap_or(app.into());
        let mut at = Vec::new();
        for up in real.ancestors().skip(1).take(3) {
            for r in ["Resources", "resources"] {
                at.push(up.join(r).join("profiles/BBL"));
            }
        }
        let orca = real.to_string_lossy().to_lowercase().contains("orca");
        let own = if orca { "OrcaSlicer" } else { "BambuStudio" };
        at.push(Path::new("/usr/share").join(own).join("profiles/BBL"));
        // The slicer's own copy, made the first time it is opened.
        let data = if cfg!(target_os = "macos") {
            home().join("Library/Application Support")
        } else if cfg!(windows) {
            std::env::var_os("APPDATA")
                .map(PathBuf::from)
                .unwrap_or_default()
        } else {
            home().join(".config")
        };
        at.push(data.join(own).join("system/BBL"));
        let dir = at.into_iter().find(|d| d.join("machine").is_dir()).ok_or_else(|| {
            format!("{} is installed, but its Bambu Lab printer settings weren't found. Open it once and add your printer there, or install the latest Bambu Studio, then try again.", if orca { "OrcaSlicer" } else { "Bambu Studio" })
        })?;
        let list: Value = fs::read(dir.with_extension("json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let mut index = BTreeMap::new();
        for (key, kind) in [
            ("machine_model_list", "machine"),
            ("machine_list", "machine"),
            ("process_list", "process"),
            ("filament_list", "filament"),
        ] {
            for e in list[key].as_array().into_iter().flatten() {
                index.insert((kind, word(e, "name")), dir.join(word(e, "sub_path")));
            }
        }
        Ok(Profiles { dir, index })
    }

    fn broken(&self, name: &str) -> String {
        format!(
            "The slicer's settings for \"{name}\" are missing or incomplete. Update Bambu Studio to the latest version and try again."
        )
    }

    fn raw(&self, kind: &'static str, name: &str) -> Option<Value> {
        let listed = self.index.get(&(kind, name.to_string())).cloned();
        let file = listed.unwrap_or_else(|| self.dir.join(kind).join(format!("{name}.json")));
        let b = fs::read(file).ok()?;
        serde_json::from_slice(&b).ok()
    }

    fn flat(&self, kind: &'static str, name: &str) -> Result<Value, String> {
        let mut m = self.layer(kind, name, 0).ok_or_else(|| self.broken(name))?;
        m.remove("inherits");
        m.remove("include");
        Ok(m.into())
    }

    /// The parent's values, then the included ones, then the file's own.
    fn layer(&self, kind: &'static str, name: &str, depth: usize) -> Option<Map<String, Value>> {
        let Value::Object(own) = self.raw(kind, name)? else {
            return None;
        };
        if depth > 12 {
            return None;
        }
        let mut out = match own.get("inherits").and_then(Value::as_str) {
            Some(parent) if !parent.is_empty() => self.layer(kind, parent, depth + 1)?,
            _ => Map::new(),
        };
        let include = match own.get("include") {
            Some(Value::String(s)) => vec![s.as_str()],
            Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        for part in include {
            let mut part = self.layer(kind, part, depth + 1)?;
            part.retain(|k, _| {
                ![
                    "name",
                    "type",
                    "from",
                    "instantiation",
                    "setting_id",
                    "description",
                ]
                .contains(&k.as_str())
            });
            out.extend(part);
        }
        out.extend(own);
        Some(out)
    }

    /// The settings for a material on this printer. A plain type gets the
    /// "Generic" ones, which suit any brand.
    fn filament(&self, material: &str, machine: &str, model: &str) -> Result<Value, String> {
        let m = material.trim().to_lowercase();
        let names = self
            .index
            .keys()
            .filter(|k| k.0 == "filament")
            .map(|k| &k.1);
        for want in [
            m.clone(),
            format!("generic {m}"),
            format!("bambu {m} basic"),
            format!("bambu {m}"),
        ] {
            for n in names.clone() {
                if n.split(" @")
                    .next()
                    .is_some_and(|b| b.to_lowercase() == want)
                    && let Ok(f) = self.flat("filament", n)
                    && f["instantiation"] == "true"
                    && f["compatible_printers"]
                        .as_array()
                        .is_some_and(|a| a.iter().any(|p| p == machine))
                {
                    return Ok(f);
                }
            }
        }
        Err(format!(
            "Bambu's settings have no \"{}\" for the {model}. Choose another material, such as PLA, PETG or TPU.",
            material.trim()
        ))
    }
}
