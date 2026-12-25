//! Letters a PDF's own fonts do not have, as outlines out of a font on this
//! computer: the window prints words in Helvetica, which knows only the
//! alphabets of western Europe.
use serde_json::{Map, Value, json};
use std::sync::OnceLock;
use ttf_parser::{Face, OutlineBuilder};

/// Where fonts with many alphabets are, on a Mac, Windows and Linux. The
/// first that has a letter draws it.
const FONTS: [&str; 11] = [
    "/System/Library/Fonts/Supplemental/Arial Unicode.ttf",
    "/System/Library/Fonts/Supplemental/Arial.ttf",
    "/System/Library/Fonts/Apple Symbols.ttf",
    "C:/Windows/Fonts/arial.ttf",
    "C:/Windows/Fonts/msyh.ttc",
    "C:/Windows/Fonts/YuGothM.ttc",
    "C:/Windows/Fonts/malgun.ttf",
    "C:/Windows/Fonts/seguisym.ttf",
    "/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf",
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
];

fn fonts() -> &'static [Vec<u8>] {
    static READ: OnceLock<Vec<Vec<u8>>> = OnceLock::new();
    READ.get_or_init(|| FONTS.iter().filter_map(|p| std::fs::read(p).ok()).collect())
}

/// Alphabets whose letters change shape or place beside each other, or run
/// from right to left. One letter after another would spell them wrong.
fn joins(c: char) -> bool {
    matches!(u32::from(c),
        0x0300..=0x036F | 0x0590..=0x08FF | 0x0900..=0x0DFF | 0x0E31 | 0x0E34..=0x0E3A
        | 0x0E47..=0x0E4E | 0x0EB1 | 0x0EB4..=0x0EBC | 0x0EC8..=0x0ECE | 0x0F00..=0x109F
        | 0x1100..=0x11FF | 0x1780..=0x18AF | 0x200C..=0x200F | 0x20D0..=0x20FF
        | 0xFB1D..=0xFDFF | 0xFE00..=0xFE0F | 0xFE20..=0xFE2F | 0xFE70..=0xFEFC)
}

/// The curves of one letter as short lines, in parts of the letter's size.
struct Pen {
    k: f64,
    lines: Vec<Vec<[f64; 2]>>,
}
impl Pen {
    fn go(&mut self, x: f64, y: f64) {
        let round = |n: f64| (n * 1e4).round() / 1e4;
        let p = [round(x), round(y)];
        if let Some(l) = self.lines.last_mut() {
            l.push(p);
        }
    }
    fn at(&self, x: f32, y: f32) -> [f64; 2] {
        [f64::from(x) * self.k, f64::from(y) * self.k]
    }
    fn curve(&mut self, b: [f64; 2], c: [f64; 2], d: [f64; 2]) {
        let Some(a) = self.lines.last().and_then(|l| l.last()).copied() else {
            return;
        };
        for i in 1..=8 {
            let t = f64::from(i) / 8.0;
            let u = 1.0 - t;
            let mix = |i: usize| {
                a[i] * u * u * u + 3.0 * (b[i] * u * u * t + c[i] * u * t * t) + d[i] * t * t * t
            };
            self.go(mix(0), mix(1));
        }
    }
}
impl OutlineBuilder for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.lines.push(Vec::new());
        let p = self.at(x, y);
        self.go(p[0], p[1]);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        let p = self.at(x, y);
        self.go(p[0], p[1]);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        let Some(a) = self.lines.last().and_then(|l| l.last()).copied() else {
            return;
        };
        let (q, d) = (self.at(x1, y1), self.at(x, y));
        // The same curve with one more handle.
        let near = |e: [f64; 2]| {
            [
                e[0] + (q[0] - e[0]) * 2.0 / 3.0,
                e[1] + (q[1] - e[1]) * 2.0 / 3.0,
            ]
        };
        self.curve(near(a), near(d), d);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        let (b, c, d) = (self.at(x1, y1), self.at(x2, y2), self.at(x, y));
        self.curve(b, c, d);
    }
    fn close(&mut self) {}
}

/// Each letter of `text`: how far it moves the next one, and its outline, for
/// letters of size 1. Says which it cannot draw, rather than leave them out.
pub fn letters(text: &str) -> Result<Value, String> {
    let faces: Vec<Face> = fonts()
        .iter()
        .filter_map(|b| Face::parse(b, 0).ok())
        .collect();
    let (mut out, mut missing, mut joined) = (Map::new(), String::new(), String::new());
    for c in text.chars().take(5000) {
        let key = c.to_string();
        if out.contains_key(&key) || missing.contains(c) || joined.contains(c) {
            continue;
        }
        if joins(c) {
            joined.push(c);
            continue;
        }
        let Some((f, g)) = faces
            .iter()
            .find_map(|f| f.glyph_index(c).map(|g| (f, g)))
        else {
            missing.push(c);
            continue;
        };
        let mut pen = Pen {
            k: 1.0 / f64::from(f.units_per_em()),
            lines: Vec::new(),
        };
        f.outline_glyph(g, &mut pen);
        let w = f64::from(f.glyph_hor_advance(g).unwrap_or(0)) * pen.k;
        out.insert(key, json!({"w": w, "lines": pen.lines}));
    }
    if !joined.is_empty() {
        return Err(format!(
            "A PDF from here cannot spell \"{joined}\" right yet: those letters change shape beside each other. Save a DXF, or write those words another way."
        ));
    }
    if !missing.is_empty() {
        return Err(format!(
            "No font on this computer has \"{missing}\", so it cannot be printed."
        ));
    }
    Ok(json!({"letters": out}))
}
