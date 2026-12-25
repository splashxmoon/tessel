//! STL and 3MF files.
use crate::mesh::{Mesh, norm};
use crate::script::Part;
use std::fmt::Write;

pub fn stl(mesh: &Mesh) -> Vec<u8> {
    let mut out = vec![0u8; 80];
    out[..11].copy_from_slice(b"Tessel (mm)");
    // Needles without any area only upset other programs.
    let real = |t: &usize| {
        let [a, b, c] = mesh.corners(*t);
        a != b && b != c && c != a
    };
    let all: Vec<usize> = (0..mesh.tris.len()).filter(real).collect();
    out.extend((all.len() as u32).to_le_bytes());
    for t in all {
        let c = mesh.corners(t);
        for v in [norm(mesh.face_normal(t)), c[0], c[1], c[2]] {
            for x in v {
                out.extend(x.to_le_bytes());
            }
        }
        out.extend([0, 0]);
    }
    out
}

pub(crate) fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// A model part in a file: its name, colour and shape.
type Named = (String, [u8; 3], Mesh);

/// One thing to print: which object, and its turn (with scale) and move.
pub struct Item {
    pub object: usize,
    pub place: ([[f64; 3]; 3], [f64; 3]),
}

/// 3MF keeps real units, part names and colours; Bambu Studio, OrcaSlicer,
/// PrusaSlicer and Cura all open it.
pub fn threemf(parts: &[Part]) -> Vec<u8> {
    // One assembly, so slicers keep the parts lined up with each other.
    let all: Vec<Named> = parts
        .iter()
        .map(|p| (p.name.clone(), p.color, p.mesh.clone()))
        .collect();
    let as_is = Item {
        object: 0,
        place: (
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            [0.0; 3],
        ),
    };
    threemf_of(&[("model", &all)], &[as_is])
}

/// Several objects, each made of parts, and the copies of them on the bed.
pub fn threemf_of(objects: &[(&str, &[Named])], items: &[Item]) -> Vec<u8> {
    let mut m = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"><resources><basematerials id=\"1\">",
    );
    let parts: Vec<&Named> = objects.iter().flat_map(|o| o.1).collect();
    for (name, [r, g, b], _) in &parts {
        let _ = write!(
            m,
            "<base name=\"{}\" displaycolor=\"#{r:02X}{g:02X}{b:02X}\"/>",
            xml(name)
        );
    }
    m.push_str("</basematerials>");
    for (i, (name, _, mesh)) in parts.iter().enumerate() {
        let _ = write!(
            m,
            "<object id=\"{}\" name=\"{}\" type=\"model\" pid=\"1\" pindex=\"{i}\"><mesh><vertices>",
            i + 2,
            xml(name)
        );
        for v in &mesh.verts {
            let _ = write!(m, "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", v[0], v[1], v[2]);
        }
        m.push_str("</vertices><triangles>");
        for t in &mesh.tris {
            let _ = write!(
                m,
                "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
                t[0], t[1], t[2]
            );
        }
        m.push_str("</triangles></mesh></object>");
    }
    let mut part = 2;
    for (i, (name, own)) in objects.iter().enumerate() {
        let _ = write!(
            m,
            "<object id=\"{}\" name=\"{}\" type=\"model\"><components>",
            parts.len() + 2 + i,
            xml(name)
        );
        for _ in *own {
            let _ = write!(m, "<component objectid=\"{part}\"/>");
            part += 1;
        }
        m.push_str("</components></object>");
    }
    m.push_str("</resources><build>");
    for Item { object, place } in items {
        let (t, d) = place;
        let _ = write!(
            m,
            "<item objectid=\"{}\" transform=\"",
            parts.len() + 2 + object
        );
        // 3MF multiplies rows, so the matrix goes in column by column.
        for k in 0..3 {
            let _ = write!(m, "{:.9} {:.9} {:.9} ", t[0][k], t[1][k], t[2][k]);
        }
        let _ = write!(m, "{:.6} {:.6} {:.6}\"/>", d[0], d[1], d[2]);
    }
    m.push_str("</build></model>");
    zip(&[
        ("[Content_Types].xml", b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>"),
        ("_rels/.rels", b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>"),
        ("3D/3dmodel.model", m.as_bytes()),
    ])
}

fn crc32(data: &[u8]) -> u32 {
    let mut table = [0u32; 256];
    for (i, t) in table.iter_mut().enumerate() {
        *t = (0..8).fold(i as u32, |c, _| {
            if c & 1 == 1 {
                0xEDB8_8320 ^ (c >> 1)
            } else {
                c >> 1
            }
        });
    }
    !data.iter().fold(!0u32, |c, b| {
        table[((c ^ *b as u32) & 255) as usize] ^ (c >> 8)
    })
}

/// An uncompressed zip archive, which is all 3MF asks for.
pub(crate) fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut out, mut dir) = (Vec::new(), Vec::new());
    for (name, data) in files {
        let at = out.len() as u32;
        let mut h = Vec::new();
        h.extend([20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0x5A]); // version, flags, stored, 2025-01-01
        h.extend(crc32(data).to_le_bytes());
        h.extend((data.len() as u32).to_le_bytes());
        h.extend((data.len() as u32).to_le_bytes());
        h.extend((name.len() as u16).to_le_bytes());
        h.extend([0, 0]);
        out.extend(b"PK\x03\x04");
        out.extend(&h);
        out.extend(name.as_bytes());
        out.extend(*data);
        dir.extend(b"PK\x01\x02\x14\x00");
        dir.extend(&h);
        dir.extend([0; 10]);
        dir.extend(at.to_le_bytes());
        dir.extend(name.as_bytes());
    }
    let (start, n) = (out.len() as u32, files.len() as u16);
    out.extend(&dir);
    out.extend(b"PK\x05\x06\0\0\0\0");
    out.extend(n.to_le_bytes());
    out.extend(n.to_le_bytes());
    out.extend((dir.len() as u32).to_le_bytes());
    out.extend(start.to_le_bytes());
    out.extend([0, 0]);
    out
}
