//! The report as a PDF, written by hand: pages of text in the fonts every
//! reader has (Helvetica and Courier, ISO 32000-1, 9.6.2.2), lines, and
//! pictures. Those fonts hold the letters of western Europe; what they do not
//! have is written another way where there is one, and as "?" where not.
use super::{Block, Doc};
use crate::raster::Image;
use flate2::{Compression, write::ZlibEncoder};
use std::io::Write;

/// Widths of space to "~", thousandths of the size: Adobe's font metrics.
const PLAIN: [u16; 95] = [
    278, 278, 355, 556, 556, 889, 667, 191, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 278, 278, 584, 584, 584, 556, 1015, 667, 667, 722, 722, 667,
    611, 778, 722, 278, 500, 667, 556, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 278, 278, 278, 469, 556, 333, 556, 556, 500, 556, 556, 278, 556, 556, 222, 222, 500,
    222, 833, 556, 556, 556, 556, 333, 500, 278, 556, 500, 722, 500, 500, 500, 334, 260, 334, 584,
];
const BOLD: [u16; 95] = [
    278, 333, 474, 556, 556, 889, 722, 238, 333, 333, 389, 584, 278, 333, 278, 278, 556, 556, 556,
    556, 556, 556, 556, 556, 556, 556, 333, 333, 584, 584, 584, 611, 975, 722, 722, 722, 722, 667,
    611, 778, 722, 278, 556, 722, 611, 833, 722, 778, 667, 778, 722, 667, 611, 722, 667, 944, 667,
    667, 611, 333, 278, 333, 584, 556, 333, 556, 611, 556, 611, 556, 333, 611, 611, 278, 278, 556,
    278, 889, 611, 611, 611, 611, 389, 556, 333, 611, 556, 778, 556, 556, 500, 389, 280, 389, 584,
];

#[derive(Clone, Copy, PartialEq)]
enum Font {
    Plain,
    Bold,
    Code,
}
fn wide(c: u8, f: Font) -> f64 {
    let table = match f {
        Font::Plain => &PLAIN,
        Font::Bold => &BOLD,
        Font::Code => return 0.6,
    };
    f64::from(match c {
        32..=126 => table[usize::from(c) - 32],
        // An accent does not make a letter wider.
        0xC6 => 1000,
        0xE6 => 889,
        0xC0..=0xC5 => table[33],
        0xC7 => table[35],
        0xC8..=0xCB => table[37],
        0xCC..=0xCF => table[41],
        0xD1 => table[46],
        0xD2..=0xD6 | 0xD8 => 778,
        0xD9..=0xDC => table[53],
        0xE0..=0xE5 => table[65],
        0xE7 => table[67],
        0xEC..=0xEF => 278,
        0xB0 => 400,
        0xB2 | 0xB3 | 0xB9 => 333,
        0xB7 | 0x92 => 278,
        _ => 584,
    }) / 1000.0
}

/// A letter as these fonts number them (WinAnsi), or another way to write it.
fn letters(s: &str, lost: &mut bool) -> Vec<u8> {
    let mut out = Vec::new();
    for c in s.chars() {
        match c {
            ' '..='~' | '\n' => out.push(c as u8),
            '\t' => out.extend(b"  "),
            '\u{a1}'..='\u{ff}' => out.push(c as u32 as u8),
            '\u{a0}' | '\u{2009}' | '\u{202f}' => out.push(b' '),
            '€' => out.push(0x80),
            '…' => out.push(0x85),
            '‘' => out.push(0x91),
            '’' => out.push(0x92),
            '“' => out.push(0x93),
            '”' => out.push(0x94),
            '•' => out.push(0x95),
            '–' => out.push(0x96),
            '—' => out.push(0x97),
            '−' => out.push(b'-'),
            '≤' => out.extend(b"<="),
            '≥' => out.extend(b">="),
            '⁴' => out.extend(b"^4"),
            '√' => out.extend(b"sqrt "),
            'π' => out.extend(b"pi"),
            'μ' => out.push(0xB5),
            '\r' | '\u{200b}' | '\u{feff}' => {}
            _ => {
                *lost = true;
                out.push(b'?');
            }
        }
    }
    out
}

/// Lines no wider than `room`: broken at spaces, or inside a word that is
/// too long by itself.
fn wrap(text: &[u8], f: Font, size: f64, room: f64) -> Vec<Vec<u8>> {
    let len = |t: &[u8]| t.iter().map(|c| wide(*c, f)).sum::<f64>() * size;
    let mut out = Vec::new();
    for para in text.split(|c| *c == b'\n') {
        let mut line: Vec<u8> = Vec::new();
        let mut long = 0.0;
        for word in para.split_inclusive(|c| *c == b' ') {
            let bare = len(word.strip_suffix(b" ").unwrap_or(word));
            if long + bare > room && !line.is_empty() {
                out.push(std::mem::take(&mut line));
                long = 0.0;
            }
            for c in word {
                let w = wide(*c, f) * size;
                if *c != b' ' && long + w > room && !line.is_empty() {
                    out.push(std::mem::take(&mut line));
                    long = 0.0;
                }
                line.push(*c);
                long += w;
            }
        }
        out.push(line);
    }
    out
}

const EDGE: f64 = 54.0;
const INK: [f64; 3] = [0.11, 0.11, 0.12];
const GREY: [f64; 3] = [0.38, 0.38, 0.42];
const RULE: [f64; 3] = [0.87, 0.87, 0.89];

struct Pages {
    w: f64,
    h: f64,
    /// Down from the top of the page.
    y: f64,
    pages: Vec<Vec<u8>>,
    pictures: Vec<Vec<u8>>,
    lost: bool,
}
impl Pages {
    fn room(&self) -> f64 {
        self.w - 2.0 * EDGE
    }
    fn turn(&mut self) {
        self.pages.push(Vec::new());
        self.y = EDGE;
    }
    /// Go on to the next page if `tall` does not fit on this one.
    fn need(&mut self, tall: f64) -> bool {
        let over = self.y + tall > self.h - EDGE - 14.0 && self.y > EDGE;
        if over {
            self.turn();
        }
        over
    }
    fn put(&mut self, s: &str) {
        if let Some(p) = self.pages.last_mut() {
            p.extend(s.bytes());
        }
    }
    fn line(&mut self, text: &[u8], x: f64, y: f64, f: Font, size: f64, tone: [f64; 3]) {
        let name = match f {
            Font::Plain => "F1",
            Font::Bold => "F2",
            Font::Code => "F3",
        };
        let up = self.h - y;
        let [r, g, b] = tone;
        self.put(&format!(
            "BT /{name} {size} Tf {r} {g} {b} rg {x:.2} {up:.2} Td ("
        ));
        if let Some(p) = self.pages.last_mut() {
            for c in text {
                if matches!(c, b'(' | b')' | b'\\') {
                    p.push(b'\\');
                }
                p.push(*c);
            }
        }
        self.put(") Tj ET\n");
    }
    fn rule(&mut self, y: f64) {
        let (up, to) = (self.h - y, self.w - EDGE);
        let [r, g, b] = RULE;
        self.put(&format!(
            "{r} {g} {b} RG 0.6 w {EDGE} {up:.2} m {to:.2} {up:.2} l S\n"
        ));
    }
    /// A run of text, broken over lines and pages.
    fn text(&mut self, s: &str, x: f64, f: Font, size: f64, tone: [f64; 3], lead: f64) {
        let t = letters(s, &mut self.lost);
        for l in wrap(&t, f, size, self.w - EDGE - x) {
            self.need(lead);
            self.line(&l, x, self.y + size, f, size, tone);
            self.y += lead;
        }
    }
    fn picture(&mut self, i: &Image, caption: &str) {
        let n = self.pictures.len();
        let head = format!(
            "<< /Type /XObject /Subtype /Image /Width {} /Height {} /ColorSpace /DeviceRGB /BitsPerComponent 8 /Filter /FlateDecode",
            i.w, i.h
        );
        self.pictures.push(stream(&head, &i.rgb));
        let k = (self.room() / i.w as f64).min(330.0 / i.h as f64);
        let (w, h) = (i.w as f64 * k, i.h as f64 * k);
        self.need(h + 24.0);
        let low = self.h - self.y - h;
        self.put(&format!(
            "q {w:.2} 0 0 {h:.2} {EDGE} {low:.2} cm /P{n} Do Q\n"
        ));
        self.y += h + 4.0;
        self.text(caption, EDGE, Font::Plain, 8.5, GREY, 12.0);
        self.y += 6.0;
    }
    fn table(&mut self, shares: &[f64], head: &[&str], rows: &[Vec<String>]) {
        let (size, lead, gap) = (9.0, 12.0, 10.0);
        let room = self.room();
        let at: Vec<(f64, f64)> = shares
            .iter()
            .scan(EDGE, |x, s| {
                let from = *x;
                *x += s * room;
                Some((from, s * room - gap))
            })
            .collect();
        let top = |me: &mut Self| {
            if head.is_empty() {
                return;
            }
            for (h, (x, _)) in head.iter().zip(&at) {
                me.line(h.as_bytes(), *x, me.y + size, Font::Plain, 8.5, GREY);
            }
            me.y += lead + 3.0;
            me.rule(me.y - 1.0);
            me.y += 4.0;
        };
        self.need(3.0 * lead);
        top(self);
        for r in rows {
            let cells: Vec<Vec<Vec<u8>>> = (r.iter().zip(&at).enumerate())
                .map(|(i, (c, (_, w)))| {
                    let f = if i == 0 { Font::Bold } else { Font::Plain };
                    wrap(&letters(c, &mut self.lost), f, size, *w)
                })
                .collect();
            let lines = cells.iter().map(Vec::len).max().unwrap_or(0);
            // A row stays whole unless it is taller than most of a page.
            let tall = (lines as f64 * lead + 8.0).min(self.h / 2.0);
            if self.need(tall) {
                top(self);
            }
            for k in 0..lines {
                if self.need(lead) {
                    top(self);
                }
                for (i, (c, (x, _))) in cells.iter().zip(&at).enumerate() {
                    let f = if i == 0 { Font::Bold } else { Font::Plain };
                    if let Some(l) = c.get(k) {
                        self.line(l, *x, self.y + size, f, size, INK);
                    }
                }
                self.y += lead;
            }
            self.y += 4.0;
            self.rule(self.y - 1.0);
            self.y += 4.0;
        }
        self.y += 6.0;
    }
    fn block(&mut self, b: &Block) {
        match b {
            Block::Heading(t) => {
                // With a few lines of what it is about.
                self.need(90.0);
                self.y += 14.0;
                self.text(t, EDGE, Font::Bold, 15.0, INK, 20.0);
                self.y += 4.0;
            }
            Block::Under(t) => {
                self.need(64.0);
                self.y += 8.0;
                self.text(t, EDGE, Font::Bold, 10.5, INK, 15.0);
                self.y += 2.0;
            }
            Block::Text(t) => {
                self.text(t, EDGE, Font::Plain, 10.0, INK, 14.0);
                self.y += 6.0;
            }
            Block::Verdict(level, t) => {
                let (back, ink) = match *level {
                    "good" => ([0.90, 0.96, 0.92], [0.08, 0.33, 0.18]),
                    "warn" => ([0.99, 0.95, 0.86], [0.42, 0.26, 0.0]),
                    _ => ([0.99, 0.92, 0.92], [0.54, 0.11, 0.11]),
                };
                let l = letters(t, &mut self.lost);
                let l = wrap(&l, Font::Bold, 12.0, self.room() - 24.0);
                let tall = l.len() as f64 * 16.0 + 14.0;
                self.need(tall);
                let (low, wide) = (self.h - self.y - tall, self.room());
                let [r, g, b] = back;
                self.put(&format!(
                    "{r} {g} {b} rg {EDGE} {low:.2} {wide:.2} {tall:.2} re f\n"
                ));
                for (i, l) in l.iter().enumerate() {
                    let y = self.y + 19.0 + i as f64 * 16.0;
                    self.line(l, EDGE + 12.0, y, Font::Bold, 12.0, ink);
                }
                self.y += tall + 12.0;
            }
            Block::List(l) => {
                for t in l {
                    self.need(12.5);
                    self.line(&[0x95], EDGE, self.y + 9.5, Font::Plain, 9.5, GREY);
                    self.text(t, EDGE + 12.0, Font::Plain, 9.5, INK, 12.5);
                    self.y += 3.0;
                }
                self.y += 5.0;
            }
            Block::Code(t) => {
                self.text(t, EDGE, Font::Code, 7.5, INK, 10.0);
                self.y += 6.0;
            }
            Block::Picture(i, t) => self.picture(i, t),
            Block::Table(w, h, r) => self.table(w, h, r),
        }
    }
}

fn stream(head: &str, data: &[u8]) -> Vec<u8> {
    let mut z = ZlibEncoder::new(Vec::new(), Compression::default());
    // Writing to memory does not fail.
    let _ = z.write_all(data);
    let z = z.finish().unwrap_or_default();
    let mut out = format!("{head} /Length {} >>\nstream\n", z.len()).into_bytes();
    out.extend(z);
    out.extend(b"\nendstream");
    out
}
/// Text outside the pages, in any alphabet: UTF-16 with a mark in front.
fn named(s: &str) -> String {
    let hex: String = s.encode_utf16().map(|u| format!("{u:04X}")).collect();
    format!("<FEFF{hex}>")
}

pub fn write(d: &Doc) -> (Vec<u8>, bool) {
    let (w, h) = if d.letter {
        (612.0, 792.0)
    } else {
        (595.28, 841.89)
    };
    let mut p = Pages {
        w,
        h,
        y: 0.0,
        pages: Vec::new(),
        pictures: Vec::new(),
        lost: false,
    };
    p.turn();
    p.text(&d.title, EDGE, Font::Bold, 23.0, INK, 28.0);
    p.y += 4.0;
    for (k, v) in &d.about {
        p.line(k.as_bytes(), EDGE, p.y + 10.0, Font::Plain, 10.0, GREY);
        p.text(v, EDGE + 52.0, Font::Plain, 10.0, INK, 14.0);
    }
    d.blocks.iter().for_each(|b| p.block(b));
    let count = p.pages.len();
    let foot = letters(&d.title, &mut p.lost);
    let foot = wrap(&foot, Font::Plain, 8.0, p.room() - 80.0);
    for i in 0..count {
        p.pages.push(Vec::new());
        if let Some(l) = foot.first() {
            p.line(l, EDGE, h - 30.0, Font::Plain, 8.0, GREY);
        }
        let n = format!("{} of {count}", i + 1);
        let wide: f64 = n.bytes().map(|c| wide(c, Font::Plain)).sum::<f64>() * 8.0;
        p.line(
            n.as_bytes(),
            w - EDGE - wide,
            h - 30.0,
            Font::Plain,
            8.0,
            GREY,
        );
        let end = p.pages.pop().unwrap_or_default();
        p.pages[i].extend(end);
    }

    // Objects: 1 the book, 2 its pages, 3 to 5 the fonts, 6 about it, then
    // the pictures, then two for each page.
    let shots = p.pictures.len();
    let first = 7 + shots;
    let mut all: Vec<Vec<u8>> = Vec::new();
    all.push(b"<< /Type /Catalog /Pages 2 0 R /Lang (en) /ViewerPreferences << /DisplayDocTitle true >> >>".to_vec());
    let kids: String = (0..count)
        .map(|i| format!("{} 0 R ", first + 2 * i))
        .collect();
    all.push(format!("<< /Type /Pages /Count {count} /Kids [{kids}] >>").into_bytes());
    for f in ["Helvetica", "Helvetica-Bold", "Courier"] {
        all.push(
            format!("<< /Type /Font /Subtype /Type1 /BaseFont /{f} /Encoding /WinAnsiEncoding >>")
                .into_bytes(),
        );
    }
    all.push(
        format!(
            "<< /Title {} /Producer (Tessel {}) >>",
            named(&d.title),
            env!("CARGO_PKG_VERSION")
        )
        .into_bytes(),
    );
    all.append(&mut p.pictures);
    let names: String = (0..shots)
        .map(|i| format!("/P{i} {} 0 R ", 7 + i))
        .collect();
    for (i, page) in p.pages.iter().enumerate() {
        all.push(format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Resources << /Font << /F1 3 0 R /F2 4 0 R /F3 5 0 R >> /XObject << {names}>> >> /Contents {} 0 R >>",
            first + 2 * i + 1
        ).into_bytes());
        all.push(stream("<< /Filter /FlateDecode", page));
    }
    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut places = Vec::new();
    for (i, o) in all.iter().enumerate() {
        places.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).bytes());
        out.extend(o);
        out.extend(b"\nendobj\n");
    }
    let table = out.len();
    out.extend(format!("xref\n0 {}\n0000000000 65535 f \n", all.len() + 1).bytes());
    for at in places {
        out.extend(format!("{at:010} 00000 n \n").bytes());
    }
    out.extend(
        format!(
            "trailer\n<< /Size {} /Root 1 0 R /Info 6 0 R >>\nstartxref\n{table}\n%%EOF\n",
            all.len() + 1
        )
        .bytes(),
    );
    (out, p.lost)
}
