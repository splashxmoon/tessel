//! glTF 2.0, in one file (.glb) or as text with its numbers inside. Metres
//! with y up, by its standard (Khronos glTF 2.0, 3.4): turned to mm with z up.
use super::meshes::Pile;
use super::*;
use serde_json::Value;

/// Khronos glTF 2.0, 4.4: the container of a .glb.
fn split(data: &[u8]) -> Result<(Value, Option<&[u8]>), String> {
    let cut = "the file is cut short";
    if long(data, 4) != Some(2) {
        return Err("it is not glTF version 2, the only one Tessel opens".into());
    }
    let (mut at, mut doc, mut bin) = (12, None, None);
    while at + 8 <= data.len() {
        let n = long(data, at).ok_or(cut)?;
        let body = data.get(at + 8..(at + 8).saturating_add(n)).ok_or(cut)?;
        match &data[at + 4..at + 8] {
            b"JSON" => doc = doc.or(Some(body)),
            b"BIN\0" => bin = bin.or(Some(body)),
            _ => {}
        }
        at += 8 + n;
    }
    let doc = serde_json::from_slice(doc.ok_or(cut)?);
    Ok((doc.map_err(|_| "its description is damaged")?, bin))
}

struct Doc<'a> {
    v: Value,
    buffers: Vec<std::borrow::Cow<'a, [u8]>>,
}
impl Doc<'_> {
    fn list(&self, what: &str, i: &Value) -> Result<&Value, String> {
        let i = i.as_u64().and_then(|i| usize::try_from(i).ok());
        let v = i.and_then(|i| self.v[what].as_array()?.get(i));
        v.ok_or_else(|| format!("something in its {what} is missing"))
    }
    /// The numbers behind an accessor, `width` at a time.
    fn numbers(&self, i: &Value, width: usize) -> Result<Vec<f64>, String> {
        let a = self.list("accessors", i)?;
        if !a["sparse"].is_null() {
            return Err("it stores its corners in a sparse way, which Tessel can't read".into());
        }
        let bad = || "its numbers are damaged or cut short".to_string();
        let view = self.list("bufferViews", &a["bufferView"])?;
        let num = |v: &Value| v.as_u64().unwrap_or(0) as usize;
        let buffer = self.buffers.get(num(&view["buffer"])).ok_or_else(bad)?;
        let from = num(&view["byteOffset"]);
        let to = from.checked_add(num(&view["byteLength"])).ok_or_else(bad)?;
        let d = buffer.get(from..to).ok_or_else(bad)?;
        let kind = num(&a["componentType"]);
        let size = match kind {
            5120 | 5121 => 1,
            5122 | 5123 => 2,
            5125 | 5126 => 4,
            _ => return Err(bad()),
        };
        let step = match num(&view["byteStride"]) {
            0 => size * width,
            s => s,
        };
        let (count, first) = (num(&a["count"]), num(&a["byteOffset"]));
        // More than there are bytes is a lie, and would fill the memory.
        if count > d.len() || count > 3 * MOST_TRIANGLES {
            return Err(bad());
        }
        let mut out = Vec::with_capacity(count * width);
        for n in 0..count {
            for k in 0..width {
                let at = n
                    .checked_mul(step)
                    .and_then(|x| x.checked_add(first + k * size));
                let at = at.ok_or_else(bad)?;
                let b = d.get(at..at.saturating_add(size)).ok_or_else(bad)?;
                let norm = a["normalized"] == true;
                out.push(match kind {
                    5120 if norm => (b[0] as i8 as f64 / 127.0).max(-1.0),
                    5120 => b[0] as i8 as f64,
                    5121 if norm => b[0] as f64 / 255.0,
                    5121 => b[0] as f64,
                    5122 if norm => (i16::from_le_bytes([b[0], b[1]]) as f64 / 32767.0).max(-1.0),
                    5122 => i16::from_le_bytes([b[0], b[1]]) as f64,
                    5123 if norm => u16::from_le_bytes([b[0], b[1]]) as f64 / 65535.0,
                    5123 => u16::from_le_bytes([b[0], b[1]]) as f64,
                    5125 => u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                    _ => f32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64,
                });
            }
        }
        Ok(out)
    }
}

/// Where a node puts what is in it, from its matrix or its parts.
fn place(n: &Value) -> Result<Place, String> {
    let nums = |v: &Value, d: &[f64]| -> Result<Vec<f64>, String> {
        let Some(l) = v.as_array() else {
            return Ok(d.to_vec());
        };
        let l: Vec<f64> = l.iter().filter_map(Value::as_f64).collect();
        (l.len() == d.len())
            .then_some(l)
            .ok_or("a place in it is damaged".into())
    };
    if n["matrix"].is_array() {
        let m = nums(&n["matrix"], &[0.0; 16])?;
        return Ok(Place {
            lin: [0, 1, 2].map(|r| [m[r], m[4 + r], m[8 + r]]),
            at: [m[12], m[13], m[14]],
        });
    }
    let t = nums(&n["translation"], &[0.0; 3])?;
    let q = nums(&n["rotation"], &[0.0, 0.0, 0.0, 1.0])?;
    let s = nums(&n["scale"], &[1.0; 3])?;
    let (x, y, z, w) = (q[0], q[1], q[2], q[3]);
    let r = [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y - z * w),
            2.0 * (x * z + y * w),
        ],
        [
            2.0 * (x * y + z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z - x * w),
        ],
        [
            2.0 * (x * z - y * w),
            2.0 * (y * z + x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ];
    Ok(Place {
        lin: r.map(|r| [r[0] * s[0], r[1] * s[1], r[2] * s[2]]),
        at: [t[0], t[1], t[2]],
    })
}

pub(super) fn read(
    name: &str,
    data: &[u8],
    options: &Options,
    cancel: &AtomicBool,
    progress: Progress,
) -> Result<Import, String> {
    let (v, bin) = if data.starts_with(b"glTF") {
        split(data)?
    } else {
        let v = serde_json::from_slice(data);
        (v.map_err(|_| "it is damaged or cut short")?, None)
    };
    if let Some(l) = v["extensionsRequired"].as_array() {
        let fine = |e: &&Value| {
            let e = e.as_str().unwrap_or("");
            // These only change how it looks.
            e.starts_with("KHR_materials")
                || e == "KHR_texture_transform"
                || e == "KHR_mesh_quantization"
        };
        if let Some(e) = l.iter().find(|e| !fine(e)) {
            return Err(format!(
                "it is packed with {}, which Tessel can't read. Save it without compression",
                e.as_str().unwrap_or("something")
            ));
        }
    }
    let mut buffers = Vec::new();
    for (i, b) in v["buffers"].as_array().into_iter().flatten().enumerate() {
        buffers.push(match b["uri"].as_str() {
            None if i == 0 => bin.unwrap_or_default().into(),
            None => Vec::new().into(),
            Some(u) => match u.split_once(";base64,") {
                Some((d, b)) if d.starts_with("data:") => crate::api::from_base64(b).into(),
                _ => {
                    return Err("its numbers are in another file beside it. Save it as .glb, which holds everything".into());
                }
            },
        });
    }
    let doc = Doc { v, buffers };
    progress(0.2);
    let scene = doc
        .list("scenes", &doc.v["scene"])
        .or(doc.list("scenes", &0.into()));
    let mut roots: Vec<Value> = match scene {
        Ok(s) => s["nodes"].as_array().cloned().unwrap_or_default(),
        // Without a scene everything in it is shown.
        Err(_) => {
            let n = doc.v["nodes"].as_array().map_or(0, Vec::len);
            let nodes = doc.v["nodes"].as_array().into_iter().flatten();
            let below: HashSet<u64> = nodes
                .flat_map(|n| n["children"].as_array().cloned().unwrap_or_default())
                .filter_map(|c| c.as_u64())
                .collect();
            (0..n as u64)
                .filter(|i| !below.contains(i))
                .map(Value::from)
                .collect()
        }
    };
    roots.reverse();
    // y up to z up, and metres to mm.
    let up = Place {
        lin: [[1000.0, 0.0, 0.0], [0.0, 0.0, -1000.0], [0.0, 1000.0, 0.0]],
        at: [0.0; 3],
    };
    let mut todo: Vec<(Value, Place, Vec<String>)> =
        roots.into_iter().map(|r| (r, up, Vec::new())).collect();
    let (mut parts, mut made, mut visits, mut thin) = (Vec::new(), 0usize, 0usize, 0usize);
    while let Some((i, outer, above)) = todo.pop() {
        go_on(cancel)?;
        visits += 1;
        if above.len() > DEEPEST || visits > 50 * MOST_PARTS {
            return Err("its parts are inside each other without end".into());
        }
        let n = doc.list("nodes", &i)?;
        let at = place(n)?.within(&outer);
        let own = n["name"].as_str().unwrap_or("").to_string();
        if !n["mesh"].is_null() {
            let mesh = doc.list("meshes", &n["mesh"])?;
            let mut pile = Pile::default();
            for p in mesh["primitives"].as_array().into_iter().flatten() {
                let xyz = doc.numbers(&p["attributes"]["POSITION"], 3)?;
                let verts: Vec<[f64; 3]> = xyz
                    .chunks_exact(3)
                    .map(|v| at.of([v[0], v[1], v[2]]))
                    .collect();
                let order: Vec<usize> = if p["indices"].is_null() {
                    (0..verts.len()).collect()
                } else {
                    let l = doc.numbers(&p["indices"], 1)?;
                    l.into_iter().map(|x| x as usize).collect()
                };
                let l = order.len();
                let tris: Vec<[usize; 3]> = match p["mode"].as_u64().unwrap_or(4) {
                    4 => order.chunks_exact(3).map(|t| [t[0], t[1], t[2]]).collect(),
                    5 => (2..l)
                        .map(|k| [order[k - 2 + k % 2], order[k - 1 - k % 2], order[k]])
                        .collect(),
                    6 => (2..l).map(|k| [order[0], order[k - 1], order[k]]).collect(),
                    _ => {
                        thin += 1;
                        continue;
                    }
                };
                let color = doc.list("materials", &p["material"]).ok().and_then(|m| {
                    let c = m["pbrMetallicRoughness"]["baseColorFactor"].as_array()?;
                    // Stored as light; the screen wants it bent (sRGB, IEC 61966-2-1).
                    let bent = |x: f64| {
                        let y = if x <= 0.0031308 {
                            12.92 * x
                        } else {
                            1.055 * x.powf(1.0 / 2.4) - 0.055
                        };
                        (y.clamp(0.0, 1.0) * 255.0).round() as u8
                    };
                    Some([0, 1, 2].map(|k| bent(c.get(k).and_then(Value::as_f64).unwrap_or(1.0))))
                });
                made += tris.len();
                if made > MOST_TRIANGLES {
                    return Err(too_many());
                }
                let g = pile.group(Vec::new(), color);
                let turn = at.mirrors();
                for [a, b, c] in tris {
                    let v = |i: usize| verts.get(i).copied();
                    let (Some(a), Some(b), Some(c)) = (v(a), v(b), v(c)) else {
                        return Err("a triangle has a corner that doesn't exist".into());
                    };
                    pile.face(g, &if turn { [a, c, b] } else { [a, b, c] }, 1.0)?;
                }
            }
            let called = [Some(own.as_str()), mesh["name"].as_str()];
            let called = called.into_iter().flatten().find(|n| !n.is_empty());
            let mut l = pile.parts(called.unwrap_or(name))?;
            l.iter_mut().for_each(|p| p.within = above.clone());
            parts.extend(l);
            if parts.len() > MOST_PARTS {
                return Err(format!("it has more than {MOST_PARTS} parts"));
            }
        }
        let mut names = above;
        if !own.is_empty() {
            names.push(own);
        }
        // Deeper without a name still counts as deeper.
        let kids = n["children"].as_array().into_iter().flatten().rev();
        for c in kids {
            if todo.len() > 50 * MOST_PARTS {
                return Err("its parts are inside each other without end".into());
            }
            todo.push((c.clone(), at, names.clone()));
        }
    }
    let mut notes = Vec::new();
    if thin > 0 {
        notes.push("Lines and points in the file were left out.".into());
    }
    let mut out = meshes::unstated("glTF", options, parts, Vec::new())?;
    (out.unit, out.unit_from) = (Unit::Meter, UnitFrom::File);
    out.notes = notes;
    Ok(out)
}
