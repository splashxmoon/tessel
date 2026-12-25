//! What a STEP file says about its solids: which product each belongs to,
//! what that is called, where assemblies put it, and its unit and colour.
use super::part21::{File, Value};
use crate::import::{Place, Unit, go_on};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::AtomicBool;

const MOST: usize = 20_000;
const DEEPEST: usize = 64;

/// A solid in one of the places it is used.
pub struct Found {
    pub solid: u64,
    /// The representation it is in, which knows its unit.
    pub rep: u64,
    pub place: Place,
    pub name: String,
    pub within: Vec<String>,
    pub color: Option<[u8; 3]>,
}

pub struct Tree<'a> {
    f: &'a File<'a>,
    /// Each product's representations.
    shapes: HashMap<u64, Vec<u64>>,
    /// Representations said to be the same thing.
    beside: HashMap<u64, Vec<u64>>,
    /// The uses of other products in each product: the use, and what is used.
    uses: HashMap<u64, Vec<(u64, u64)>>,
    /// The relation that places each use.
    placed: HashMap<u64, u64>,
    colors: HashMap<u64, [u8; 3]>,
    /// Written by Tessel, which names its solids and not its one product.
    own: bool,
    seen: HashSet<u64>,
    mixed: HashSet<u64>,
    visits: usize,
    pub notes: Vec<String>,
}

const SOLIDS: [&str; 4] = [
    "MANIFOLD_SOLID_BREP",
    "BREP_WITH_VOIDS",
    "FACETED_BREP",
    "SHELL_BASED_SURFACE_MODEL",
];

fn id(l: &[Value], i: usize) -> Option<u64> {
    l.get(i)?.id()
}

impl<'a> Tree<'a> {
    pub fn new(f: &'a File<'a>) -> Tree<'a> {
        let mut t = Tree {
            f,
            shapes: HashMap::new(),
            beside: HashMap::new(),
            uses: HashMap::new(),
            placed: HashMap::new(),
            colors: HashMap::new(),
            own: f.by_tessel(),
            seen: HashSet::new(),
            mixed: HashSet::new(),
            visits: 0,
            notes: Vec::new(),
        };
        // What each shape definition is the shape of.
        let mut of: HashMap<u64, u64> = HashMap::new();
        for &d in f.all("PRODUCT_DEFINITION_SHAPE") {
            if let Some(l) = f.get(d, "PRODUCT_DEFINITION_SHAPE")
                && let Some(x) = id(&l, 2)
            {
                of.insert(d, x);
            }
        }
        for &s in f.all("SHAPE_DEFINITION_REPRESENTATION") {
            if let Some(l) = f.get(s, "SHAPE_DEFINITION_REPRESENTATION")
                && let (Some(d), Some(rep)) = (id(&l, 0), id(&l, 1))
                && let Some(product) = of.get(&d)
            {
                t.shapes.entry(*product).or_default().push(rep);
            }
        }
        for kind in [
            "SHAPE_REPRESENTATION_RELATIONSHIP",
            "REPRESENTATION_RELATIONSHIP",
        ] {
            for &r in f.all(kind) {
                if let Some((a, b, None)) = t.relation(r) {
                    t.beside.entry(a).or_default().push(b);
                    t.beside.entry(b).or_default().push(a);
                }
            }
        }
        for &u in f.all("NEXT_ASSEMBLY_USAGE_OCCURRENCE") {
            if let Some(l) = f.get(u, "NEXT_ASSEMBLY_USAGE_OCCURRENCE")
                && let (Some(whole), Some(part)) = (id(&l, 3), id(&l, 4))
            {
                t.uses.entry(whole).or_default().push((u, part));
            }
        }
        for &c in f.all("CONTEXT_DEPENDENT_SHAPE_REPRESENTATION") {
            if let Some(l) = f.get(c, "CONTEXT_DEPENDENT_SHAPE_REPRESENTATION")
                && let (Some(r), Some(d)) = (id(&l, 0), id(&l, 1))
                && let Some(u) = of.get(&d)
            {
                t.placed.insert(*u, r);
            }
        }
        for kind in ["STYLED_ITEM", "OVER_RIDING_STYLED_ITEM"] {
            for &s in f.all(kind) {
                let records = f.records(s);
                let l = records.iter().find(|r| r.0 == "STYLED_ITEM");
                if let Some((_, l)) = l.or(records.first())
                    && let (Some(styles), Some(item)) = (l.get(1), id(l, 2))
                    && let Some(c) = t.shade(&styles.ids())
                {
                    t.colors.insert(item, c);
                }
            }
        }
        t
    }

    /// The length of the file.
    pub fn size(&self) -> usize {
        self.f.size()
    }

    /// The two representations of a relation, and the transform between them.
    fn relation(&self, r: u64) -> Option<(u64, u64, Option<u64>)> {
        let records = self.f.records(r);
        let ends = records
            .iter()
            .find(|r| r.0.ends_with("REPRESENTATION_RELATIONSHIP") && r.1.len() >= 4)?;
        let turn = records
            .iter()
            .find(|r| r.0 == "REPRESENTATION_RELATIONSHIP_WITH_TRANSFORMATION")
            .map(|r| r.1.last().and_then(Value::id).unwrap_or(0));
        Some((id(&ends.1, 2)?, id(&ends.1, 3)?, turn))
    }

    /// The surface colour a list of styles leads to.
    fn shade(&self, styles: &[u64]) -> Option<[u8; 3]> {
        let mut todo = styles.to_vec();
        let mut seen = HashSet::new();
        while let Some(i) = todo.pop() {
            if !seen.insert(i) || seen.len() > 200 {
                continue;
            }
            let kind = self.f.kind(i);
            // Colours of lines and points say nothing about the part.
            if kind.starts_with("CURVE_STYLE") || kind.starts_with("POINT_STYLE") {
                continue;
            }
            if let Some(l) = self.f.get(i, "COLOUR_RGB") {
                let part = |k: usize| {
                    let x = l.get(k).and_then(Value::number)?;
                    Some((x.clamp(0.0, 1.0) * 255.0).round() as u8)
                };
                return Some([part(1)?, part(2)?, part(3)?]);
            }
            if let Some(l) = self.f.get(i, "DRAUGHTING_PRE_DEFINED_COLOUR") {
                return Some(match l.first()?.text().to_ascii_lowercase().as_str() {
                    "red" => [255, 0, 0],
                    "green" => [0, 255, 0],
                    "blue" => [0, 0, 255],
                    "yellow" => [255, 255, 0],
                    "magenta" => [255, 0, 255],
                    "cyan" => [0, 255, 255],
                    "black" => [0, 0, 0],
                    "white" => [255, 255, 255],
                    _ => return None,
                });
            }
            todo.extend(self.f.refs(i));
        }
        None
    }

    /// A representation's items and its context.
    fn rep(&self, r: u64) -> (Vec<u64>, Option<u64>) {
        for (_, l) in self.f.records(r) {
            if let (Some(items), Some(ctx)) = (l.get(1), id(&l, 2))
                && matches!(items, Value::List(_))
            {
                return (items.ids(), Some(ctx));
            }
        }
        (Vec::new(), None)
    }

    /// The length of a representation's unit in mm, when it says.
    fn mm(&self, rep: u64) -> Option<f64> {
        let ctx = self.rep(rep).1?;
        let l = self.f.get(ctx, "GLOBAL_UNIT_ASSIGNED_CONTEXT")?;
        l.first()?.ids().into_iter().find_map(|u| self.length(u, 0))
    }

    fn length(&self, unit: u64, deep: usize) -> Option<f64> {
        let r = self.f.records(unit);
        let get = |k: &str| r.iter().find(|x| x.0 == k).map(|x| &x.1);
        if let Some(l) = get("SI_UNIT") {
            if l.get(1)?.text() != "METRE" {
                return None;
            }
            let power = match l[0].text() {
                "" => 0,
                "KILO" => 3,
                "HECTO" => 2,
                "DECA" => 1,
                "DECI" => -1,
                "CENTI" => -2,
                "MILLI" => -3,
                "MICRO" => -6,
                "NANO" => -9,
                _ => return None,
            };
            return Some(10f64.powi(power + 3));
        }
        get("LENGTH_UNIT")?;
        // So many of another unit, as inches are.
        let l = get("CONVERSION_BASED_UNIT")?;
        let m = self.f.records(id(l, 1)?);
        let l = &m.iter().find(|r| r.1.len() >= 2)?.1;
        let x = l[0].number().filter(|x| x.is_finite() && *x > 0.0)?;
        (deep < 5).then(|| self.length(id(l, 1)?, deep + 1).map(|u| u * x))?
    }

    /// The unit of the file's solids, and whether the file says it.
    pub fn unit(&self) -> (Unit, bool) {
        let mut reps: Vec<u64> = self.shapes.values().flatten().copied().collect();
        reps.sort_unstable();
        let Some(mm) = reps.iter().find_map(|r| self.mm(*r)) else {
            return (Unit::Millimeter, false);
        };
        let all = [
            Unit::Micron,
            Unit::Millimeter,
            Unit::Centimeter,
            Unit::Meter,
            Unit::Inch,
            Unit::Foot,
        ];
        let same = all.into_iter().find(|u| (u.mm() / mm - 1.0).abs() < 1e-3);
        (same.unwrap_or(Unit::Millimeter), true)
    }

    fn vector(&self, i: Option<u64>, kind: &str) -> Option<[f64; 3]> {
        let l = self.f.get(i?, kind)?;
        let n: Vec<f64> = l.get(1)?.list().iter().filter_map(Value::number).collect();
        let at = |k: usize| n.get(k).copied().unwrap_or(0.0);
        (!n.is_empty()).then(|| [at(0), at(1), at(2)])
    }

    /// An axis placement or a transformation operator as a place, in mm.
    fn axes(&self, i: u64, mm: f64) -> Option<Place> {
        let (at, z, x, k, y) = if let Some(l) = self.f.get(i, "AXIS2_PLACEMENT_3D") {
            (id(&l, 1), id(&l, 2), id(&l, 3), 1.0, None)
        } else {
            let r = self.f.records(i);
            let l = &r
                .iter()
                .find(|r| r.0.starts_with("CARTESIAN_TRANSFORMATION_OPERATOR") && r.1.len() >= 4)?
                .1;
            // Its own values come last: x, y, origin, scale and z.
            let own = if l.len() >= 5 { l.len() - 5 } else { 0 };
            let k = l.get(own + 3).and_then(Value::number).unwrap_or(1.0);
            (
                id(l, own + 2),
                id(l, own + 4),
                id(l, own),
                k,
                id(l, own + 1),
            )
        };
        let at = self.vector(at, "CARTESIAN_POINT")?.map(|v| v * mm);
        let z = unit(self.vector(z, "DIRECTION").unwrap_or([0.0, 0.0, 1.0]))?;
        let near = self.vector(x, "DIRECTION").unwrap_or([1.0, 0.0, 0.0]);
        let square = |v: [f64; 3]| {
            let d = dot(v, z);
            unit([0, 1, 2].map(|k| v[k] - z[k] * d))
        };
        let x = square(near).or_else(|| square([0.0, 1.0, 0.0]))?;
        let mut third = [
            z[1] * x[2] - z[2] * x[1],
            z[2] * x[0] - z[0] * x[2],
            z[0] * x[1] - z[1] * x[0],
        ];
        // An operator may say its y goes the other way: a mirror.
        if let Some(y) = self.vector(y, "DIRECTION")
            && dot(y, third) < 0.0
        {
            third = third.map(|v| -v);
        }
        Some(Place {
            lin: [0, 1, 2].map(|r| [x[r] * k, third[r] * k, z[r] * k]),
            at,
        })
    }

    /// What takes `from` onto `to`.
    fn onto(&self, from: (u64, f64), to: (u64, f64)) -> Option<Place> {
        let (a, b) = (self.axes(from.0, from.1)?, self.axes(to.0, to.1)?);
        Some(back(&a)?.within(&b))
    }

    /// All representations of a product, with those said to be the same.
    fn reps(&self, product: u64) -> Vec<u64> {
        let mut out = self.shapes.get(&product).cloned().unwrap_or_default();
        let others: HashSet<u64> = self
            .shapes
            .iter()
            .filter(|(p, _)| **p != product)
            .flat_map(|(_, l)| l)
            .copied()
            .collect();
        let mut i = 0;
        while i < out.len() {
            for r in self.beside.get(&out[i]).into_iter().flatten() {
                if !out.contains(r) && !others.contains(r) {
                    out.push(*r);
                }
            }
            i += 1;
        }
        out
    }

    /// Where a use puts its product. None when the file doesn't say.
    fn spot(&self, usage: u64, product: u64) -> Option<Place> {
        let (a, b, turn) = self.relation(*self.placed.get(&usage)?)?;
        let turn = turn?;
        let (ma, mb) = (self.mm(a).unwrap_or(1.0), self.mm(b).unwrap_or(1.0));
        let Some(l) = self.f.get(turn, "ITEM_DEFINED_TRANSFORMATION") else {
            return self.axes(turn, mb);
        };
        let (one, two) = ((id(&l, 2)?, ma), (id(&l, 3)?, mb));
        // Mostly the part comes first and the assembly second. Not always.
        if self.reps(product).contains(&b) && !self.reps(product).contains(&a) {
            self.onto(two, one)
        } else {
            self.onto(one, two)
        }
    }

    fn name(&self, product: u64) -> String {
        let up = |i: u64| {
            let r = self.f.records(i);
            r.first().and_then(|r| id(&r.1, 2))
        };
        let l = up(product)
            .and_then(up)
            .and_then(|p| self.f.get(p, "PRODUCT"))
            .unwrap_or_default();
        let text = |i: usize| l.get(i).map_or("", Value::text).trim();
        if text(1).is_empty() { text(0) } else { text(1) }.to_string()
    }

    /// Every solid in every place it is used.
    pub fn walk(&mut self, cancel: &AtomicBool) -> Result<Vec<Found>, String> {
        let used: HashSet<u64> = self.uses.values().flatten().map(|u| u.1).collect();
        let mut tops: Vec<u64> = self
            .shapes
            .keys()
            .chain(self.uses.keys())
            .filter(|p| !used.contains(p) && self.f.kind(**p).starts_with("PRODUCT_DEFINITION"))
            .copied()
            .collect();
        tops.sort_unstable();
        tops.dedup();
        let mut out = Vec::new();
        for p in tops {
            self.product(p, Place::HERE, &[], None, &mut out, cancel)?;
        }
        // Solids no product leads to are still worth showing.
        let mut loose = Vec::new();
        for kind in SOLIDS {
            loose.extend(self.f.all(kind).iter().filter(|s| !self.seen.contains(s)));
        }
        if !loose.is_empty() {
            let home = self.homes(&loose);
            let before = out.len();
            for s in loose {
                if let Some(&rep) = home.get(&s) {
                    self.solid(s, rep, Place::HERE, "", &[], None, &mut out);
                }
            }
            if out.len() > before && before > 0 {
                self.notes.push(format!(
                    "{} solids belong to no product in the file. They are shown where they were drawn.",
                    out.len() - before
                ));
            }
        }
        if !self.mixed.is_empty() {
            self.notes.push(format!(
                "{} solids have faces in several colours. Each took the one most of its faces have.",
                self.mixed.len()
            ));
        }
        let shells = self.f.all("SHELL_BASED_SURFACE_MODEL");
        let n = shells.iter().filter(|s| self.seen.contains(s)).count();
        if n > 0 {
            self.notes.push(format!(
                "{n} parts are surfaces in the file and not solids. Their faces were joined where they meet."
            ));
        }
        let flat = self.f.all("TESSELLATED_SOLID").len() + self.f.all("TESSELLATED_SHELL").len();
        if flat > 0 {
            self.notes.push(format!(
                "{flat} shapes are stored as triangles, which Tessel can't read from STEP; they are missing."
            ));
        }
        Ok(out)
    }

    /// The representation each of these solids is listed in.
    fn homes(&self, solids: &[u64]) -> HashMap<u64, u64> {
        let want: HashSet<u64> = solids.iter().copied().collect();
        let mut out = HashMap::new();
        for kind in [
            "ADVANCED_BREP_SHAPE_REPRESENTATION",
            "FACETED_BREP_SHAPE_REPRESENTATION",
            "MANIFOLD_SURFACE_SHAPE_REPRESENTATION",
            "SHAPE_REPRESENTATION",
        ] {
            for &r in self.f.all(kind) {
                for i in self.rep(r).0 {
                    if want.contains(&i) {
                        out.entry(i).or_insert(r);
                    }
                }
            }
        }
        out
    }

    fn step_in(&mut self, deep: usize, cancel: &AtomicBool) -> Result<(), String> {
        go_on(cancel)?;
        self.visits += 1;
        if deep > DEEPEST || self.visits > 20 * MOST {
            return Err("its assemblies are inside each other without end".into());
        }
        Ok(())
    }

    fn product(
        &mut self,
        p: u64,
        place: Place,
        above: &[String],
        color: Option<[u8; 3]>,
        out: &mut Vec<Found>,
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        self.step_in(above.len(), cancel)?;
        let name = self.name(p);
        for r in self.reps(p) {
            let shade = self.colors.get(&r).copied().or(color);
            self.items(r, place, &name, above, shade, 0, out, cancel)?;
        }
        let mut names = above.to_vec();
        names.push(name);
        for (usage, part) in self.uses.get(&p).cloned().unwrap_or_default() {
            let at = match self.spot(usage, part) {
                Some(at) => at,
                None => {
                    let n = self.name(part);
                    self.notes.push(format!(
                        "The file doesn't say where \"{n}\" goes, so it is shown where it was drawn."
                    ));
                    Place::HERE
                }
            };
            self.product(part, at.within(&place), &names, color, out, cancel)?;
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn items(
        &mut self,
        rep: u64,
        place: Place,
        name: &str,
        above: &[String],
        color: Option<[u8; 3]>,
        deep: usize,
        out: &mut Vec<Found>,
        cancel: &AtomicBool,
    ) -> Result<(), String> {
        self.step_in(deep, cancel)?;
        let items = self.rep(rep).0;
        let kinds: Vec<(u64, String)> = items.into_iter().map(|i| (i, self.f.kind(i))).collect();
        let solids = kinds.iter().filter(|k| SOLIDS.contains(&k.1.as_str()));
        let many = solids.count() > 1;
        for (i, kind) in kinds {
            if SOLIDS.contains(&kind.as_str()) {
                if out.len() >= MOST {
                    return Err(format!("it has more than {MOST} parts"));
                }
                // One product with several solids: their own names tell more.
                let own = self.f.get(i, &kind).unwrap_or_default();
                let own = own.first().map_or("", Value::text).trim().to_string();
                let alone = !many && !self.own;
                let n = if alone || own.is_empty() { name } else { &own };
                self.solid(i, rep, place, n, above, color, out);
            } else if kind == "MAPPED_ITEM" {
                let Some(l) = self.f.get(i, "MAPPED_ITEM") else {
                    continue;
                };
                let map = id(&l, 1).and_then(|m| self.f.get(m, "REPRESENTATION_MAP"));
                let (Some(map), Some(target)) = (map, id(&l, 2)) else {
                    continue;
                };
                let (Some(origin), Some(inner)) = (id(&map, 0), id(&map, 1)) else {
                    continue;
                };
                let mm = |r| self.mm(r).unwrap_or(1.0);
                let Some(at) = self.onto((origin, mm(inner)), (target, mm(rep))) else {
                    self.notes
                        .push(format!("A copy in \"{name}\" has no place and is missing."));
                    continue;
                };
                let shade = self.colors.get(&i).copied().or(color);
                let at = at.within(&place);
                self.items(inner, at, name, above, shade, deep + 1, out, cancel)?;
            }
        }
        Ok(())
    }

    #[allow(clippy::too_many_arguments)]
    fn solid(
        &mut self,
        s: u64,
        rep: u64,
        place: Place,
        name: &str,
        above: &[String],
        color: Option<[u8; 3]>,
        out: &mut Vec<Found>,
    ) {
        self.seen.insert(s);
        let own = self.colors.get(&s).copied().or_else(|| self.painted(s));
        out.push(Found {
            solid: s,
            rep,
            place,
            name: name.into(),
            within: above.iter().filter(|n| !n.is_empty()).cloned().collect(),
            color: own.or(color),
        });
    }

    /// The colour of a solid's shell, or the one most of its faces have.
    fn painted(&mut self, s: u64) -> Option<[u8; 3]> {
        if self.colors.is_empty() {
            return None;
        }
        let mut count: HashMap<[u8; 3], usize> = HashMap::new();
        for shell in self.f.refs(s) {
            if let Some(c) = self.colors.get(&shell) {
                return Some(*c);
            }
            for face in self.f.refs(shell) {
                if let Some(c) = self.colors.get(&face) {
                    *count.entry(*c).or_default() += 1;
                }
            }
        }
        if count.len() > 1 {
            self.mixed.insert(s);
        }
        let most = count.into_iter().max_by_key(|(c, n)| (*n, *c));
        most.map(|m| m.0)
    }

    /// One solid as a whole STEP file, in the unit it was drawn in.
    pub fn alone(&self, solid: u64, rep: u64) -> Result<Vec<u8>, String> {
        let ctx = self.rep(rep).1;
        let from: Vec<u64> = [Some(solid), ctx].into_iter().flatten().collect();
        let all = self.f.closure(&from)?;
        let mut o = Vec::from(HEAD);
        for i in &all {
            o.extend(format!("#{i}=").as_bytes());
            self.f.copy(*i, &HashMap::new(), &mut o);
            o.extend(b";\n");
        }
        let n = all.last().copied().unwrap_or(0) + 1;
        let kind = match self.f.kind(solid).as_str() {
            "FACETED_BREP" => "FACETED_BREP_SHAPE_REPRESENTATION",
            "SHELL_BASED_SURFACE_MODEL" => "MANIFOLD_SURFACE_SHAPE_REPRESENTATION",
            _ => "ADVANCED_BREP_SHAPE_REPRESENTATION",
        };
        let i = |k: u64| n + k;
        let ctx = match ctx.filter(|_| self.mm(rep).is_some()) {
            Some(c) => c,
            None => {
                o.extend(
                    format!(
                        "#{}=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n\
                         #{}=(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.));\n\
                         #{}=(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNIT_ASSIGNED_CONTEXT((#{},#{}))REPRESENTATION_CONTEXT('',''));\n",
                        i(20), i(21), i(22), i(20), i(21)
                    )
                    .as_bytes(),
                );
                i(22)
            }
        };
        o.extend(
            format!(
                "#{}=APPLICATION_CONTEXT('');\n#{}=PRODUCT_CONTEXT('',#{},'mechanical');\n\
                 #{}=PRODUCT('part','part','',(#{}));\n#{}=PRODUCT_DEFINITION_FORMATION('','',#{});\n\
                 #{}=PRODUCT_DEFINITION_CONTEXT('part definition',#{},'design');\n\
                 #{}=PRODUCT_DEFINITION('design','',#{},#{});\n#{}=PRODUCT_DEFINITION_SHAPE('','',#{});\n\
                 #{}={kind}('',(#{solid}),#{ctx});\n#{}=SHAPE_DEFINITION_REPRESENTATION(#{},#{});\n\
                 ENDSEC;\nEND-ISO-10303-21;\n",
                i(0), i(1), i(0), i(2), i(1), i(3), i(2), i(4), i(0), i(5), i(3), i(4), i(6), i(5),
                i(7), i(8), i(6), i(7)
            )
            .as_bytes(),
        );
        Ok(o)
    }
}

const HEAD: &[u8] = b"ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION((''),'2;1');\n\
    FILE_NAME('','',(''),(''),'','','');\n\
    FILE_SCHEMA(('AUTOMOTIVE_DESIGN { 1 0 10303 214 1 1 1 1 }'));\nENDSEC;\nDATA;\n";

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn unit(a: [f64; 3]) -> Option<[f64; 3]> {
    let l = dot(a, a).sqrt();
    (l > 1e-9 && l.is_finite()).then(|| a.map(|x| x / l))
}

/// The way back from a place that turns and sizes evenly.
fn back(p: &Place) -> Option<Place> {
    let k2 = p.lin.iter().map(|r| r[0] * r[0]).sum::<f64>();
    if !(k2 > 1e-18 && k2.is_finite()) {
        return None;
    }
    let lin = [0, 1, 2].map(|r| [0, 1, 2].map(|c| p.lin[c][r] / k2));
    let turn = Place { lin, at: [0.0; 3] };
    Some(Place {
        lin,
        at: turn.of(p.at).map(|x| -x),
    })
}
