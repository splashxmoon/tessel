//! The printer link against a fake printer: TLS MQTT and FTPS on this
//! computer. Nothing here talks to a real printer.
use flate2::{Compression, Crc, write::DeflateEncoder};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject};
use rustls::server::{ClientHello, ResolvesServerCert};
use rustls::sign::CertifiedKey;
use rustls::{HandshakeKind, ServerConfig, ServerConnection, StreamOwned};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream, UdpSocket};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tessel::bambu::*;

const SERIAL: &str = "01P00A123456789";
const CODE: &str = "s3cr3tcd";

/// Throwaway RSA certificates, like the ones printers carry. OLD is an X.509
/// v1 certificate, which stricter libraries refuse to read.
const OLD: &str = "-----BEGIN PRIVATE KEY-----
MIIEvQIBADANBgkqhkiG9w0BAQEFAASCBKcwggSjAgEAAoIBAQCs3NWHgaKp7IYL
eSno9HWa0Az7uBfnl2vpKTlZd4ppIAMIe0LQm2R3LrqeCtZGZPIPpIZdc35+n5PM
gb7A3DZweoI25ZNpvOUIaNcvbZXtIv/EOJ4ZgA748mNlepyZ8L2PtfxJSg92t5qA
u5kNKaiOSdU5X1SAp/E4ArZHTvWGf1UXA4uPXdXlknqb2SI+6GOaU1x3SigN9q9l
cyR/b/0Ta48YWgPz97trEbVgJUii8C7af23Es11idIyQZsXK0PJnHzSeAKTRJ7oe
W8jLN1Db3kB8y5aImy8cPYTLDqMUvk6iiHUE4ruFLiio5T03h8f045nqcavZUYca
QYxaB4VfAgMBAAECggEAFckZIiRM31R/SkfhZ8oTXkj1Me4wGRBk2bRH1YYyy+/s
Ye/C6m6DGWAqxctA2QtU1HLcOj/Zg9TRuDbr1vuJ4uAVtBx32R4k0UwBPql1eTbt
fAnUpwsUF/zYWQw8W0xTX57EZmoui7w0/R9neRi0dQZKGJpymGpSBMiWt2L0n5gM
lxSc5ixfrOeQz7c/CUa1+6SbEo76JGH6vvRlEsH4xPEBz+7L5L4dUELni+y0itgw
AB545Pz7tJyjRvOfMrNOG2djjChxSq5N+F1aqINmLl6ukVyUyZnnDGTtsbSxuhhQ
Ag3oIgXGK288xPmDJxLy5xWWcG8+RP7hKwcKhepR5QKBgQDUI+aSfy75SHeBYMyi
E5Q05GjulbXZZmRTHkO36n0UZuJOePDlgwWKisRvIfhZHhHeSXlUr/ZGzZfswdga
A2xlqG9IlLfz2D7rBZ/Uk1ruXroamYtUCaw8hrP18a9CCMnvflxxa00PZK3ti2E3
X/RII1I8g5hoJUtuTqADyL6eOwKBgQDQmg8ySTBugx/ZOFHL+zuoXnYxV/Yyj/M2
8nUFjQ8wzRZg58uQLLoG5dfXfSoN3HeyRHvEwuqo53OqGCRDCcCMOhudQxLe5wm8
br/rqvUktU7EfFwakbHaQnj1KH1iSwMLXfLSvTdBvzopSW0lFP0lKIn8xn4Odmra
8tUrPnzPLQKBgG9/Mvd6SykQEmd4hfUFj1bBWflTzFEoBMC+3l6yquznKjiOTiaC
1426Y4X5d7r3F/MZ8OA235zU/+2a8Eaz1+wSO/MM3yYVWPRTb27dx+QS+4Nxgg44
S0NAlSNF1JRDZEcwxcuC1uypQNTh9cWR9CVaEyXlEFxkhaHDR0zV3IHzAoGAWkGO
Oa+5KNfLO+1GVv/I/DyC3y6z84SdMzUMtO4nmHHkMOGaDjOL+dgQ38fkHkM59wPy
mVvMtHAQd5QifG8HxKSPtieDTragW8t/drRthQh9oD4+i7BmR41jUI/IUHMsSgrI
Oa5s7iGTRLHka5r9PMqhiaFIgXFzInDXEvLihbECgYEAtWon4JWsApRIrBjdxfLG
Krh1UMK5eUBWeLIcD4rl94CTloWnfFwbZTu7C3Zg12K8XsFBjxzlx5hsR0vTZ6Rk
jGCr2IaVTvxtgZ8aoKFUWkdW3vYz7LJKhvSLmaXOupN6eeYa1/A15VRDi+5rI8fm
2o6P1SHScK/5r2aub4zCY5E=
-----END PRIVATE KEY-----
-----BEGIN CERTIFICATE-----
MIICvTCCAaUCFEJUl2LhA5mMmCMaO6JOmxJwj2d2MA0GCSqGSIb3DQEBCwUAMBox
GDAWBgNVBAMMDzAxUDAwQTEyMzQ1Njc4OTAgFw0yNjEyMjEyMzAwMTlaGA8yMTI2
MTEyNzIzMDAxOVowGjEYMBYGA1UEAwwPMDFQMDBBMTIzNDU2Nzg5MIIBIjANBgkq
hkiG9w0BAQEFAAOCAQ8AMIIBCgKCAQEArNzVh4GiqeyGC3kp6PR1mtAM+7gX55dr
6Sk5WXeKaSADCHtC0Jtkdy66ngrWRmTyD6SGXXN+fp+TzIG+wNw2cHqCNuWTabzl
CGjXL22V7SL/xDieGYAO+PJjZXqcmfC9j7X8SUoPdreagLuZDSmojknVOV9UgKfx
OAK2R071hn9VFwOLj13V5ZJ6m9kiPuhjmlNcd0ooDfavZXMkf2/9E2uPGFoD8/e7
axG1YCVIovAu2n9txLNdYnSMkGbFytDyZx80ngCk0Se6HlvIyzdQ295AfMuWiJsv
HD2Eyw6jFL5Oooh1BOK7hS4oqOU9N4fH9OOZ6nGr2VGHGkGMWgeFXwIDAQABMA0G
CSqGSIb3DQEBCwUAA4IBAQAxiaYwQNbxBe9mZz585Z49bRz3bazrl6yNW5nncprT
LyPNROuHAX/58/0sedF6HLMY2PDyX6YQOWcMfVL3jjtAAT5agMo9vAYPVtfHhvKs
YaEQUCze56msYEhoHj9wyOiDXJLbuaWw9pg7C4ctjwNB+aJDlSa9B4a1DII+LqqH
271DXlnMwXbXVUJX80z058hPTQwDSxqOYA+y2pl9aX58dlEdbI8eXIWseKeWSZzw
60/mpOC6z7E86awOJMC0GR6ne8gQA4BqBBd4hZyHop0W3KcXW8WyKJJ7+ihbdWZf
c3Ej5fWkpMWKcbGERVStrSIHPItzEHy8WeF4h3Qt8S6M
-----END CERTIFICATE-----
";
const NEW: &str = "-----BEGIN PRIVATE KEY-----
MIIEvgIBADANBgkqhkiG9w0BAQEFAASCBKgwggSkAgEAAoIBAQDgRF3HU5CO0yBa
3FV3v34mX33vF82P/iFG+U2MnoR+rZk1l4jimwxQrCYkknhRca1im/Zg/QZkpWkY
WgjGhEsbgw1q80z6mRd/vWcAnsl30DFr1vFY+anPPDYSoQ2UbMekzgkNVVBtTqqi
+8PmMPnAxrpI3JFDq/RDBr+optm1Ktw2+PFCFYc/64PWeLt7e7ROe+sCAE7p+LRY
aV3b6rLgqWuapptJXtFlkas3JOO4Am1zqLvs6x5OyMsgVk+3QldDBto2HH1zyqgN
koLLHoDTQ5RKuiTP/4EcdqhySz7LFILmsyLDeYvEPFpJeHBrYoLmu2Lyu+086g/8
Xuix+s55AgMBAAECggEANrpYTEEnQMNi3Olx7fQMG98nw0YCwwXYJxLFivBQEv3Y
KozdObdujO1FrZ0UwYNFNZAr0sVMXxlCiU/HXnKARal4h8Xx3iGn62NUFIGrVpK2
zMM6SGU8vDbMV0V4I+Vb3ursqJVOOC5/U6Cu0KjY+eNFKGyzAlmfFRA7izOUYzIq
cyAqH8j4PPkSU9Tro3AVGY2Nq/I5fIKYiUqugHhNsgl5jt/7iZewxXlGro1iJ90w
L7BDO8JS3KZUUw+bgMbPaMIcnQ+iE/EewMuXhlexB4bTZFYBQGVi50h2qdc1fa/r
OY2e5sSlm2Ba2xLmc0hv1stWWS8Kd/Fw12D+D8EnEQKBgQDwRbBoRf48L70Bwe7I
EHRta/0UQkCIVnKRaxgVGg8c+2dywoAj0Q0wM1NOy9kbpHgmMrWjXO9fCW7Lkbsk
VjTozSFkuEWmpvglzw2BBROWJBAFhI9RcUqGYAJ+d42ALW+jE5SymuoTSt9KNm06
7G0hVZeheOWVhIGeZOQBHk3lZQKBgQDu8nlaOqUVN3Ef3ODozLlACiJlE0Z70+s4
TFTjm0iz3wc7mpxV7RYYA3yDgs8r9MDQOkR6D4zfadQVh0ao0eF9QgZ5tvLAyABC
/GOcd2F6BgqtWEnzK2DXgpEKnesqyvQL3k9to50N9o4Od4H032skh079B5bM6GoY
jDKkVeKNhQKBgQDZr0nULxXXkai8HugnekEBogT4hc3RuAC0n0KCW8m1iFCBOJa/
3HcGZHnluepJkQkKEodeKqT0hadL6AyVL0VgZfkLN6hjBINuPdkOO3szXBjn5uGx
9+J9PB8GVWpt5rxuEx91ccUBFaSXqBfueqWkvddTBCV9AUAuMVohaUNJwQKBgQC5
3I+6OH2qSCrNLwEe9AdwobFpT5n2vbtsWit5s5LUnrnAih3q1HToDuYuYXSGa2YD
Uh9rlmbsbSQT7tpufHrZ9J6W1FB01d0mPa25yj5fLQ3nEhLLfEVivOPXD0kaSy2T
gcPks2x5rPuIkzrZ32M20a0GMn4BOxMzrvHBVDDaBQKBgA5jFu1DLbtVxz0Um9NU
w9HO676+xT4do0pCpenr/UF5xwwOdGsu1NDCeNB/2g+EnkG8kcSqCJNNIyeOA3r7
xN7EdhIat1owVr00Npv1/UTP7ArWu9U16yedVotgPkcWDGP/2TS5teCW/tbKGGUL
BrUwVDvDlfenuZIFAm4dQxpE
-----END PRIVATE KEY-----
-----BEGIN CERTIFICATE-----
MIIDLjCCAhagAwIBAgIUCRRvG/izlImMtbNs1WIXh03MTuQwDQYJKoZIhvcNAQEL
BQAwNjELMAkGA1UEBhMCQ04xDTALBgNVBAoMBFRlc3QxGDAWBgNVBAMMDzAxUDAw
QTEyMzQ1Njc4OTAgFw0yNjEyMjEyMjU4MzBaGA8yMTI2MTEyNzIyNTgzMFowNjEL
MAkGA1UEBhMCQ04xDTALBgNVBAoMBFRlc3QxGDAWBgNVBAMMDzAxUDAwQTEyMzQ1
Njc4OTCCASIwDQYJKoZIhvcNAQEBBQADggEPADCCAQoCggEBAOBEXcdTkI7TIFrc
VXe/fiZffe8XzY/+IUb5TYyehH6tmTWXiOKbDFCsJiSSeFFxrWKb9mD9BmSlaRha
CMaESxuDDWrzTPqZF3+9ZwCeyXfQMWvW8Vj5qc88NhKhDZRsx6TOCQ1VUG1OqqL7
w+Yw+cDGukjckUOr9EMGv6im2bUq3Db48UIVhz/rg9Z4u3t7tE576wIATun4tFhp
XdvqsuCpa5qmm0le0WWRqzck47gCbXOou+zrHk7IyyBWT7dCV0MG2jYcfXPKqA2S
gssegNNDlEq6JM//gRx2qHJLPssUguazIsN5i8Q8Wkl4cGtigua7YvK77TzqD/xe
6LH6znkCAwEAAaMyMDAwHQYDVR0OBBYEFIpUCCaok3t3eAvAEFLoFBGvWplsMA8G
A1UdEwEB/wQFMAMBAf8wDQYJKoZIhvcNAQELBQADggEBACdkK3ZF0pLUY4McQ94f
KvkAuGER07GBGv0mpVf3du5wNDGdc6sJozEKGArEYIeW9plRouevf7aTUsQ1COD4
Gra9FkwFcOPHfca1dwNqO4kksirvnpN4PcQgNkT9molxbVvUi9RFC4rzDKIILbjH
ODEdo3YRHJNjAhlB5hJxWyPJrIr4Yrd+rXHuFrhYzovhaG5exBVjPx/9Z4f0jq++
q41Mbx/9L+tpI8oxpEixubnwnPcwoymU6gFm/iq0RFqEr/0ZgOWsUlIseLjf5dlO
0VmSw7PS4Vlrl/haS7QWUsarGvbBJhTzBs/MACD27sNqtaLodIYQtMQe9HUnwqIg
NaI=
-----END CERTIFICATE-----
";

// ------------------------------------------------------------ the fake printer

#[derive(Debug)]
struct Cert(Arc<CertifiedKey>);
impl ResolvesServerCert for Cert {
    fn resolve(&self, _: ClientHello<'_>) -> Option<Arc<CertifiedKey>> {
        Some(self.0.clone())
    }
}

#[allow(deprecated)]
fn server_config(pem: &str) -> Arc<ServerConfig> {
    let provider = Arc::new(rustls::crypto::ring::default_provider());
    let cert = CertificateDer::from_pem_slice(pem.as_bytes()).unwrap();
    let key = PrivateKeyDer::from_pem_slice(pem.as_bytes()).unwrap();
    let key = provider.key_provider.load_private_key(key).unwrap();
    let c = ServerConfig::builder_with_provider(provider)
        .with_protocol_versions(&[&rustls::version::TLS12])
        .unwrap()
        .with_no_client_auth()
        .with_cert_resolver(Arc::new(Cert(Arc::new(CertifiedKey::new(vec![cert], key)))));
    Arc::new(c)
}

struct Fake {
    mqtt: u16,
    ftps: u16,
    /// Commands received, in order.
    asked: Mutex<Vec<Value>>,
    /// Reports waiting to go out.
    push: Mutex<Vec<Value>>,
    /// What pushall answers.
    full: Mutex<Value>,
    files: Mutex<HashMap<String, Vec<u8>>>,
    product: Mutex<String>,
    logins: AtomicUsize,
    refuse_commands: AtomicBool,
    no_card: AtomicBool,
    hang_up: AtomicBool,
}

type Tls = StreamOwned<ServerConnection, TcpStream>;

fn accept(tcp: TcpStream, c: &Arc<ServerConfig>) -> Option<Tls> {
    let mut tcp = tcp;
    let mut conn = ServerConnection::new(c.clone()).unwrap();
    while conn.is_handshaking() {
        conn.complete_io(&mut tcp).ok()?;
    }
    Some(StreamOwned::new(conn, tcp))
}

impl Fake {
    fn start(mqtt_cert: &str, ftps_cert: &str) -> Arc<Fake> {
        let (m, f) = (
            TcpListener::bind("127.0.0.1:0").unwrap(),
            TcpListener::bind("127.0.0.1:0").unwrap(),
        );
        let fake = Arc::new(Fake {
            mqtt: m.local_addr().unwrap().port(),
            ftps: f.local_addr().unwrap().port(),
            asked: Default::default(),
            push: Default::default(),
            full: Mutex::new(json!({"print": {
                "command": "push_status", "msg": 0, "gcode_state": "IDLE", "mc_percent": 0,
                "nozzle_temper": 25.5, "nozzle_target_temper": 0, "bed_temper": "24.0", "bed_target_temper": 0,
                "nozzle_diameter": "0.4", "print_error": 0, "hms": [], "fun": "3EC18FFF9CFF",
                "ams": {"ams_exist_bits": "1", "tray_exist_bits": "7", "ams": [{"id": "0", "tray": [
                    {"id": "0", "tray_type": "PLA", "tray_color": "F95959FF"},
                    {"id": "1", "tray_type": "PETG", "tray_color": "000000FF"},
                    {"id": "2", "tray_type": "PLA", "tray_color": "DFE2E3FF"},
                    {"id": "3"}]}]},
            }})),
            files: Default::default(),
            product: Mutex::new("Bambu Lab P1S".into()),
            logins: AtomicUsize::new(0),
            refuse_commands: AtomicBool::new(false),
            no_card: AtomicBool::new(false),
            hang_up: AtomicBool::new(false),
        });
        let (a, c) = (fake.clone(), server_config(mqtt_cert));
        thread::spawn(move || {
            for tcp in m.incoming().flatten() {
                let (a, c) = (a.clone(), c.clone());
                thread::spawn(move || accept(tcp, &c).and_then(|t| a.talk_mqtt(t)));
            }
        });
        let (a, c) = (fake.clone(), server_config(ftps_cert));
        thread::spawn(move || {
            for tcp in f.incoming().flatten() {
                let (a, c) = (a.clone(), c.clone());
                thread::spawn(move || accept(tcp, &c).and_then(|t| a.talk_ftp(t, &c)));
            }
        });
        fake
    }

    fn printer(&self) -> Printer {
        Printer {
            name: "Fake".into(),
            ip: "127.0.0.1".into(),
            serial: SERIAL.into(),
            model: "P1S".into(),
            access_code: CODE.into(),
            fingerprint: None,
            mqtt_port: Some(self.mqtt),
            ftps_port: Some(self.ftps),
        }
    }

    fn say(&self, print: Value) {
        self.push.lock().unwrap().push(json!({"print": print}));
    }

    fn talk_mqtt(&self, mut t: Tls) -> Option<()> {
        fn send(t: &mut Tls, kind: u8, body: &[u8]) -> Option<()> {
            let (mut b, mut n) = (vec![kind], body.len());
            while n >= 128 {
                b.push((n % 128) as u8 | 128);
                n /= 128;
            }
            b.push(n as u8);
            b.extend(body);
            // In small pieces, as a slow printer does.
            for c in b.chunks(700) {
                t.write_all(c).ok()?;
            }
            t.flush().ok()
        }
        fn string(b: &[u8], at: &mut usize) -> String {
            let n = u16::from_be_bytes([b[*at], b[*at + 1]]) as usize;
            *at += 2 + n;
            String::from_utf8_lossy(&b[*at - n..*at]).into()
        }
        t.sock
            .set_read_timeout(Some(Duration::from_millis(10)))
            .ok()?;
        let (mut buf, mut chunk) = (Vec::<u8>::new(), [0u8; 4096]);
        let mut subscribed = false;
        loop {
            if self.hang_up.swap(false, SeqCst) {
                return None;
            }
            if subscribed {
                for v in std::mem::take(&mut *self.push.lock().unwrap()) {
                    let mut body = vec![0, 0];
                    let topic = format!("device/{SERIAL}/report");
                    body[1] = topic.len() as u8;
                    body.extend(topic.as_bytes());
                    body.extend(v.to_string().as_bytes());
                    send(&mut t, 0x30, &body)?;
                }
            }
            match t.read(&mut chunk) {
                Ok(0) => return None,
                Ok(n) => buf.extend(&chunk[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    continue;
                }
                Err(_) => return None,
            }
            while buf.len() >= 2 {
                let (mut n, mut at) = (0usize, 1);
                while at < buf.len() {
                    n |= ((buf[at] & 127) as usize) << (7 * (at - 1));
                    at += 1;
                    if buf[at - 1] < 128 {
                        break;
                    }
                }
                if buf.len() < at + n {
                    break;
                }
                let (kind, b) = (buf[0], buf[at..at + n].to_vec());
                buf.drain(..at + n);
                match kind & 0xF0 {
                    0x10 => {
                        self.logins.fetch_add(1, SeqCst);
                        assert_eq!(&b[..8], b"\0\x04MQTT\x04\xC2");
                        let mut p = 10;
                        let _id = string(&b, &mut p);
                        let ok = string(&b, &mut p) == "bblp" && string(&b, &mut p) == CODE;
                        send(&mut t, 0x20, &[0, if ok { 0 } else { 5 }])?;
                        if !ok {
                            return None;
                        }
                    }
                    0x80 => {
                        let topic = string(&b, &mut 2);
                        // Real printers drop clients that ask for another serial number.
                        if topic != format!("device/{SERIAL}/report") {
                            return None;
                        }
                        send(&mut t, 0x90, &[b[0], b[1], 0])?;
                        subscribed = true;
                    }
                    0x30 => {
                        let mut p = 0;
                        assert_eq!(string(&b, &mut p), format!("device/{SERIAL}/request"));
                        self.answer(serde_json::from_slice(&b[p..]).unwrap());
                    }
                    0xC0 => send(&mut t, 0xD0, &[])?,
                    _ => return None,
                }
            }
        }
    }

    fn answer(&self, v: Value) {
        if v["info"]["command"] == "get_version" {
            let name = self.product.lock().unwrap().clone();
            self.push
                .lock()
                .unwrap()
                .push(json!({"info": {"command": "get_version", "module": [
                {"name": "esp32", "product_name": ""}, {"name": "ota", "product_name": name}]}}));
        } else if v["pushing"]["command"] == "pushall" {
            let full = self.full.lock().unwrap().clone();
            self.push.lock().unwrap().push(full);
        } else {
            let mut a = v["print"].clone();
            self.asked.lock().unwrap().push(v);
            let ok = !self.refuse_commands.load(SeqCst);
            a["result"] = json!(if ok { "SUCCESS" } else { "failed" });
            a["reason"] = json!(if ok { "" } else { "mqtt message verify failed" });
            self.say(a);
        }
    }

    fn talk_ftp(&self, mut t: Tls, c: &Arc<ServerConfig>) -> Option<()> {
        fn say(t: &mut Tls, s: &str) -> Option<()> {
            t.write_all(format!("{s}\r\n").as_bytes()).ok()?;
            t.flush().ok()
        }
        say(&mut t, "220-Welcome\r\n220 ready")?;
        let mut data: Option<TcpListener> = None;
        let mut allowed = false;
        loop {
            let mut line = Vec::new();
            while !line.ends_with(b"\r\n") {
                let mut b = [0];
                t.read_exact(&mut b).ok()?;
                line.push(b[0]);
            }
            let line = String::from_utf8(line).unwrap();
            let (cmd, arg) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
            match cmd {
                "USER" => say(&mut t, "331 password?")?,
                "PASS" => {
                    self.logins.fetch_add(1, SeqCst);
                    allowed = arg == CODE;
                    say(
                        &mut t,
                        if allowed {
                            "230 in"
                        } else {
                            "530 Login incorrect."
                        },
                    )?;
                }
                _ if !allowed => say(&mut t, "530 log in first")?,
                "PBSZ" | "PROT" | "TYPE" => say(&mut t, "200 ok")?,
                "PASV" => {
                    let l = TcpListener::bind("127.0.0.1:0").unwrap();
                    let p = l.local_addr().unwrap().port();
                    data = Some(l);
                    // Some printers give a useless address here.
                    say(
                        &mut t,
                        &format!(
                            "227 Entering Passive Mode (0,0,0,0,{},{}).",
                            p >> 8,
                            p & 255
                        ),
                    )?;
                }
                "STOR" if self.no_card.load(SeqCst) => say(&mut t, "553 Could not create file.")?,
                "STOR" => {
                    let tcp = data.take()?.accept().ok()?.0;
                    say(&mut t, "150 send it")?;
                    let mut d = accept(tcp, c)?;
                    // As vsftpd on the X1 does: the data must belong to the same TLS session.
                    if d.conn.handshake_kind() != Some(HandshakeKind::Resumed) {
                        say(&mut t, "522 SSL connection failed; session reuse required")?;
                        continue;
                    }
                    let mut file = Vec::new();
                    let clean = d.read_to_end(&mut file).is_ok();
                    self.files.lock().unwrap().insert(arg.into(), file);
                    // No goodbye on the data connection, like many printers.
                    say(&mut t, if clean { "226 done" } else { "426 cut short" })?;
                }
                "SIZE" => {
                    let n = self.files.lock().unwrap()[arg].len();
                    say(&mut t, &format!("213 {n}"))?;
                }
                _ => return say(&mut t, "221 bye"),
            }
        }
    }
}

fn until(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(10);
    while !f() {
        assert!(Instant::now() < end, "timed out waiting for {what}");
        thread::sleep(Duration::from_millis(10));
    }
}

fn err<T>(r: Result<T, String>) -> String {
    let e = r.err().expect("should have failed");
    assert!(!e.contains(CODE), "the access code leaked: {e}");
    e
}

// ------------------------------------------------------------ files

struct Dir(PathBuf);
impl Dir {
    fn new(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("tessel-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }
    fn put(&self, name: &str, data: &[u8]) -> PathBuf {
        let f = self.0.join(name);
        std::fs::create_dir_all(f.parent().unwrap()).unwrap();
        std::fs::write(&f, data).unwrap();
        f
    }
}
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut dir) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let mut e = DeflateEncoder::new(Vec::new(), Compression::default());
        e.write_all(data).unwrap();
        let body = e.finish().unwrap();
        let mut c = Crc::new();
        c.update(data);
        let mut h = vec![20, 0, 0, 0, 8, 0, 0, 0, 0, 0];
        for n in [
            c.sum(),
            body.len() as u32,
            data.len() as u32,
            name.len() as u32,
        ] {
            h.extend(n.to_le_bytes());
        }
        let at = out.len() as u32;
        out.extend(b"PK\x03\x04");
        out.extend(&h);
        out.extend(name.as_bytes());
        out.extend(&body);
        dir.extend(b"PK\x01\x02\x14\0");
        dir.extend(&h);
        dir.extend([0; 10]);
        dir.extend(at.to_le_bytes());
        dir.extend(name.as_bytes());
    }
    let (at, n) = (out.len() as u32, files.len() as u16);
    out.extend(&dir);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(n.to_le_bytes());
    out.extend(n.to_le_bytes());
    out.extend((dir.len() as u32).to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0, 0]);
    out
}

/// A sliced file as Bambu Studio writes it, with `filaments` as
/// (1-based index, type) used out of a project that lists `listed`.
fn sliced(printer: &str, listed: usize, filaments: &[(usize, &str)]) -> Vec<u8> {
    let used: String = filaments
        .iter()
        .map(|(i, t)| format!("<filament id=\"{i}\" tray_info_idx=\"GFA00\" type=\"{t}\" color=\"#00AE42\" used_m=\"1\"/>\n"))
        .collect();
    let info = format!(
        "<config><plate><metadata key=\"index\" value=\"1\"/><metadata key=\"printer_model_id\" value=\"\"/><metadata key=\"prediction\" value=\"5400\"/><metadata key=\"weight\" value=\"21.50\"/>{used}</plate></config>"
    );
    let set = json!({"printer_model": printer, "nozzle_diameter": ["0.4"], "filament_type": vec!["PLA"; listed]});
    // Incompressible, so the file is large and any lost byte shows.
    let mut x = 7u32;
    let gcode: Vec<u8> = (0..700_001)
        .map(|_| {
            x = x.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (x >> 24) as u8
        })
        .collect();
    zip(&[
        ("Metadata/plate_1.gcode", &gcode),
        ("Metadata/slice_info.config", info.as_bytes()),
        (
            "Metadata/project_settings.config",
            set.to_string().as_bytes(),
        ),
    ])
}

// ------------------------------------------------------------ tests

fn is_shareable<T: Send + Sync>() {}

#[test]
fn announcements_become_printers() {
    is_shareable::<Link>();
    let say = |code: &str| {
        format!(
            "NOTIFY * HTTP/1.1\r\nHOST: 239.255.255.250:1900\r\nServer: UPnP/1.0\r\nLocation: 192.168.1.20\r\nNT: urn:bambulab-com:device:3dprinter:1\r\nUSN: {SERIAL}\r\nCache-Control: max-age=1800\r\nDevModel.bambu.com: {code}\r\nDevName.bambu.com: Garage\r\nDevConnect.bambu.com: lan\r\n\r\n"
        )
    };
    let p = parse_announcement(say("C12").as_bytes()).unwrap();
    assert_eq!(
        (&*p.name, &*p.ip, &*p.serial, &*p.model),
        ("Garage", "192.168.1.20", SERIAL, "P1S")
    );
    assert!(p.access_code.is_empty() && p.fingerprint.is_none());
    for (code, name) in [
        ("N1", "A1 mini"),
        ("N2S", "A1"),
        ("3DPrinter-X1-Carbon", "X1 Carbon"),
        ("BL-P001", "X1 Carbon"),
        ("O1D", "H2D"),
        ("Z99", "Z99"),
    ] {
        assert_eq!(
            parse_announcement(say(code).as_bytes()).unwrap().model,
            name
        );
    }
    assert!(parse_announcement(say("C12").replace("bambulab", "other").as_bytes()).is_none());
    assert!(
        parse_announcement(
            say("C12")
                .replace("192.168.1.20", "evil.example")
                .as_bytes()
        )
        .is_none()
    );
    assert!(parse_announcement(say("C12").replace(SERIAL, "a/#").as_bytes()).is_none());
    assert!(parse_announcement(b"\xff\xfe").is_none());

    // And over a real socket, on a free port.
    let port = UdpSocket::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let talk = thread::spawn(move || {
        let s = UdpSocket::bind("127.0.0.1:0").unwrap();
        for _ in 0..8 {
            s.send_to(say("C11").as_bytes(), ("127.0.0.1", port))
                .unwrap();
            thread::sleep(Duration::from_millis(50));
        }
    });
    let found = discover_on(&[port], 0.5).unwrap();
    talk.join().unwrap();
    assert_eq!(found.len(), 1, "one printer, however often it speaks");
    assert_eq!(found[0].model, "P1P");
}

#[test]
fn status_merges_partial_updates() {
    let fake = Fake::start(OLD, OLD);
    let link = Link::connect(&fake.printer()).unwrap();
    let s = link.status();
    assert!(s.online);
    assert_eq!(
        (&*s.state, s.nozzle, s.bed, &*s.error),
        ("idle", 25.5, 24.0, "")
    );
    let trays: Vec<_> = s
        .ams
        .iter()
        .map(|t| (t.slot, &*t.material, &*t.color))
        .collect();
    assert_eq!(
        trays,
        [
            (0, "PLA", "#f95959"),
            (1, "PETG", "#000000"),
            (2, "PLA", "#dfe2e3"),
            (3, "", "")
        ]
    );

    fake.say(json!({"command": "push_status", "msg": 1, "gcode_state": "RUNNING", "subtask_name": "vase", "mc_percent": 12, "mc_remaining_time": 95, "layer_num": 7, "total_layer_num": 200, "nozzle_target_temper": 220}));
    fake.say(json!({"command": "push_status", "msg": 1, "nozzle_temper": 219.5}));
    // Slot 1 was emptied, slot 3 filled; a second AMS appears.
    fake.say(json!({"msg": 1, "ams": {"ams_exist_bits": "3", "tray_exist_bits": "1d", "ams": [
        {"id": "0", "tray": [{"id": "1"}, {"id": "3", "tray_type": "ABS", "tray_color": "FFFFFFFF"}]},
        {"id": "1", "tray": [{"id": "0", "tray_type": "TPU", "tray_color": "112233FF"}]}]}}));
    until("the updates", || link.status().ams.len() == 5);
    let s = link.status();
    assert_eq!(
        (
            &*s.state,
            s.percent,
            s.minutes_left,
            s.layer,
            s.layers,
            &*s.file
        ),
        ("printing", 12, 95, 7, 200, "vase")
    );
    assert_eq!(
        (s.nozzle, s.nozzle_target, s.bed),
        (219.5, 220.0, 24.0),
        "what wasn't sent stays"
    );
    let trays: Vec<_> = s.ams.iter().map(|t| (t.slot, &*t.material)).collect();
    assert_eq!(
        trays,
        [(0, "PLA"), (1, ""), (2, "PLA"), (3, "ABS"), (4, "TPU")]
    );

    fake.say(json!({"command": "push_status", "gcode_state": "PAUSE", "print_error": 0x0300_8004}));
    until("the error", || link.status().state == "paused");
    assert!(link.status().error.contains("filament has run out"));
    fake.say(json!({"command": "push_status", "print_error": 0, "hms": [{"attr": 0x0300_0100, "code": 0x0001_0008}]}));
    until("the alert", || {
        link.status().error.contains("0300-0100-0001-0008")
    });
    fake.say(json!({"command": "push_status", "hms": []}));
    until("the all-clear", || link.status().error.is_empty());
}

#[test]
fn pause_resume_stop() {
    let fake = Fake::start(NEW, NEW);
    let link = Link::connect(&fake.printer()).unwrap();
    link.pause().unwrap();
    link.resume().unwrap();
    link.stop().unwrap();
    let asked = fake.asked.lock().unwrap().clone();
    let names: Vec<_> = asked
        .iter()
        .map(|v| v["print"]["command"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["pause", "resume", "stop"]);
    // Developer Mode off, found out by trying…
    fake.refuse_commands.store(true, SeqCst);
    assert!(err(link.pause()).contains("turn on Developer Mode"));
    // …and announced by the printer: then nothing is even sent.
    fake.say(json!({"command": "push_status", "fun": "3EC1AFFF9CFF", "mc_percent": 1}));
    until("the flag", || link.status().percent == 1);
    assert!(err(link.stop()).contains("turn on Developer Mode"));
    assert_eq!(fake.asked.lock().unwrap().len(), 4);
}

#[test]
fn wrong_access_code_and_serial() {
    let fake = Fake::start(OLD, OLD);
    let mut p = fake.printer();
    p.access_code = "00000000".into();
    let e = err(Link::connect(&p));
    assert!(
        e.contains("refused the access code") && !e.contains("00000000"),
        "{e}"
    );
    p.access_code = " ".into();
    assert!(err(Link::connect(&p)).contains("Enter the printer's access code"));
    let mut p = fake.printer();
    p.serial = "01P00A000000000".into();
    assert!(err(Link::connect(&p)).contains("serial number"));
    p.serial = "x/#".into();
    assert!(err(Link::connect(&p)).contains("serial number"));

    // The upload has its own login.
    let p = fake.printer();
    let link = Link::connect(&p).unwrap();
    let d = Dir::new("login");
    let f = d.put("a.gcode.3mf", &sliced("Bambu Lab P1S", 1, &[(1, "PLA")]));
    let wrong = Printer {
        access_code: "11111111".into(),
        ..p
    };
    assert!(err(send(&wrong, &link, &f, false, None)).contains("refused the access code"));

    // Nobody there.
    let gone = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let p = Printer {
        mqtt_port: Some(gone),
        ..fake.printer()
    };
    assert!(err(Link::connect(&p)).contains("LAN Only Mode"));
}

#[test]
fn a_changed_certificate_is_refused() {
    let fake = Fake::start(OLD, OLD);
    let mut p = fake.printer();
    let link = Link::connect(&p).unwrap();
    let print = link.fingerprint();
    assert_eq!(print.len(), 64);
    p.fingerprint = Some(print.clone());
    assert_eq!(Link::connect(&p).unwrap().fingerprint(), print);
    // Written the way other tools show it.
    let pairs: Vec<_> = print
        .as_bytes()
        .chunks(2)
        .map(|c| String::from_utf8_lossy(c).to_uppercase())
        .collect();
    p.fingerprint = Some(pairs.join(":"));
    Link::connect(&p).unwrap();

    let other = Fake::start(NEW, NEW);
    let p2 = Printer {
        fingerprint: Some(print),
        ..other.printer()
    };
    let e = err(Link::connect(&p2));
    assert!(
        e.contains("certificate is not the one") && e.contains("add it again"),
        "{e}"
    );
    assert_eq!(
        other.logins.load(SeqCst),
        0,
        "the access code must never be sent"
    );

    // The same for the file side alone, even when the printer was never saved.
    let mixed = Fake::start(OLD, NEW);
    let p3 = mixed.printer();
    let link = Link::connect(&p3).unwrap();
    let d = Dir::new("cert");
    let f = d.put("a.gcode.3mf", &sliced("Bambu Lab P1S", 1, &[(1, "PLA")]));
    let before = mixed.logins.load(SeqCst);
    assert!(err(send(&p3, &link, &f, false, None)).contains("certificate is not the one"));
    assert_eq!(mixed.logins.load(SeqCst), before);
}

#[test]
fn upload_is_byte_for_byte_and_starts_nothing() {
    let fake = Fake::start(OLD, OLD);
    let p = fake.printer();
    let link = Link::connect(&p).unwrap();
    let d = Dir::new("upload");
    let data = sliced("Bambu Lab P1S", 1, &[(1, "PLA")]);
    assert!(data.len() > 500_000);
    let f = d.put("My väse (2).gcode.3mf", &data);
    send(&p, &link, &f, false, None).unwrap();
    let files = fake.files.lock().unwrap().clone();
    assert_eq!(files.keys().collect::<Vec<_>>(), ["My_v_se__2_.gcode.3mf"]);
    assert!(
        files.values().next().unwrap() == &data,
        "bytes changed on the way"
    );
    assert!(fake.asked.lock().unwrap().is_empty(), "nothing may start");

    fake.no_card.store(true, SeqCst);
    assert!(err(send(&p, &link, &f, false, None)).contains("microSD card"));
    let plain = d.put("plain.3mf", &zip(&[("3D/3dmodel.model", b"<model/>")]));
    assert!(err(send(&p, &link, &plain, false, None)).contains("hasn't been sliced"));
    let junk = d.put("junk.3mf", b"PK\x05\x06");
    assert!(err(send(&p, &link, &junk, false, None)).contains("isn't a 3MF"));
}

#[test]
fn the_exact_print_command() {
    let fake = Fake::start(NEW, NEW);
    let p = fake.printer();
    let link = Link::connect(&p).unwrap();
    let d = Dir::new("print");
    let f = d.put(
        "bracket.gcode.3mf",
        &sliced("Bambu Lab P1S", 1, &[(1, "PLA")]),
    );
    send(&p, &link, &f, true, Some(2)).unwrap();
    assert!(fake.files.lock().unwrap().contains_key("bracket.gcode.3mf"));
    let mut asked = fake.asked.lock().unwrap().clone();
    assert_eq!(asked.len(), 1);
    let id = asked[0]["print"]
        .as_object_mut()
        .unwrap()
        .remove("sequence_id")
        .unwrap();
    assert!(id.as_str().unwrap().parse::<u64>().is_ok());
    assert_eq!(
        asked[0],
        json!({"print": {
            "command": "project_file",
            "param": "Metadata/plate_1.gcode",
            "url": "file:///sdcard/bracket.gcode.3mf",
            "file": "bracket.gcode.3mf",
            "subtask_name": "bracket",
            "project_id": "0", "profile_id": "0", "task_id": "0", "subtask_id": "0",
            "bed_type": "auto",
            "bed_leveling": true, "auto_bed_leveling": 1,
            "flow_cali": true, "extrude_cali_flag": 1,
            "vibration_cali": true, "layer_inspect": true, "timelapse": false,
            "use_ams": true,
            "ams_mapping": [2],
            "ams_mapping2": [{"ams_id": 0, "slot_id": 2}],
        }})
    );

    // The spool holder.
    send(&p, &link, &f, true, None).unwrap();
    let c = fake.asked.lock().unwrap()[1]["print"].clone();
    assert_eq!(
        (&c["use_ams"], &c["ams_mapping"]),
        (&json!(false), &json!([-1]))
    );
    // The third filament of a project of three: the mapping follows the project's list.
    let f3 = d.put(
        "third.gcode.3mf",
        &sliced("Bambu Lab P1S", 3, &[(3, "PLA")]),
    );
    send(&p, &link, &f3, true, Some(0)).unwrap();
    assert_eq!(
        fake.asked.lock().unwrap()[2]["print"]["ams_mapping"],
        json!([-1, -1, 0])
    );
}

#[test]
fn newer_printers_take_an_ftp_address() {
    let fake = Fake::start(NEW, NEW);
    *fake.product.lock().unwrap() = "Bambu Lab P2S".into();
    let p = Printer {
        model: "P2S".into(),
        ..fake.printer()
    };
    let link = Link::connect(&p).unwrap();
    let d = Dir::new("p2s");
    let f = d.put("a.gcode.3mf", &sliced("Bambu Lab P2S", 1, &[(1, "PLA")]));
    send(&p, &link, &f, true, Some(0)).unwrap();
    assert_eq!(
        fake.asked.lock().unwrap()[0]["print"]["url"],
        "ftp:///a.gcode.3mf"
    );
}

#[test]
fn prints_that_must_not_start() {
    let fake = Fake::start(OLD, OLD);
    let p = fake.printer();
    let link = Link::connect(&p).unwrap();
    let d = Dir::new("refuse");
    let ok = d.put("ok.gcode.3mf", &sliced("Bambu Lab P1S", 1, &[(1, "PLA")]));
    let no = |f: &Path, slot, want: &str| {
        let e = err(send(&p, &link, f, true, slot));
        assert!(e.contains(want), "{e}");
    };
    let other = d.put("a1.gcode.3mf", &sliced("Bambu Lab A1", 1, &[(1, "PLA")]));
    no(
        &other,
        None,
        "sliced for Bambu Lab A1, but this printer is a P1S",
    );
    let two = d.put(
        "two.gcode.3mf",
        &sliced("Bambu Lab P1S", 2, &[(1, "PLA"), (2, "PETG")]),
    );
    no(&two, Some(0), "several filaments");
    no(&ok, Some(1), "slot 2 holds PETG");
    no(&ok, Some(3), "slot 4 is empty");
    no(&ok, Some(9), "slot 10 is empty");
    fake.say(json!({"command": "push_status", "nozzle_diameter": "0.6", "mc_percent": 1}));
    until("the nozzle", || link.status().percent == 1);
    no(&ok, None, "0.6 mm");
    fake.say(json!({"command": "push_status", "nozzle_diameter": "0.4", "gcode_state": "RUNNING"}));
    until("a print", || link.status().state == "printing");
    no(&ok, None, "busy");
    fake.say(json!({"command": "push_status", "gcode_state": "IDLE", "fun": "3EC1AFFF9CFF"}));
    until("the end", || link.status().state == "idle");
    no(&ok, None, "turn on Developer Mode");
    assert!(fake.asked.lock().unwrap().is_empty() && fake.files.lock().unwrap().is_empty());
}

#[test]
fn several_filaments_come_from_their_slots() {
    let fake = Fake::start(OLD, OLD);
    let p = fake.printer();
    let link = Link::connect(&p).unwrap();
    let d = Dir::new("several");
    let two = d.put(
        "two.gcode.3mf",
        &sliced("Bambu Lab P1S", 3, &[(1, "PLA"), (3, "PETG")]),
    );
    send_from(&p, &link, &two, true, &[Some(2), None, Some(1)]).unwrap();
    let c = fake.asked.lock().unwrap()[0]["print"].clone();
    assert_eq!(
        (&c["ams_mapping"], &c["use_ams"]),
        (&json!([2, -1, 1]), &json!(true))
    );
    let e = err(send_from(&p, &link, &two, true, &[Some(1), None, Some(1)]));
    assert!(e.contains("slot 2 holds PETG"), "{e}");
    let e = err(send_from(&p, &link, &two, true, &[Some(0), None, None]));
    assert!(e.contains("Choose the AMS slot that holds the PETG"), "{e}");
    assert_eq!(fake.asked.lock().unwrap().len(), 1);
}

#[test]
fn what_stands_in_the_way_is_said_before_slicing() {
    let fake = Fake::start(OLD, OLD);
    let p = fake.printer();
    let link = Link::connect(&p).unwrap();
    let pla = |slot| [("PLA".to_string(), slot)];
    let look = |want: &[(String, Option<i64>)]| link.look(&p, Some(0.4), want, &[0]);
    let good = look(&pla(Some(0)));
    assert!(good.stop.is_empty() && good.warn.is_empty(), "{good:?}");
    assert!(look(&pla(Some(3))).stop[0].contains("slot 4 is empty"));
    assert!(look(&pla(Some(1))).stop[0].contains("slot 2 holds PETG"));
    assert!(link.look(&p, Some(0.6), &pla(None), &[0]).stop[0].contains("0.4 mm one"));
    fake.say(json!({"command": "push_status", "mc_percent": 1, "vt_tray": {"id": "254", "tray_type": "ABS"}}));
    until("the spool", || link.status().spool == "ABS");
    assert!(look(&pla(None)).warn[0].contains("spool holder has ABS"));
    assert_eq!(link.status().nozzle_size, 0.4);
    fake.say(json!({"command": "push_status", "gcode_state": "RUNNING"}));
    until("a print", || link.status().state == "printing");
    assert_eq!(look(&pla(None)).stop.len(), 1);
    // Nothing was asked of the printer by looking.
    assert!(fake.asked.lock().unwrap().is_empty());
}

#[test]
fn comes_back_after_a_dropped_connection() {
    let fake = Fake::start(OLD, OLD);
    let link = Link::connect(&fake.printer()).unwrap();
    fake.hang_up.store(true, SeqCst);
    until("the drop", || !link.status().online);
    assert!(err(link.pause()).contains("isn't connected"));
    until("the return", || link.status().online);
    link.pause().unwrap();
    assert_eq!(
        fake.asked.lock().unwrap().len(),
        1,
        "the order given while offline must not arrive late"
    );
}

/// A stand-in slicer: it checks nothing, notes how it was called and what
/// settings it got, and hands back a ready-made file.
#[cfg(unix)]
#[test]
fn slicing_uses_bambus_merged_profiles() {
    use std::os::unix::fs::PermissionsExt;
    let d = Dir::new("slice");
    let bbl = |n: &str, v: Value| {
        d.put(
            &format!("Contents/Resources/profiles/BBL/{n}.json"),
            v.to_string().as_bytes(),
        )
    };
    let start = "G28 ; home\n".repeat(20);
    bbl(
        "machine/Bambu Lab P1S",
        json!({"name": "Bambu Lab P1S", "model_id": "C12", "default_bed_type": "Textured PEI Plate"}),
    );
    bbl(
        "machine/base",
        json!({"name": "base", "a": "parent", "b": "parent", "c": "parent", "machine_start_gcode": "short"}),
    );
    bbl(
        "machine/gcode",
        json!({"name": "gcode", "b": "included", "c": "included", "machine_start_gcode": start}),
    );
    bbl(
        "machine/Bambu Lab P1S 0.4 nozzle",
        json!({"type": "machine", "name": "Bambu Lab P1S 0.4 nozzle", "inherits": "base", "include": ["gcode"], "c": "own", "default_print_profile": "0.20mm Standard @BBL X1C"}),
    );
    bbl(
        "process/0.20mm Standard @BBL X1C",
        json!({"type": "process", "layer_height": "0.2"}),
    );
    let on = json!(["Bambu Lab P1S 0.4 nozzle"]);
    bbl(
        "filament/Generic PLA",
        json!({"name": "Generic PLA", "instantiation": "true", "compatible_printers": on}),
    );
    bbl(
        "filament/Generic PLA @BBL A1",
        json!({"name": "Generic PLA @BBL A1", "instantiation": "true", "compatible_printers": ["Bambu Lab A1 0.4 nozzle"]}),
    );
    bbl(
        "filament/Bambu PLA Basic @BBL P1S",
        json!({"name": "Bambu PLA Basic @BBL P1S", "instantiation": "true", "compatible_printers": on}),
    );
    // One kept in a subfolder, as Bambu does for the P1P: only the index knows.
    bbl(
        "filament/P1P/Generic PETG @BBL P1P",
        json!({"name": "Generic PETG @BBL P1P", "instantiation": "true", "compatible_printers": on}),
    );
    let list = |kind: &str, names: &[&str]| -> Value {
        names
            .iter()
            .map(|n| json!({"name": n.rsplit('/').next(), "sub_path": format!("{kind}/{n}.json")}))
            .collect()
    };
    let index = json!({
        "machine_model_list": list("machine", &["Bambu Lab P1S"]),
        "machine_list": list("machine", &["base", "gcode", "Bambu Lab P1S 0.4 nozzle"]),
        "process_list": list("process", &["0.20mm Standard @BBL X1C"]),
        "filament_list": list("filament", &["Generic PLA", "Generic PLA @BBL A1", "Bambu PLA Basic @BBL P1S", "P1P/Generic PETG @BBL P1P"]),
    });
    d.put(
        "Contents/Resources/profiles/BBL.json",
        index.to_string().as_bytes(),
    );
    let ready = d.put("ready.3mf", &sliced("Bambu Lab P1S", 1, &[(1, "PLA")]));
    let script = format!(
        "#!/bin/sh\nd='{0}'\nprintf '%s\\n' \"$@\" > \"$d/args\"\ncp machine.json filament.json \"$d/\"\n[ -f \"$d/fail\" ] && exit 206\ncp '{1}' out/job.gcode.3mf\necho '{{\"return_code\": 0}}' > out/result.json\n",
        d.0.display(),
        ready.display()
    );
    let app = d.put("Contents/MacOS/slicer", script.as_bytes());
    std::fs::set_permissions(&app, std::fs::Permissions::from_mode(0o755)).unwrap();
    let model = d.put("model.3mf", b"x");
    let out = d.0.join("new folder/job.gcode.3mf");

    slice_with(&app, &model, "P1S", "PLA", &out).unwrap();
    let read = |n: &str| -> Value {
        serde_json::from_slice(&std::fs::read(d.0.join(n)).unwrap()).unwrap()
    };
    let m = read("machine.json");
    assert_eq!(
        (&m["a"], &m["b"], &m["c"]),
        (&json!("parent"), &json!("included"), &json!("own"))
    );
    assert_eq!(m["name"], "Bambu Lab P1S 0.4 nozzle");
    assert_eq!(m["machine_start_gcode"], start);
    assert_eq!(read("filament.json")["name"], "Generic PLA");
    let args = std::fs::read_to_string(d.0.join("args")).unwrap();
    assert!(
        args.starts_with("--slice\n0\n") && args.contains("--curr-bed-type\nTextured PEI Plate\n"),
        "{args}"
    );
    // The sliced file comes back whole, with the printer's code filled in.
    let made = std::fs::read(&out).unwrap();
    assert!(String::from_utf8_lossy(&made).contains("key=\"printer_model_id\" value=\"C12\""));
    // Bambu's own time and weight can be read back.
    assert_eq!(estimate(&out), Some([90.0, 21.5]));
    let fake = Fake::start(OLD, OLD);
    let p = fake.printer();
    let link = Link::connect(&p).unwrap();
    send(&p, &link, &out, true, Some(0)).unwrap();

    slice_with(&app, &model, "Bambu Lab P1S", "bambu pla basic", &out).unwrap();
    assert_eq!(read("filament.json")["name"], "Bambu PLA Basic @BBL P1S");
    slice_with(&app, &model, "P1S", "petg", &out).unwrap();
    assert_eq!(read("filament.json")["name"], "Generic PETG @BBL P1P");
    assert!(err(slice_with(&app, &model, "P1S", "Wood", &out)).contains("no \"Wood\""));
    assert!(
        err(slice_with(&app, &model, "Ender 3", "PLA", &out)).contains("isn't a Bambu Lab printer")
    );
    // The person's quality takes the place of the default, and the layout stays.
    std::fs::write(
        &app,
        script.replace("cp machine.json", "cp process.json machine.json"),
    )
    .unwrap();
    let q = tessel::slicer::Settings {
        layer: 0.12,
        walls: 6,
        infill: 40.0,
        supports: true,
        ..Default::default()
    };
    slice_quality(&app, &model, "P1S", "PLA", Some(&q), &out).unwrap();
    let r = read("process.json");
    assert_eq!(
        (&r["layer_height"], &r["wall_loops"], &r["enable_support"]),
        (&json!("0.12"), &json!("6"), &json!("1"))
    );
    assert_eq!(r["sparse_infill_density"], "40%");
    assert_eq!(
        (&r["seam_position"], &r["support_threshold_angle"]),
        (&json!("aligned"), &json!("40"))
    );
    let args = std::fs::read_to_string(d.0.join("args")).unwrap();
    assert!(args.contains("--arrange\n0\n"), "{args}");
    slice_with(&app, &model, "P1S", "PLA", &out).unwrap();
    assert_eq!(read("process.json")["layer_height"], "0.2");
    d.put("fail", b"");
    assert!(err(slice_with(&app, &model, "P1S", "PLA", &out)).contains("doesn't fit on the P1S"));
    // A profile without its start sequence must never be used.
    std::fs::remove_file(d.0.join("Contents/Resources/profiles/BBL/machine/gcode.json")).unwrap();
    assert!(err(slice_with(&app, &model, "P1S", "PLA", &out)).contains("missing or incomplete"));
}

/// The G-code in a sliced file that `send` accepted the layout of.
fn plate(file: &[u8]) -> String {
    let name = b"Metadata/plate_1.gcode";
    let mut at = 0;
    loop {
        let n = |i: usize| u16::from_le_bytes([file[at + i], file[at + i + 1]]) as usize;
        assert_eq!(&file[at..at + 4], b"PK\x03\x04");
        let (size, body) = (n(18) | n(20) << 16, at + 30 + n(26) + n(28));
        if &file[at + 30..at + 30 + n(26)] == name {
            let mut out = String::new();
            flate2::read::DeflateDecoder::new(&file[body..body + size])
                .read_to_string(&mut out)
                .unwrap();
            return out;
        }
        at = body + size;
    }
}

/// With the real thing: TESSEL_TEST_SLICER=/path/to/BambuStudio cargo test --test bambu -- --ignored
#[test]
#[ignore = "needs Bambu Studio"]
fn slicing_with_the_real_bambu_studio() {
    let app = PathBuf::from(std::env::var("TESSEL_TEST_SLICER").expect("set TESSEL_TEST_SLICER"));
    let d = Dir::new("real");
    let part =
        |src: &str| tessel::export::threemf(&tessel::script::build_simple(src).unwrap().parts);
    let model = d.put("part.3mf", &part("box(20, 20, 10) - box(5, 5, 30)"));
    for name in [
        "A1 mini",
        "A1",
        "A2L",
        "P1P",
        "P1S",
        "P2S",
        "P3C",
        "X1",
        "X1 Carbon",
        "X1E",
        "H2S",
        "H2D",
        "H2D Pro",
        "H2C",
        "H3C",
        "X2D",
    ] {
        for material in ["PLA", "PETG"] {
            let out = d.0.join("out.gcode.3mf");
            match slice_with(&app, &model, name, material, &out) {
                Ok(()) => {
                    // The printer's own start sequence is in there: it heats and homes.
                    let gcode = plate(&std::fs::read(&out).unwrap());
                    let has = |c: &str| gcode.lines().any(|l| l.trim_start().starts_with(c));
                    assert!(
                        has("G28") && has("M109 S") && has("M190 S"),
                        "{name} {material}: no start sequence"
                    );
                    println!("{name} {material}: {} bytes of G-code", gcode.len());
                }
                Err(e) => panic!("{name} {material}: {e}"),
            }
        }
    }
    let big = d.put("big.3mf", &part("box(900, 900, 10)"));
    println!(
        "{}",
        err(slice_with(
            &app,
            &big,
            "P1S",
            "PLA",
            &d.0.join("big.gcode.3mf")
        ))
    );
}

/// Something to look at the Print tab with, never a real printer:
/// cargo test --test bambu -- --ignored --nocapture a_fake_to_look_at
/// It prints the ports for the app's "printer_connect" call, and says what
/// state it is in from the file named by TESSEL_FAKE_STATE.
#[test]
#[ignore = "runs for ten minutes"]
fn a_fake_to_look_at() {
    let fake = Fake::start(NEW, NEW);
    println!("mqtt {} ftps {}", fake.mqtt, fake.ftps);
    let file = std::env::var("TESSEL_FAKE_STATE").unwrap_or_default();
    let mut last = String::new();
    for _ in 0..600 {
        let now = std::fs::read_to_string(&file).unwrap_or_default();
        if now != last
            && let Ok(v) = serde_json::from_str(&now)
        {
            fake.say(v);
            last = now;
        }
        thread::sleep(Duration::from_secs(1));
    }
}
