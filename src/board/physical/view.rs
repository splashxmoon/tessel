//! What the window draws: the board, each kind of part once with the places
//! it stands at, and what is on the two faces.
use super::shape::{self, Piece};
use crate::board::check;
use crate::board::{Design, P};
use crate::mesh::welded;
use manifold_rust::manifold::Manifold;
use serde_json::{Value, json};

/// The corners of every triangle, three numbers each, to a thousandth.
fn soup(m: &Manifold, out: &mut Vec<f64>) -> usize {
    let (verts, tris) = welded(m);
    for t in &tris {
        for i in t {
            let v = verts[*i];
            out.extend([v.x, v.y, v.z].map(|v| (v * 1e3).round() / 1e3));
        }
    }
    tris.len()
}

pub fn view(d: &Design) -> Result<Value, String> {
    let b = shape::built(d)?;
    let mut board = Vec::new();
    soup(&b.board(), &mut board);
    let mut shapes: Vec<(&[Piece], Value)> = Vec::new();
    let mut comps = Vec::new();
    for c in &b.comps {
        let known = shapes.iter().position(|s| s.0 == c.pieces);
        let i = known.unwrap_or_else(|| {
            let mut at = Vec::new();
            // Triangles of one colour in a row, as [colour, how many].
            let runs: Vec<Value> = (c.pieces.iter())
                .map(|p| json!([p.color, soup(&p.form.solid(), &mut at)]))
                .collect();
            shapes.push((&c.pieces, json!({"at": at, "runs": runs})));
            shapes.len() - 1
        });
        comps.push(json!({"part": c.part, "name": c.name, "shape": i, "place": c.place, "height": c.height, "half": c.half}));
    }
    let pads = check::pads_on_board(d);
    let all = check::copper(d, &pads);
    let feet = check::footprints(d);
    let fills = check::pour(d);
    let last = d.board.layers.max(1) - 1;
    let face = |layer: u8, back: bool| {
        let round = |l: Vec<P>| -> Vec<P> {
            let f = |v: f64| (v * 1e3).round() / 1e3;
            l.iter().map(|p| [f(p[0]), f(p[1])]).collect()
        };
        let (mut bare, mut under) = (Vec::new(), Vec::new());
        for c in all.iter().filter(|c| c.on(layer)) {
            let line = round(c.shape.outline(0.0));
            match c.owner {
                // Pads and holes shine; the coating covers the rest.
                check::Owner::Pad(_) => bare.push(line),
                _ => under.push(line),
            }
        }
        // Each piece as its outline and then its holes.
        let zones: Vec<Vec<Vec<P>>> = (fills.iter())
            .filter(|f| f.layer == layer)
            .flat_map(|f| &f.shapes)
            .map(|s| {
                let holes = s.holes.iter().cloned().map(round);
                std::iter::once(round(s.outline.clone()))
                    .chain(holes)
                    .collect()
            })
            .collect();
        let mut silk = Vec::new();
        for p in &d.parts {
            let Some(at) = p.place.as_ref().filter(|a| a.back == back) else {
                continue;
            };
            let Some(f) = feet.get(p.footprint.as_str()) else {
                continue;
            };
            for l in &f.silk {
                silk.push(round(l.iter().map(|q| check::on_board(at, *q)).collect()));
            }
        }
        let texts: Vec<_> = d.board.texts.iter().filter(|t| t.back == back).collect();
        json!({"bare": bare, "under": under, "zones": zones, "silk": silk, "texts": texts})
    };
    let mut faces = vec![face(0, false)];
    faces.push(if d.board.layers > 1 {
        face(last, true)
    } else {
        // One layer of copper is all on the front; the back has its holes only.
        let mut f = face(0, true);
        for k in ["bare", "under", "zones"] {
            f[k] = json!([]);
        }
        f
    });
    let (lo, hi) = b.bounds();
    Ok(json!({
        "board": board, "thickness": b.thickness, "lo": lo, "hi": hi,
        "shapes": shapes.into_iter().map(|s| s.1).collect::<Vec<_>>(),
        "comps": comps, "faces": faces, "notes": b.notes, "above": b.above, "below": b.below,
    }))
}
