//! STL and 3MF files.
use crate::mesh::{Mesh, norm};
use crate::script::Part;
use std::fmt::Write;

pub fn stl(mesh: &Mesh) -> Vec<u8> {
    let mut out = vec![0u8; 80];
    out[..11].copy_from_slice(b"Tessel (mm)");
    out.extend((mesh.tris.len() as u32).to_le_bytes());
    for t in 0..mesh.tris.len() {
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

fn xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// 3MF keeps real units, part names and colours; Bambu Studio, OrcaSlicer,
/// PrusaSlicer and Cura all open it.
pub fn threemf(parts: &[Part]) -> Vec<u8> {
    let mut m = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\"><resources><basematerials id=\"1\">",
    );
    for p in parts {
        let [r, g, b] = p.color;
        let _ = write!(
            m,
            "<base name=\"{}\" displaycolor=\"#{r:02X}{g:02X}{b:02X}\"/>",
            xml(&p.name)
        );
    }
    m.push_str("</basematerials>");
    for (i, p) in parts.iter().enumerate() {
        let _ = write!(
            m,
            "<object id=\"{}\" name=\"{}\" type=\"model\" pid=\"1\" pindex=\"{i}\"><mesh><vertices>",
            i + 2,
            xml(&p.name)
        );
        for v in &p.mesh.verts {
            let _ = write!(m, "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", v[0], v[1], v[2]);
        }
        m.push_str("</vertices><triangles>");
        for t in &p.mesh.tris {
            let _ = write!(
                m,
                "<triangle v1=\"{}\" v2=\"{}\" v3=\"{}\"/>",
                t[0], t[1], t[2]
            );
        }
        m.push_str("</triangles></mesh></object>");
    }
    // One assembly, so slicers keep the parts lined up with each other.
    let _ = write!(
        m,
        "<object id=\"{}\" type=\"model\"><components>",
        parts.len() + 2
    );
    for i in 0..parts.len() {
        let _ = write!(m, "<component objectid=\"{}\"/>", i + 2);
    }
    let _ = write!(
        m,
        "</components></object></resources><build><item objectid=\"{}\"/></build></model>",
        parts.len() + 2
    );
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
fn zip(files: &[(&str, &[u8])]) -> Vec<u8> {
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
