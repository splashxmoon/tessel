//! 3MF files that keep what was chosen here: which filament each part is in,
//! painted supports, regions with settings of their own, walls and infill.
//!
//! What each program reads was tried on Bambu Studio 2.9.2, OrcaSlicer 2.5.4
//! and PrusaSlicer 2.9.8 themselves: the first two follow
//! `Metadata/model_settings.config` with one object per part; PrusaSlicer
//! follows `Metadata/Slic3r_PE_model.config`, supports and regions only when
//! all of a piece is one mesh. So there are two layouts of the same print.
use crate::export::{Item, xml, zip};
use crate::mesh::Mesh;
use crate::slicer::{Change, Settings};
use manifold_rust::linalg::Vec3;
use manifold_rust::manifold::Manifold;
use std::fmt::Write;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum For {
    /// Bambu Studio and OrcaSlicer; colours show in PrusaSlicer and Cura too.
    Bambu,
    Prusa,
}

pub struct Part {
    pub name: String,
    pub color: [u8; 3],
    pub mesh: Mesh,
    pub tool: usize,
}
/// One thing that is printed, in its own millimetres.
pub struct Thing {
    pub name: String,
    pub parts: Vec<Part>,
    /// Balls in the same millimetres, and what is different in them.
    pub balls: Vec<([f64; 3], f64, Change)>,
    pub flow: f64,
    pub xy: f64,
}

type Pairs = Vec<(&'static str, String)>;

fn flag(b: bool) -> String {
    u8::from(b).to_string()
}

/// The names Bambu Studio and OrcaSlicer give the settings.
pub fn bambu_words(s: &Settings, painted: bool) -> Pairs {
    let auto = if s.supports { "auto" } else { "manual" };
    let tree = s.support_style == "tree";
    let mut v = vec![
        ("layer_height", format!("{:.2}", s.layer)),
        ("wall_loops", s.walls.to_string()),
        ("sparse_infill_density", format!("{:.0}%", s.infill)),
        (
            "sparse_infill_pattern",
            match s.pattern.as_str() {
                p @ ("grid" | "triangles" | "cubic" | "gyroid" | "concentric") => p,
                _ => "line",
            }
            .into(),
        ),
        ("top_shell_layers", s.top.unwrap_or(s.shells).to_string()),
        (
            "bottom_shell_layers",
            s.bottom.unwrap_or(s.shells).to_string(),
        ),
        ("enable_support", flag(s.supports || painted)),
        (
            "support_type",
            format!("{}({auto})", if tree { "tree" } else { "normal" }),
        ),
        // They count the angle from the bed, not from upright.
        (
            "support_threshold_angle",
            format!("{:.0}", 90.0 - s.support_angle),
        ),
        ("support_on_build_plate_only", flag(s.support_bed_only)),
        (
            "seam_position",
            match s.seam.as_str() {
                p @ ("back" | "nearest" | "random") => p,
                _ => "aligned",
            }
            .into(),
        ),
        (
            "ironing_type",
            if s.ironing { "top" } else { "no ironing" }.into(),
        ),
        ("raft_layers", s.raft.to_string()),
        (
            "brim_type",
            if s.brim { "outer_only" } else { "auto_brim" }.into(),
        ),
        ("elefant_foot_compensation", format!("{}", s.foot)),
    ];
    if s.brim {
        v.push(("brim_width", format!("{}", s.brim_width)));
    }
    v
}

fn prusa_words(s: &Settings, painted: bool) -> Pairs {
    vec![
        ("layer_height", format!("{:.2}", s.layer)),
        ("perimeters", s.walls.to_string()),
        ("fill_density", format!("{:.0}%", s.infill)),
        ("fill_pattern", prusa_pattern(&s.pattern).into()),
        ("top_solid_layers", s.top.unwrap_or(s.shells).to_string()),
        (
            "bottom_solid_layers",
            s.bottom.unwrap_or(s.shells).to_string(),
        ),
        ("support_material", flag(s.supports || painted)),
        ("support_material_auto", flag(s.supports)),
        (
            "support_material_style",
            if s.support_style == "tree" {
                "organic"
            } else {
                "grid"
            }
            .into(),
        ),
        (
            "support_material_threshold",
            format!("{:.0}", 90.0 - s.support_angle),
        ),
        ("support_material_buildplate_only", flag(s.support_bed_only)),
        (
            "seam_position",
            match s.seam.as_str() {
                "back" => "rear",
                p @ ("nearest" | "random") => p,
                _ => "aligned",
            }
            .into(),
        ),
        ("ironing", flag(s.ironing)),
        ("raft_layers", s.raft.to_string()),
        (
            "brim_type",
            if s.brim { "outer_only" } else { "no_brim" }.into(),
        ),
        (
            "brim_width",
            format!("{}", if s.brim { s.brim_width } else { 0.0 }),
        ),
        ("elefant_foot_compensation", format!("{}", s.foot)),
    ]
}
fn prusa_pattern(p: &str) -> &str {
    match p {
        "grid" | "triangles" | "cubic" | "gyroid" | "concentric" => p,
        _ => "rectilinear",
    }
}

fn ball(c: &[f64; 3], r: f64) -> Mesh {
    Mesh::from_solid(&Manifold::sphere(r, 24).translate(Vec3::new(c[0], c[1], c[2])))
}
/// What kind of volume a ball is, in both languages, and its own settings.
fn region(c: &Change) -> Option<(&'static str, &'static str, Pairs, Pairs)> {
    Some(match c {
        Change::Prop => ("support_enforcer", "SupportEnforcer", vec![], vec![]),
        Change::NoProp => ("support_blocker", "SupportBlocker", vec![], vec![]),
        // Neither file has a word for a painted seam ball.
        Change::Seam => return None,
        Change::Inside {
            infill,
            walls,
            pattern,
        } => {
            let (mut a, mut b): (Pairs, Pairs) = (vec![], vec![]);
            if let Some(v) = infill {
                a.push(("sparse_infill_density", format!("{v:.0}%")));
                b.push(("fill_density", format!("{v:.0}%")));
            }
            if let Some(v) = walls {
                a.push(("wall_loops", v.to_string()));
                b.push(("perimeters", v.to_string()));
            }
            if let Some(v) = pattern {
                let line = if v == "lines" { "line" } else { v };
                a.push(("sparse_infill_pattern", line.into()));
                b.push(("fill_pattern", prusa_pattern(v).into()));
            }
            ("modifier_part", "ParameterModifier", a, b)
        }
    })
}

fn mesh_xml(m: &mut String, meshes: &[&Mesh]) {
    m.push_str("<mesh><vertices>");
    for v in meshes.iter().flat_map(|x| &x.verts) {
        let _ = write!(m, "<vertex x=\"{}\" y=\"{}\" z=\"{}\"/>", v[0], v[1], v[2]);
    }
    m.push_str("</vertices><triangles>");
    let mut at = 0;
    for x in meshes {
        for t in &x.tris {
            let [a, b, c] = t.map(|i| i + at);
            let _ = write!(m, "<triangle v1=\"{a}\" v2=\"{b}\" v3=\"{c}\"/>");
        }
        at += x.verts.len() as u32;
    }
    m.push_str("</triangles></mesh></object>");
}
fn bambu_pairs(p: &[(&'static str, String)]) -> String {
    p.iter()
        .map(|(k, v)| format!("<metadata key=\"{k}\" value=\"{}\"/>", xml(v)))
        .collect()
}
fn prusa_pairs(kind: &str, p: &[(&'static str, String)]) -> String {
    p.iter()
        .map(|(k, v)| {
            format!(
                "<metadata type=\"{kind}\" key=\"{k}\" value=\"{}\"/>",
                xml(v)
            )
        })
        .collect()
}

pub fn write(things: &[Thing], items: &[Item], s: &Settings, whom: For, pauses: &[f64]) -> Vec<u8> {
    let mut m = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<model unit=\"millimeter\" xml:lang=\"en-US\" xmlns=\"http://schemas.microsoft.com/3dmanufacturing/core/2015/02\" xmlns:slic3rpe=\"http://schemas.slic3r.org/3mf/2017/06\"><metadata name=\"Application\">Tessel</metadata><metadata name=\"slic3rpe:Version3mf\">1</metadata><resources><basematerials id=\"1\">",
    );
    for p in things.iter().flat_map(|t| &t.parts) {
        let [r, g, b] = p.color;
        let _ = write!(
            m,
            "<base name=\"{}\" displaycolor=\"#{r:02X}{g:02X}{b:02X}\"/>",
            xml(&p.name)
        );
    }
    m.push_str("</basematerials>");
    let head = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<config>";
    let (mut bambu, mut prusa) = (head.to_string(), head.to_string());
    // The object each thing ended up as.
    let mut ids = Vec::new();
    let (mut next, mut base) = (2usize, 0usize);
    for t in things {
        let balls: Vec<_> = (t.balls.iter())
            .filter_map(|(c, r, what)| region(what).map(|k| (ball(c, *r), k)))
            .collect();
        let painted = (t.balls.iter()).any(|b| b.2 == Change::Prop);
        let named = |name: &str, tool: usize| -> Pairs {
            vec![("name", name.into()), ("extruder", (tool + 1).to_string())]
        };
        let first = t.parts.first().map_or(0, |p| p.tool);
        match whom {
            For::Bambu => {
                let from = next;
                for (i, p) in t.parts.iter().enumerate() {
                    let _ = write!(
                        m,
                        "<object id=\"{next}\" name=\"{}\" type=\"model\" pid=\"1\" pindex=\"{}\">",
                        xml(&p.name),
                        base + i
                    );
                    mesh_xml(&mut m, &[&p.mesh]);
                    let _ = write!(
                        prusa,
                        "<object id=\"{next}\" instances_count=\"1\">{}<volume firstid=\"0\" lastid=\"{}\">{}</volume></object>",
                        prusa_pairs("object", &[("name", t.name.clone())]),
                        p.mesh.tris.len().saturating_sub(1),
                        prusa_pairs("volume", &named(&p.name, p.tool)),
                    );
                    next += 1;
                }
                for (mesh, _) in &balls {
                    let _ = write!(m, "<object id=\"{next}\" name=\"region\" type=\"model\">");
                    mesh_xml(&mut m, &[mesh]);
                    next += 1;
                }
                let _ = write!(
                    m,
                    "<object id=\"{next}\" name=\"{}\" type=\"model\"><components>",
                    xml(&t.name)
                );
                for id in from..next {
                    let _ = write!(m, "<component objectid=\"{id}\"/>");
                }
                m.push_str("</components></object>");
                let mut own = named(&t.name, first);
                own.extend(bambu_words(s, painted));
                own.push(("print_flow_ratio", format!("{}", s.flow * t.flow)));
                own.push(("xy_contour_compensation", format!("{}", s.xy + t.xy)));
                own.push(("xy_hole_compensation", format!("{}", -(s.xy + t.xy))));
                let _ = write!(bambu, "<object id=\"{next}\">{}", bambu_pairs(&own));
                for (id, p) in (from..).zip(&t.parts) {
                    let _ = write!(
                        bambu,
                        "<part id=\"{id}\" subtype=\"normal_part\">{}</part>",
                        bambu_pairs(&named(&p.name, p.tool))
                    );
                }
                for (id, (_, k)) in (from + t.parts.len()..).zip(&balls) {
                    let mut own: Pairs = vec![("name", "Region".into())];
                    own.extend(k.2.clone());
                    let _ = write!(
                        bambu,
                        "<part id=\"{id}\" subtype=\"{}\">{}</part>",
                        k.0,
                        bambu_pairs(&own)
                    );
                }
                bambu.push_str("</object>");
            }
            For::Prusa => {
                let _ = write!(
                    m,
                    "<object id=\"{next}\" name=\"{}\" type=\"model\" pid=\"1\" pindex=\"{base}\">",
                    xml(&t.name)
                );
                let all: Vec<&Mesh> = (t.parts.iter().map(|p| &p.mesh))
                    .chain(balls.iter().map(|b| &b.0))
                    .collect();
                mesh_xml(&mut m, &all);
                let mut own = named(&t.name, first);
                own.extend(prusa_words(s, painted));
                own.push(("xy_size_compensation", format!("{}", s.xy + t.xy)));
                own.push(("extrusion_multiplier", format!("{}", s.flow * t.flow)));
                let _ = write!(
                    prusa,
                    "<object id=\"{next}\" instances_count=\"{}\">{}",
                    items.iter().filter(|i| i.object == ids.len()).count(),
                    prusa_pairs("object", &own)
                );
                let mut at = 0;
                let mut volume = |n: usize, own: &Pairs| {
                    let _ = write!(
                        prusa,
                        "<volume firstid=\"{at}\" lastid=\"{}\">{}</volume>",
                        at + n.max(1) - 1,
                        prusa_pairs("volume", own)
                    );
                    at += n;
                };
                for p in &t.parts {
                    let mut own = named(&p.name, p.tool);
                    own.push(("volume_type", "ModelPart".into()));
                    volume(p.mesh.tris.len(), &own);
                }
                for (mesh, k) in &balls {
                    let mut own: Pairs =
                        vec![("name", "Region".into()), ("volume_type", k.1.into())];
                    own.extend(k.3.clone());
                    volume(mesh.tris.len(), &own);
                }
                prusa.push_str("</object>");
            }
        }
        ids.push(next);
        next += 1;
        base += t.parts.len();
    }
    bambu.push_str("</config>");
    prusa.push_str("</config>");
    m.push_str("</resources><build>");
    for Item { object, place } in items {
        let (t, d) = place;
        let _ = write!(m, "<item objectid=\"{}\" transform=\"", ids[*object]);
        // 3MF multiplies rows, so the matrix goes in column by column.
        for k in 0..3 {
            let _ = write!(m, "{:.9} {:.9} {:.9} ", t[0][k], t[1][k], t[2][k]);
        }
        let _ = write!(m, "{:.6} {:.6} {:.6}\"/>", d[0], d[1], d[2]);
    }
    m.push_str("</build></model>");
    let stops = |head: &str, tail: &str| -> String {
        let mut x = format!("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n{head}");
        for z in pauses {
            let (tag, at, code) = match whom {
                For::Bambu => ("layer", "top_z", "M400 U1"),
                For::Prusa => ("code", "print_z", "M601"),
            };
            let _ = write!(
                x,
                "<{tag} {at}=\"{z}\" type=\"1\" extruder=\"1\" color=\"\" extra=\"\" gcode=\"{code}\"/>"
            );
        }
        x + tail
    };
    let (b_stop, p_stop) = (
        stops(
            "<custom_gcodes_per_layer><plate><plate_info id=\"1\"/>",
            "<mode value=\"SingleExtruder\"/></plate></custom_gcodes_per_layer>",
        ),
        stops(
            "<custom_gcodes_per_print_z>",
            "<mode value=\"SingleExtruder\"/></custom_gcodes_per_print_z>",
        ),
    );
    let mut files: Vec<(&str, &[u8])> = vec![
        ("[Content_Types].xml", b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"model\" ContentType=\"application/vnd.ms-package.3dmanufacturing-3dmodel+xml\"/></Types>"),
        ("_rels/.rels", b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Target=\"/3D/3dmodel.model\" Id=\"rel0\" Type=\"http://schemas.microsoft.com/3dmanufacturing/2013/01/3dmodel\"/></Relationships>"),
        ("3D/3dmodel.model", m.as_bytes()),
        ("Metadata/Slic3r_PE_model.config", prusa.as_bytes()),
    ];
    if whom == For::Bambu {
        files.push(("Metadata/model_settings.config", bambu.as_bytes()));
    }
    if !pauses.is_empty() {
        files.push(match whom {
            For::Bambu => ("Metadata/custom_gcode_per_layer.xml", b_stop.as_bytes()),
            For::Prusa => (
                "Metadata/Prusa_Slicer_custom_gcode_per_print_z.xml",
                p_stop.as_bytes(),
            ),
        });
    }
    zip(&files)
}
