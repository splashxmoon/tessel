//! The report as one web page with nothing outside it. All of it sits in
//! ".page", so that the window can show it inside its own.
use super::{Block, Doc};
use std::fmt::Write;

fn safe(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}
pub fn base64(data: &[u8]) -> String {
    const ABC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = c
            .iter()
            .chain([&0, &0])
            .take(3)
            .fold(0u32, |n, b| n << 8 | u32::from(*b));
        for i in 0..4 {
            out.push(if i <= c.len() {
                ABC[(n >> (18 - 6 * i) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

const STYLE: &str = "
body{margin:0;background:#fff}
.page,.page *{box-sizing:border-box}
.page{color-scheme:light;background:#fff;color:#1d1d1f;font:15px/1.5 -apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif}
main{max-width:884px;margin:0 auto;padding:48px 32px 64px}
h1{font-size:30px;line-height:1.2;margin:0 0 12px;letter-spacing:-.01em;overflow-wrap:anywhere}
h2{font-size:20px;margin:40px 0 10px;padding-top:14px;border-top:1px solid #d9d9de}
h3{font-size:15px;margin:24px 0 8px}
p{margin:8px 0;white-space:pre-line;overflow-wrap:anywhere}
dl{display:flex;flex-wrap:wrap;gap:4px 28px;margin:0;color:#55555c}
dl div{display:flex;gap:6px}dt{color:#77777f}dd{margin:0;color:#1d1d1f}
.verdict{font-size:18px;font-weight:600;padding:12px 16px;border-radius:8px;background:#f2f2f5}
.good{background:#e6f4ea;color:#14532d}.warn{background:#fdf3dc;color:#6b4300}.bad{background:#fdeaea;color:#8a1c1c}
table{border-collapse:collapse;width:100%;margin:10px 0;table-layout:fixed;font-size:14px}
th,td{text-align:left;vertical-align:top;padding:7px 12px 7px 0;border-bottom:1px solid #e7e7eb;overflow-wrap:anywhere}
th{color:#66666e;font-weight:500}td:first-child{font-weight:500}
figure{margin:16px 0}img{display:block;max-width:100%;height:auto;border-radius:6px}
figcaption{color:#66666e;font-size:13px;margin-top:6px}
ul{margin:8px 0;padding-left:20px}li{margin:4px 0;overflow-wrap:anywhere}
pre{font:12px/1.5 ui-monospace,Menlo,Consolas,monospace;background:#f6f6f8;padding:14px;border-radius:8px;white-space:pre-wrap;overflow-wrap:anywhere}
a{color:#0b57d0}
@media(max-width:560px){main{padding:24px 16px}}
@media print{main{max-width:none;padding:0}h2,h3{break-after:avoid}tr,figure,li{break-inside:avoid}}
";

pub fn page(d: &Doc) -> String {
    let mut s = format!(
        "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\"><title>{0}</title><style>{STYLE}</style></head><body><div class=\"page\"><main>\n<h1>{0}</h1>\n<dl>",
        safe(&d.title)
    );
    for (k, v) in &d.about {
        let _ = write!(s, "<div><dt>{k}</dt><dd>{}</dd></div>", safe(v));
    }
    s.push_str("</dl>\n");
    for b in &d.blocks {
        let _ = match b {
            Block::Heading(t) => writeln!(s, "<h2>{}</h2>", safe(t)),
            Block::Under(t) => writeln!(s, "<h3>{}</h3>", safe(t)),
            Block::Text(t) => writeln!(s, "<p>{}</p>", safe(t)),
            Block::Verdict(level, t) => {
                writeln!(s, "<p class=\"verdict {level}\">{}</p>", safe(t))
            }
            Block::List(l) => {
                let all: String = l.iter().map(|t| format!("<li>{}</li>", safe(t))).collect();
                writeln!(s, "<ul>{all}</ul>")
            }
            Block::Code(t) => writeln!(s, "<pre>{}</pre>", safe(t)),
            Block::Picture(i, t) => writeln!(
                s,
                "<figure><img alt=\"{0}\" width=\"{1}\" height=\"{2}\" src=\"data:image/png;base64,{3}\"><figcaption>{0}</figcaption></figure>",
                safe(t),
                i.w,
                i.h,
                base64(&i.png())
            ),
            Block::Table(wide, head, rows) => {
                s.push_str("<table><colgroup>");
                for w in wide {
                    let _ = write!(s, "<col style=\"width:{:.0}%\">", w * 100.0);
                }
                s.push_str("</colgroup>");
                if !head.is_empty() {
                    s.push_str("<thead><tr>");
                    for h in head {
                        let _ = write!(s, "<th scope=\"col\">{h}</th>");
                    }
                    s.push_str("</tr></thead>");
                }
                s.push_str("<tbody>");
                for r in rows {
                    let all: String = r.iter().map(|c| format!("<td>{}</td>", safe(c))).collect();
                    let _ = write!(s, "<tr>{all}</tr>");
                }
                writeln!(s, "</tbody></table>")
            }
        };
    }
    s.push_str("<p class=\"files\">");
    for (name, text) in &d.files {
        let _ = write!(
            s,
            "<a download=\"{0}\" href=\"data:text/plain;charset=utf-8;base64,{1}\">Download {0}</a>  ",
            safe(name),
            base64(text.as_bytes())
        );
    }
    s.push_str("</p>\n</main></div></body></html>\n");
    s
}
