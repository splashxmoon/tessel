//! What a person hands to an agent with a message: pictures, PDFs, meshes and
//! text. Each is checked and kept beside the chat, so it can be looked at again.
use crate::mesh::{Mesh, V3};
use crate::raster;
use crate::script::Part;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub struct Attachment {
    /// Its file in the attachments folder.
    pub id: String,
    pub name: String,
    /// "picture", "mesh" (kept as a picture of it), "pdf" or "text".
    pub kind: String,
    /// What is known about it without opening it.
    #[serde(default)]
    pub about: String,
}
impl Attachment {
    /// Where it is, if it is still there. Never outside `dir`.
    pub fn path(&self, dir: &Path) -> Option<PathBuf> {
        file(dir, &self.id)
    }
}

pub fn file(dir: &Path, id: &str) -> Option<PathBuf> {
    let plain = id
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'.');
    let p = dir.join(id);
    (plain && !id.starts_with('.') && !id.contains("..") && p.is_file()).then_some(p)
}

/// Check a file and keep it in `dir`.
pub fn keep(dir: &Path, name: &str, data: &[u8]) -> Result<Attachment, String> {
    static COUNT: AtomicU32 = AtomicU32::new(0);
    // Only the last part, without anything that could upset a prompt.
    let name: String = name
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .chars()
        .filter(|c| !c.is_control() && !"<>`\"".contains(*c))
        .take(80)
        .collect();
    let end = name.rsplit('.').next().unwrap_or("").to_lowercase();
    if data.is_empty() {
        return Err(format!("{name} is empty."));
    }
    // An icon file is usually a folder of PNGs: the largest will do.
    let data = icon(data).unwrap_or(data);
    let (kind, ext, about, body) = if data.starts_with(b"\x89PNG") {
        ("picture", "png", String::new(), None)
    } else if data.starts_with(b"\xff\xd8\xff") {
        ("picture", "jpg", String::new(), None)
    } else if data.starts_with(b"GIF8") {
        ("picture", "gif", String::new(), None)
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        ("picture", "webp", String::new(), None)
    } else if data.starts_with(b"%PDF") {
        ("pdf", "pdf", String::new(), None)
    } else if end == "stl" {
        let mesh = stl(data).ok_or(format!("{name} is not a mesh Tessel can read."))?;
        let (lo, hi) = mesh.bounds();
        let about = format!(
            "{:.2} x {:.2} x {:.2} mm, from ({:.2}, {:.2}, {:.2}), {:.2} cm³, {} triangles",
            hi[0] - lo[0],
            hi[1] - lo[1],
            hi[2] - lo[2],
            lo[0],
            lo[1],
            lo[2],
            mesh.volume().abs() / 1000.0,
            mesh.tris.len()
        );
        let part = Part {
            aid: false,
            material: String::new(),
            name: String::new(),
            color: [150, 165, 190],
            mesh: mesh.clone(),
        };
        let png = raster::sheet(&[part], &mesh, 520).png();
        ("mesh", "png", about, Some(png))
    } else if !data.contains(&0) && std::str::from_utf8(data).is_ok() {
        let lines = data.iter().filter(|b| **b == b'\n').count() + 1;
        ("text", "txt", format!("{lines} lines"), None)
    } else {
        return Err(format!(
            "{name} is not something an agent can read here. Attach a picture, a PDF, an STL or a text file."
        ));
    };
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    let when = std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis());
    let id = format!("{when:x}-{}.{ext}", COUNT.fetch_add(1, Ordering::Relaxed));
    std::fs::write(dir.join(&id), body.as_deref().unwrap_or(data))
        .map_err(|e| format!("Could not keep {name}: {e}"))?;
    Ok(Attachment {
        id,
        name,
        kind: kind.into(),
        about,
    })
}

fn icon(data: &[u8]) -> Option<&[u8]> {
    let n = data.strip_prefix(&[0, 0, 1, 0])?.first_chunk::<2>()?;
    data.get(6..)?
        .chunks_exact(16)
        .take(u16::from_le_bytes(*n) as usize)
        .filter_map(|e| {
            let at = |i: usize| u32::from_le_bytes(e[i..i + 4].try_into().unwrap()) as usize;
            data.get(at(12)..at(12).checked_add(at(8))?)
        })
        .filter(|d| d.starts_with(b"\x89PNG"))
        .max_by_key(|d| d.len())
}

/// A binary or text STL.
fn stl(data: &[u8]) -> Option<Mesh> {
    let mut mesh = Mesh::default();
    let mut seen: HashMap<[u32; 3], u32> = HashMap::new();
    let mut corner = |v: V3, mesh: &mut Mesh| {
        *seen
            .entry(v.map(|x| (x + 0.0).to_bits()))
            .or_insert_with(|| {
                mesh.verts.push(v);
                mesh.verts.len() as u32 - 1
            })
    };
    let count = data
        .get(80..84)
        .map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap()) as usize);
    let mut spots: Vec<V3> = Vec::new();
    if count > 0 && data.len() == 84 + count * 50 {
        for t in data[84..].as_chunks::<50>().0 {
            let f = |i: usize| f32::from_le_bytes(t[i..i + 4].try_into().unwrap());
            spots.extend([12, 24, 36].map(|i| [f(i), f(i + 4), f(i + 8)]));
        }
    } else {
        for l in std::str::from_utf8(data).ok()?.lines() {
            if let Some(v) = l.trim().strip_prefix("vertex") {
                let n: Vec<f32> = v
                    .split_whitespace()
                    .filter_map(|x| x.parse().ok())
                    .collect();
                spots.push(n.try_into().ok()?);
            }
        }
    }
    if spots.is_empty() || spots.iter().flatten().any(|x| !x.is_finite()) {
        return None;
    }
    for t in spots.as_chunks::<3>().0 {
        let t = t.map(|v| corner(v, &mut mesh));
        if t[0] != t[1] && t[1] != t[2] && t[0] != t[2] {
            mesh.tris.push(t);
        }
    }
    (!mesh.tris.is_empty()).then_some(mesh)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_an_agent_can_read_and_refuses_the_rest() {
        let dir = std::env::temp_dir().join(format!("tessel-attach-{}", std::process::id()));
        let png = keep(&dir, "../../a <b>.png", b"\x89PNG....").unwrap();
        assert_eq!(
            (png.name.as_str(), png.kind.as_str()),
            ("a b.png", "picture")
        );
        assert!(png.path(&dir).unwrap().starts_with(&dir));
        let mut ico = vec![
            0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 1, 0, 32, 0, 6, 0, 0, 0, 22, 0, 0, 0,
        ];
        ico.extend(b"\x89PNG..");
        let ico = keep(&dir, "favicon.ico", &ico).unwrap();
        assert_eq!(
            std::fs::read(ico.path(&dir).unwrap()).unwrap(),
            b"\x89PNG.."
        );
        assert_eq!(keep(&dir, "n.csv", b"a,b\n1,2").unwrap().about, "2 lines");
        assert_eq!(keep(&dir, "n.pdf", b"%PDF-1.7").unwrap().kind, "pdf");
        assert!(
            keep(&dir, "a.zip", b"PK\x03\x04\0\0")
                .unwrap_err()
                .contains("a.zip")
        );
        assert!(keep(&dir, "a.txt", b"").is_err());
        assert!(keep(&dir, "a.stl", b"solid nothing").is_err());

        let m = crate::script::build_simple("box(10, 20, 30)").unwrap();
        let s = keep(&dir, "box.stl", &crate::export::stl(&m.mesh)).unwrap();
        assert!(
            s.about.starts_with("10.00 x 20.00 x 30.00 mm") && s.about.contains("6.00 cm³, 12 tri"),
            "{}",
            s.about
        );
        assert!(
            std::fs::read(s.path(&dir).unwrap())
                .unwrap()
                .starts_with(b"\x89PNG")
        );
        let text = b"solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid";
        assert_eq!(keep(&dir, "t.stl", text).unwrap().kind, "mesh");
        for bad in ["../secret", "a/../b", "..", ".hidden", "/etc/hosts", ""] {
            assert!(file(&dir, bad).is_none(), "{bad}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
