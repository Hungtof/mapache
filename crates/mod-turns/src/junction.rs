use mapache_core::{highway, DataSet, NodeIdx, Prim, RelIdx, WayIdx};
use mapache_editor::module::TurnState;
use mapache_tools::topology::split::is_restriction;

pub fn is_road(ds: &DataSet, w: WayIdx) -> bool {
    highway::is_car_road(ds, w) || highway::is_road_of(ds, w, &["track"])
}

pub use mapache_core::highway::oneway;

#[derive(Clone, Debug)]
pub struct Arm {
    pub way: WayIdx,
    pub next: NodeIdx,
    pub bearing: f64,
    pub enter: bool,
    pub exit: bool,
}

impl Arm {
    pub fn id(&self, ds: &DataSet) -> String {
        format!("{}/{}", ds.osm_id(Prim::Way(self.way)), ds.osm_id(Prim::Node(self.next)))
    }
}

pub use mapache_core::highway::road_label as label;

fn bearing_along(ds: &DataSet, n: NodeIdx, path: &[NodeIdx]) -> f64 {
    let o = ds.coord(n);
    let mut target = ds.coord(path[0]);
    for &m in path {
        target = ds.coord(m);
        if mapache_core::geodesy::distance(o, target) >= 15.0 {
            break;
        }
    }
    mapache_core::geodesy::bearing(o, target)
}

pub fn onward(ds: &DataSet, w: WayIdx, i: usize) -> (Vec<NodeIdx>, Vec<NodeIdx>) {
    let ns = &ds.way(w).nodes;
    if ds.way(w).is_closed() {
        let len = ns.len() - 1;
        ((1..len).map(|k| ns[(i + k) % len]).collect(), (1..len).map(|k| ns[(i + len - k) % len]).collect())
    } else {
        (ns[i + 1..].to_vec(), ns[..i].iter().rev().copied().collect())
    }
}

pub fn arm_path(ds: &DataSet, n: NodeIdx, a: &Arm) -> Vec<NodeIdx> {
    let ns = &ds.way(a.way).nodes;
    let len = if ds.way(a.way).is_closed() { ns.len() - 1 } else { ns.len() };
    for i in (0..len).filter(|&i| ns[i] == n) {
        let (fwd, back) = onward(ds, a.way, i);
        for side in [fwd, back] {
            if side.first() == Some(&a.next) {
                return std::iter::once(n).chain(side).collect();
            }
        }
    }
    vec![n, a.next]
}

pub fn arms(ds: &DataSet, n: NodeIdx) -> Vec<Arm> {
    let mut ways = ds.parent_ways(n);
    ways.sort_unstable();
    ways.dedup();
    let mut out = Vec::new();
    for w in ways.into_iter().filter(|&w| is_road(ds, w)) {
        let ns = &ds.way(w).nodes;
        let len = if ds.way(w).is_closed() { ns.len() - 1 } else { ns.len() };
        let ow = oneway(ds, w);
        for i in (0..len).filter(|&i| ns[i] == n) {
            let (fwd, back) = onward(ds, w, i);
            if !fwd.is_empty() {
                out.push(Arm { way: w, next: fwd[0], bearing: bearing_along(ds, n, &fwd), enter: ow != 1, exit: ow != -1 });
            }
            if !back.is_empty() {
                out.push(Arm { way: w, next: back[0], bearing: bearing_along(ds, n, &back), enter: ow != -1, exit: ow != 1 });
            }
        }
    }
    out.sort_by(|a, b| a.bearing.total_cmp(&b.bearing));
    out
}

pub fn kind(arms: &[Arm], from: usize, to: usize) -> &'static str {
    if from == to {
        return "u";
    }
    let heading_in = (arms[from].bearing + 180.0) % 360.0;
    let mut d = arms[to].bearing - heading_in;
    while d > 180.0 {
        d -= 360.0;
    }
    while d <= -180.0 {
        d += 360.0;
    }
    match d {
        d if d.abs() <= 35.0 => "straight",
        d if d.abs() >= 155.0 => "u",
        d if d > 0.0 => "right",
        _ => "left",
    }
}

pub fn value(no: bool, kind: &str) -> String {
    let what = match kind {
        "left" => "left_turn",
        "right" => "right_turn",
        "straight" => "straight_on",
        _ => "u_turn",
    };
    format!("{}_{what}", if no { "no" } else { "only" })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    No,
    Only,
    Other,
}

#[derive(Clone, Debug)]
pub struct Restriction {
    pub rel: RelIdx,
    pub from: Vec<WayIdx>,
    pub to: Vec<WayIdx>,
    pub value: Option<String>,
    pub rule: Rule,
    pub detail: Option<String>,
    pub partial_rule: Rule,
}

fn rule_of(v: &str) -> Rule {
    if v.starts_with("no_") && v != "no_entry" && v != "no_exit" {
        Rule::No
    } else if v.starts_with("only_") {
        Rule::Only
    } else {
        Rule::Other
    }
}

pub fn restrictions(ds: &DataSet, n: NodeIdx) -> Vec<Restriction> {
    let mut out = Vec::new();
    for &r in ds.relations_of(Prim::Node(n)) {
        let rp = Prim::Relation(r);
        if !ds.is_live(rp) || !is_restriction(ds, r) {
            continue;
        }
        let rel = ds.relation(r);
        if !rel.members.iter().any(|m| m.prim == Prim::Node(n) && ds.str(m.role) == "via") {
            continue;
        }
        let ways = |role: &str| ds.way_members(r, role);
        let main = ds.tag(rp, "restriction").map(str::to_string);
        let partial: Vec<String> = ds
            .tag_pairs(rp)
            .filter(|(k, _)| k.starts_with("restriction:"))
            .map(|(k, v)| match k.strip_prefix("restriction:") {
                Some("conditional") => v.to_string(),
                Some(who) => format!("{v} ({who})"),
                None => v.to_string(),
            })
            .collect();
        let mut detail: Vec<String> = Vec::new();
        if main.is_none() {
            detail.extend(partial.iter().cloned());
        }
        if let Some(e) = ds.tag(rp, "except") {
            detail.push(format!("except {e}"));
        }
        let rule = match &main {
            Some(v) => rule_of(v),
            None => Rule::Other,
        };
        let partial_rule = match &main {
            Some(_) => rule,
            None => partial.first().and_then(|v| v.split_whitespace().next()).map_or(Rule::Other, rule_of),
        };
        out.push(Restriction { rel: r, from: ways("from"), to: ways("to"), value: main, rule, detail: (!detail.is_empty()).then(|| detail.join("; ")), partial_rule });
    }
    out
}

#[derive(Clone, Debug)]
pub struct TurnInfo {
    pub from: usize,
    pub to: usize,
    pub kind: &'static str,
    pub state: TurnState,
    pub by: Vec<RelIdx>,
    pub partial: Vec<String>,
}

pub struct Analysis {
    pub node: NodeIdx,
    pub arms: Vec<Arm>,
    pub restrictions: Vec<Restriction>,
    pub turns: Vec<TurnInfo>,
}

fn from_arm(x: &Restriction, a: &Arm) -> bool {
    x.from.contains(&a.way)
}

fn to_arm(x: &Restriction, a: &Arm) -> bool {
    x.to.contains(&a.way)
}

fn plain(x: &Restriction) -> bool {
    x.value.is_some() && x.detail.is_none()
}

pub fn analyze(ds: &DataSet, n: NodeIdx) -> Analysis {
    let arms = arms(ds, n);
    let restrictions = restrictions(ds, n);
    let mut turns = Vec::new();
    for (fi, fa) in arms.iter().enumerate().filter(|(_, a)| a.enter) {
        let here: Vec<&Restriction> = restrictions.iter().filter(|x| from_arm(x, fa)).collect();
        for (ti, ta) in arms.iter().enumerate() {
            let k = kind(&arms, fi, ti);
            let mut by = Vec::new();
            let only_here: Vec<&&Restriction> = here.iter().filter(|x| x.rule == Rule::Only && plain(x)).collect();
            let state = if let Some(x) = only_here.iter().find(|x| to_arm(x, ta)) {
                by.push(x.rel);
                TurnState::Only
            } else if !only_here.is_empty() {
                by.extend(only_here.iter().map(|x| x.rel));
                TurnState::NotOnly
            } else if let Some(x) = here.iter().find(|x| x.rule == Rule::No && plain(x) && to_arm(x, ta)) {
                by.push(x.rel);
                TurnState::No
            } else if !ta.exit {
                TurnState::Impossible
            } else {
                TurnState::Allowed
            };
            let partial = here
                .iter()
                .filter(|x| !plain(x) && if x.partial_rule == Rule::Only { !to_arm(x, ta) && ta.exit } else { to_arm(x, ta) })
                .map(|x| match (&x.value, &x.detail) {
                    (Some(v), Some(d)) => format!("{v}, {d}"),
                    (None, Some(d)) => d.clone(),
                    (Some(v), None) => v.clone(),
                    (None, None) => String::new(),
                })
                .collect();
            turns.push(TurnInfo { from: fi, to: ti, kind: k, state, by, partial });
        }
    }
    Analysis { node: n, arms, restrictions, turns }
}

pub fn is_junction(ds: &DataSet, n: NodeIdx) -> bool {
    ds.relations_of(Prim::Node(n)).iter().any(|&r| is_restriction(ds, r)) || arms(ds, n).len() >= 3
}
