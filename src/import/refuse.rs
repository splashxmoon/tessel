//! Files Tessel has no sound way to open: what they are, and what to do.

/// What a file is by its first bytes, when it is one of those.
pub(super) fn by_content(d: &[u8]) -> Option<String> {
    let has = |s: &[u8]| d[..d.len().min(4096)].windows(s.len()).any(|w| w == s);
    let what = if d.starts_with(b"AC10") {
        "dwg"
    } else if d.starts_with(b"BLENDER") {
        "blend"
    } else if d.starts_with(b"3D Geometry File Format") {
        "3dm"
    } else if d.starts_with(b"**ABCDEFGHIJKLMNOPQRSTUVWXYZ") || d.starts_with(b"PS\0") {
        "x_t"
    } else if d.starts_with(b"V5_CFV2") {
        "catpart"
    } else if d.starts_with(b"\xd0\xcf\x11\xe0\xa1\xb1\x1a\xe1") {
        "sldprt"
    } else if d.starts_with(b"\xff\xfe\xff\x0eS\0k\0") {
        "skp"
    } else if d.starts_with(b"Kaydara FBX") {
        "fbx"
    } else if d.starts_with(b"%PDF") {
        "pdf"
    } else if d.starts_with(b"\x89PNG") || d.starts_with(b"\xff\xd8\xff") || d.starts_with(b"GIF8")
    {
        "png"
    } else if d.starts_with(b"Rar!") || d.starts_with(b"7z\xbc\xaf") || d.starts_with(b"\x1f\x8b") {
        "7z"
    } else if d.starts_with(b"ISO-10303-") || has(b"FILE_SCHEMA") {
        "step"
    } else if igs(d) {
        "igs"
    } else if has(b"SECTION") && has(b"HEADER") {
        "dxf"
    } else {
        return None;
    };
    by_ending(what)
}
/// An IGES file is made of lines of 80, with an S in place 73 of the first.
fn igs(d: &[u8]) -> bool {
    d.get(72) == Some(&b'S')
        && d[73..]
            .iter()
            .take(7)
            .all(|b| matches!(b, b' ' | b'0'..=b'9'))
        && d.len() > 80
}

/// The files of a zip archive tell what made it.
pub(super) fn by_names(names: &[String]) -> Option<String> {
    let has = |s: &str| names.iter().any(|n| n.to_lowercase().ends_with(s));
    if has("document.xml") && has("guidocument.xml") {
        by_ending("fcstd")
    } else if has("properties.dat") || has(".smt") || has(".smb") {
        by_ending("f3d")
    } else if has("tessel.json") || has("model.rhai") {
        Some("it is a Tessel project. Open it with Open in the File menu".into())
    } else if [".stl", ".step", ".stp", ".obj", ".3mf"]
        .iter()
        .any(|e| has(e))
    {
        Some("it is a zip archive with models in it. Unpack it, then open the models".into())
    } else {
        None
    }
}

/// What to say of a kind of file, by its ending without the dot.
pub fn by_ending(end: &str) -> Option<String> {
    let (what, then) = match end {
        "igs" | "iges" => (
            "an IGES file",
            "Save it as STEP, which holds the same and more",
        ),
        "sldprt" | "sldasm" | "ipt" | "iam" | "prt" | "asm" | "par" => (
            "a file only the program that made it can read, such as SolidWorks or Inventor",
            "Save it as STEP there",
        ),
        "catpart" | "catproduct" => ("a CATIA file", "Save it as STEP there"),
        "f3d" | "f3z" => ("a Fusion file", "Export it as STEP there"),
        "x_t" | "x_b" | "xmt_txt" => ("a Parasolid file", "Save it as STEP"),
        "sat" | "sab" => ("an ACIS file", "Save it as STEP"),
        "jt" => ("a JT file", "Save it as STEP"),
        "3dm" => ("a Rhino file", "Save it as STEP there"),
        "skp" => ("a SketchUp file", "Export it as STL there"),
        "fcstd" => ("a FreeCAD file", "Export it as STEP there"),
        "scad" => ("an OpenSCAD script", "Export it as STL or 3MF there"),
        "blend" => ("a Blender file", "Export it as STL or glTF there"),
        "fbx" | "dae" | "usdz" | "usd" | "max" | "ma" | "mb" | "3ds" | "wrl" => (
            "a scene for pictures and films",
            "Save it as OBJ, STL or glTF",
        ),
        "dwg" => (
            "a DWG drawing",
            "Save it as DXF, which AutoCAD and free converters do",
        ),
        "dxf" => (
            "a DXF drawing",
            "Open it with Open in the File menu, as a drawing",
        ),
        "step" | "stp" => (
            "a STEP file whose beginning is damaged",
            "Save it again in the program it came from",
        ),
        "pdf" => (
            "a PDF",
            "Give it to the chat, which can read it, or save the drawing as DXF or SVG",
        ),
        "png" | "jpg" | "jpeg" | "gif" | "webp" | "heic" => (
            "a picture",
            "Give it to the chat and say what to make of it",
        ),
        "gcode" | "bgcode" => (
            "a file for a printer, with paths instead of a shape",
            "Open the model it was made from",
        ),
        "zip" | "7z" | "rar" | "gz" => ("a packed archive", "Unpack it, then open what is in it"),
        _ => return None,
    };
    Some(match end {
        "dxf" | "step" | "stp" => format!("it is {what}. {then}"),
        _ => format!("it is {what}, which Tessel can't open. {then}"),
    })
}
