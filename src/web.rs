//! Fetching a file from the web for an agent: a logo, a drawing, a data sheet.
//! The system's curl does the talking; addresses inside this computer or its
//! network are refused, also when a public one leads there.
use std::net::{IpAddr, ToSocketAddrs};
use std::path::Path;
use std::process::Command;

const MOST: usize = 25_000_000;

/// The file at `url`, and the address it was finally found at.
pub fn get(url: &str, dir: &Path) -> Result<(String, Vec<u8>), String> {
    let mut url = url.trim().to_string();
    let to = dir.join("download");
    for _ in 0..6 {
        let (host, port) = place(&url).ok_or(format!("{url} is not a web address."))?;
        let ip = (host.trim_matches(['[', ']']), port)
            .to_socket_addrs()
            .map_err(|_| format!("{host} could not be found."))?
            .map(|a| a.ip())
            .collect::<Vec<_>>();
        if ip.is_empty() || !ip.iter().all(public) {
            return Err(format!("{host} is not a public web address."));
        }
        let ip = ip.iter().find(|i| i.is_ipv4()).unwrap_or(&ip[0]);
        let _ = std::fs::remove_file(&to);
        let out = Command::new("curl")
            // -q: the person's own curl settings do not apply here.
            .args(["-q", "-sS", "-g", "--compressed"])
            .args(["--proto", "=http,https", "--max-time", "40"])
            .args(["--max-filesize", &MOST.to_string()])
            .args(["--resolve", &format!("{host}:{port}:{ip}")])
            .args(["-A", "Mozilla/5.0 (compatible; Tessel)"])
            .args(["-w", "%{http_code}\n%{redirect_url}", "-o"])
            .arg(&to)
            .args(["--url", &url])
            .output()
            .map_err(|e| format!("Could not start the download: {e}"))?;
        if !out.status.success() {
            let why = String::from_utf8_lossy(&out.stderr);
            return Err(format!("{url} did not load. {}", why.trim()));
        }
        let told = String::from_utf8_lossy(&out.stdout).into_owned();
        let (code, next) = told.split_once('\n').unwrap_or((&told, ""));
        if code.starts_with('3') && !next.is_empty() {
            url = next.trim().into();
            continue;
        }
        if !code.starts_with('2') {
            return Err(format!("{url} answered with {code}."));
        }
        let data = std::fs::read(&to).unwrap_or_default();
        let _ = std::fs::remove_file(&to);
        if data.len() > MOST {
            return Err(format!("{url} is too large."));
        }
        return Ok((url, data));
    }
    Err("That address keeps leading somewhere else.".into())
}

/// Host and port of a plain web address.
fn place(url: &str) -> Option<(String, u16)> {
    if url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return None;
    }
    let (rest, usual) = match url.strip_prefix("https://") {
        Some(r) => (r, 443),
        None => (url.strip_prefix("http://")?, 80),
    };
    let at = rest.split(['/', '?', '#', '\\']).next()?;
    let (host, port) = match at.rsplit_once(':') {
        Some((h, p)) if !p.ends_with(']') => (h, p.parse().ok()?),
        _ => (at, usual),
    };
    (!host.is_empty() && !host.contains('@')).then(|| (host.to_string(), port))
}

fn public(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(a) => {
            let o = a.octets();
            !(a.is_private()
                || a.is_loopback()
                || a.is_link_local()
                || a.is_broadcast()
                || a.is_multicast()
                || o[0] == 0
                || (o[0] == 100 && o[1] & 0xc0 == 64))
        }
        IpAddr::V6(a) => match a.to_ipv4_mapped() {
            Some(v4) => public(&IpAddr::V4(v4)),
            None => {
                let s = a.segments()[0];
                !(a.is_loopback()
                    || a.is_unspecified()
                    || a.is_multicast()
                    || s & 0xfe00 == 0xfc00
                    || s & 0xffc0 == 0xfe80)
            }
        },
    }
}

pub fn is_page(data: &[u8]) -> bool {
    let start = String::from_utf8_lossy(&data[..data.len().min(600)]).to_lowercase();
    start.contains("<!doctype html") || start.contains("<html")
}

/// What an agent needs of a page: its words, the files it names and the
/// drawings inside it, which is where most sites keep their logo.
pub fn page(url: &str, html: &str) -> String {
    let mut files: Vec<String> = Vec::new();
    for key in ["href=", "src=", "content=", "srcset="] {
        for (at, _) in html.match_indices(key) {
            let rest = &html[at + key.len()..];
            let Some(q) = rest.chars().next().filter(|c| "\"'".contains(*c)) else {
                continue;
            };
            let v = rest[1..].split(q).next().unwrap_or("");
            let v = v
                .split_whitespace()
                .next()
                .unwrap_or("")
                .replace("&amp;", "&");
            let end = v.split(['?', '#']).next().unwrap_or("").to_lowercase();
            let wanted = [
                ".svg", ".png", ".jpg", ".jpeg", ".webp", ".gif", ".ico", ".pdf", ".stl", ".dxf",
            ];
            if wanted.iter().any(|w| end.ends_with(w)) && !v.starts_with("data:") {
                let full = join(url, &v);
                if !files.contains(&full) {
                    files.push(full);
                }
            }
        }
    }
    // A logo is what is usually wanted, so it should not be cut off.
    files.sort_by_key(|f| !(f.contains("logo") || f.contains("icon") || f.ends_with(".svg")));
    files.truncate(40);
    let mut s = format!("Files it names:\n{}\n", files.join("\n"));
    let mut left = 24_000;
    let mut drawings = 0;
    for (at, _) in html.match_indices("<svg") {
        let Some(end) = html[at..].find("</svg>") else {
            break;
        };
        let one = &html[at..at + end + 6];
        if one.len() <= left && one.contains("d=") && !s.contains(one) {
            left -= one.len();
            drawings += 1;
            s.push_str(&format!("Drawing {drawings} inside the page:\n{one}\n"));
        }
        if drawings == 6 {
            break;
        }
    }
    let words: String = words(html).chars().take(5000).collect();
    s.push_str(&format!("Its words:\n{words}"));
    s
}

fn words(html: &str) -> String {
    let mut out = String::new();
    let mut rest = html;
    while let Some(at) = rest.find('<') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let skip = ["script", "style", "svg", "head"]
            .iter()
            .find(|t| {
                rest.get(1..1 + t.len())
                    .is_some_and(|x| x.eq_ignore_ascii_case(t))
                    && !rest[1 + t.len()..].starts_with(|c: char| c.is_ascii_alphanumeric())
            })
            .and_then(|t| rest.find(&format!("</{t}")));
        rest = &rest[skip.unwrap_or(0)..];
        rest = rest.find('>').map_or("", |e| &rest[e + 1..]);
        out.push(' ');
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn join(base: &str, to: &str) -> String {
    if to.contains("://") {
        return to.into();
    }
    let (scheme, rest) = base.split_once("://").unwrap_or(("https", base));
    if to.starts_with("//") {
        return format!("{scheme}:{to}");
    }
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    let host = rest.split('/').next().unwrap_or("");
    if to.starts_with('/') {
        return format!("{scheme}://{host}{to}");
    }
    let folder = rest.rsplit_once('/').map_or(rest, |(f, _)| f);
    format!("{scheme}://{folder}/{to}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_on_the_public_web() {
        let dir = std::env::temp_dir();
        for bad in [
            "file:///etc/hosts",
            "ftp://example.com/a",
            "http://127.0.0.1:8080/",
            "http://localhost/",
            "http://192.168.1.1/",
            "http://10.0.0.1/",
            "http://169.254.169.254/latest",
            "http://[::1]/",
            "http://[::ffff:127.0.0.1]/",
            "https://user@example.com/",
            "https://a b.com",
            "-o/tmp/x",
        ] {
            assert!(get(bad, &dir).is_err(), "{bad}");
        }
        assert_eq!(place("https://a.com:81/x"), Some(("a.com".into(), 81)));
        assert_eq!(place("http://a.com?x=1:2"), Some(("a.com".into(), 80)));
        assert!(public(&"93.184.216.34".parse().unwrap()));
    }

    #[test]
    fn finds_the_logo_of_a_page() {
        let html = r##"<!DOCTYPE html><html><head><link rel=icon href="/icon.png?v=1&amp;b=2"><style>p{}</style></head>
            <body><header><svg viewBox="0 0 9 9"><path d="M0 0h9v9z"/></svg></header><p>Hello <b>there</b></p>
            <img src="img/a.jpg"><img src="//cdn.x.com/b.webp"><script>var a="<p>";</script></body></html>"##;
        assert!(is_page(html.as_bytes()));
        let s = page("https://x.com/a/b?c", html);
        for want in [
            "https://x.com/icon.png?v=1&b=2",
            "https://x.com/a/img/a.jpg",
            "https://cdn.x.com/b.webp",
            "M0 0h9v9z",
            "Its words:\nHello there",
        ] {
            assert!(s.contains(want), "{want} in {s}");
        }
        assert!(!s.contains("var a"));
    }
}
