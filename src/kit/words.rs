//! What a script says about its parts as things to get and put together:
//! which come from the catalogue, which are bought elsewhere, notes on them,
//! which belong together, and the order they are built in.
use super::*;
use crate::catalogue;
use serde::Serialize;

/// The catalogue item a solid is, and where it went from its own place.
#[derive(Clone, Debug, Serialize)]
pub struct Stock {
    pub family: &'static str,
    pub size: String,
    /// What to order.
    pub code: String,
    pub lin: Turn,
    pub at: [f64; 3],
}
impl Stock {
    /// The same after a turn and a move; None once it has another size.
    pub(super) fn placed(&self, lin: Turn, d: Vec3) -> Option<Arc<Stock>> {
        let rigid = (0..3).all(|i| {
            (0..3).all(|j| {
                let k: f64 = (0..3).map(|k| lin[k][i] * lin[k][j]).sum();
                (k - f64::from(u8::from(i == j))).abs() < 1e-6
            })
        });
        rigid.then(|| {
            let p = [0, 1, 2]
                .map(|r| (0..3).map(|k| lin[r][k] * self.at[k]).sum::<f64>() + [d.x, d.y, d.z][r]);
            Arc::new(Stock {
                lin: turn(lin, self.lin),
                at: p,
                ..self.clone()
            })
        })
    }
    pub fn item(&self) -> Option<catalogue::Item> {
        catalogue::find(self.family, &self.size).ok()
    }
    /// The way its own z axis looks now: out of the hole it sits in.
    pub fn axis(&self) -> [f64; 3] {
        [0, 1, 2].map(|r| self.lin[r][2])
    }
}
/// Parts that go together as one: a subassembly.
#[derive(Clone, Debug, Serialize)]
pub struct Group {
    pub name: String,
    /// Names of parts, or of other groups.
    pub parts: Vec<String>,
}
#[derive(Clone, Debug, Serialize)]
pub struct Step {
    pub parts: Vec<String>,
    pub say: String,
}
#[derive(Clone, Debug, Default, Serialize)]
pub struct Kept {
    /// By the part's number.
    pub stock: Vec<(usize, Stock)>,
    /// Part, and what to order.
    pub bought: Vec<(String, String)>,
    pub remarks: Vec<(String, String)>,
    pub groups: Vec<Group>,
    pub order: Vec<Step>,
}
impl Kept {
    pub fn of(&self, part: usize) -> Option<&Stock> {
        let i = self.stock.binary_search_by_key(&part, |s| s.0).ok()?;
        Some(&self.stock[i].1)
    }
}

/// Made shapes by what to order: a machine has the same screw many times.
static MADE: Mutex<Vec<(String, Arc<Manifold>)>> = Mutex::new(Vec::new());

pub(super) fn stock(family: &str, size: &str) -> Res<Solid> {
    let it = told(catalogue::find(family, size))?;
    if !it.stocked() {
        note(format!(
            "{} is not a usual length of {}; it may have to be cut or ordered specially",
            it.size(),
            it.family.name.to_lowercase()
        ));
    }
    let code = it.code();
    let known = {
        let l = MADE.lock().unwrap_or_else(|e| e.into_inner());
        l.iter().find(|m| m.0 == code).map(|m| m.1.clone())
    };
    let shape = match known {
        Some(m) => m,
        None => {
            let m = solid(told(it.build())?)?.0;
            let mut l = MADE.lock().unwrap_or_else(|e| e.into_inner());
            l.insert(0, (code.clone(), m.clone()));
            l.truncate(200);
            m
        }
    };
    let own = Stock {
        family: it.family.id,
        size: it.size(),
        code,
        lin: STILL,
        at: [0.0; 3],
    };
    let body = Body::lost("a bought part, which is kept as a mesh");
    Ok(Solid(
        shape,
        Arc::default(),
        None,
        body,
        Some(Arc::new(own)),
    ))
}

fn named(l: Array, what: &str) -> Res<Vec<String>> {
    l.into_iter()
        .map(|d| {
            d.into_string()
                .or_else(|_| err(format!("{what} takes a list of part names in quotes")))
        })
        .collect()
}

pub(super) fn add(e: &mut Engine, state: &Arc<Mutex<State>>) {
    e.register_fn("stock", |family: &str, size: &str| stock(family, size));
    // Cut to length: stock("T-slot", "2020", length).
    e.register_fn(
        "stock",
        |family: &str, size: &str, length: Dynamic| -> Res<Solid> {
            stock(
                family,
                &format!("{size}x{}", short(pos(&length, "the length")?)),
            )
        },
    );
    let st = state.clone();
    e.register_fn("bought", move |part: &str, what: &str| {
        let l = &mut st.lock().unwrap().extra.kept.bought;
        l.retain(|b| b.0 != part);
        l.push((part.into(), what.into()));
    });
    let st = state.clone();
    e.register_fn("remark", move |part: &str, text: &str| {
        let l = &mut st.lock().unwrap().extra.kept.remarks;
        l.retain(|b| b.0 != part);
        l.push((part.into(), text.into()));
    });
    let st = state.clone();
    e.register_fn("assembly", move |name: &str, parts: Array| -> Res<()> {
        let parts = named(parts, "assembly()")?;
        let l = &mut st.lock().unwrap().extra.kept.groups;
        if l.iter().any(|g| g.name == name) {
            return err(format!("two assemblies are called \"{name}\""));
        }
        // Each part belongs to one group, so that no part is counted twice.
        if let Some((p, g)) = parts
            .iter()
            .find_map(|p| Some((p, l.iter().find(|g| g.parts.contains(p))?)))
        {
            return err(format!(
                "\"{p}\" is in the assembly \"{}\" already; a part belongs to one",
                g.name
            ));
        }
        if parts.iter().any(|p| p == name) {
            return err(format!("the assembly \"{name}\" cannot hold itself"));
        }
        l.push(Group {
            name: name.into(),
            parts,
        });
        Ok(())
    });
    let st = state.clone();
    let step = move |parts: Array, say: &str| -> Res<()> {
        let parts = named(parts, "build_step()")?;
        st.lock().unwrap().extra.kept.order.push(Step {
            parts,
            say: say.into(),
        });
        Ok(())
    };
    let one = step.clone();
    e.register_fn("build_step", move |parts: Array| one(parts, ""));
    e.register_fn("build_step", step);
}

/// Once all parts are made: which of them are catalogue items, and names that
/// lead nowhere.
pub(super) fn finish(st: &mut State) {
    let mut kept = std::mem::take(&mut st.extra.kept);
    for (i, p) in st.parts.iter().enumerate() {
        if let Some(s) = &p.2.4 {
            kept.stock.push((i, (**s).clone()));
            if !st.aids.contains(&p.0) {
                st.aids.push(p.0.clone());
            }
            let stuff = catalogue::family(s.family).map_or("", |f| f.stuff);
            if !stuff.is_empty() && !st.made.iter().any(|m| m.0 == p.0) {
                st.made.push((p.0.clone(), stuff.into()));
            }
        }
    }
    for (part, _) in &kept.bought {
        if !st.aids.contains(part) {
            st.aids.push(part.clone());
        }
    }
    if st.extra.rolled.is_none() {
        let groups: Vec<&String> = kept.groups.iter().map(|g| &g.name).collect();
        let known = |n: &String| st.parts.iter().any(|p| p.0 == *n);
        let mut lost: Vec<(&str, &String)> = Vec::new();
        lost.extend(kept.bought.iter().map(|b| ("bought", &b.0)));
        lost.extend(kept.remarks.iter().map(|b| ("remark", &b.0)));
        for g in &kept.groups {
            let l = g.parts.iter().filter(|p| !groups.contains(p));
            lost.extend(l.map(|p| ("assembly", p)));
        }
        for s in &kept.order {
            let l = s.parts.iter().filter(|p| !groups.contains(p));
            lost.extend(l.map(|p| ("build_step", p)));
        }
        for (what, name) in lost.into_iter().filter(|l| !known(l.1)).take(4) {
            note(format!(
                "{what}() speaks of \"{name}\", and no part is called that"
            ));
        }
    }
    st.extra.kept = kept;
}
