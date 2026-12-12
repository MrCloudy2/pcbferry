//! Compare two KiCad boards object by object: the original and the one KiCad's Altium importer
//! makes of our PcbDoc. The importer centres the board on its page, so the boards are first
//! aligned on their outlines.

use crate::kicad::{Board, Nm, PadKind, PadShape, Pt, Shape};
use std::collections::HashMap;

/// Layers that have no Altium layer kind, so they come back on whichever user layer is free
const UNKINDED: &[&str] = &["Eco1.User", "Eco2.User", "Margin"];

/// Altium stores 2.54 nm steps and KiCad's importer rounds to 10 nm
pub const TOL: Nm = 100;

/// KiCad's importer joins track ends that Altium left this close apart
pub const SNAP: Nm = 10_100;

/// The smallest pad that comes back: Altium holds 2.54 nm steps, so a pad of 1 nm is none there,
/// and KiCad pins a pad of no size to 1 µm. Any size up to this one comes back as it
pub const MIN_PAD: Nm = 1_000;

#[derive(Debug, Default)]
pub struct Category {
    pub name: &'static str,
    pub total: usize,
    pub missing: usize,
    pub extra: usize,
    pub examples: Vec<String>,
}

impl Category {
    fn new(name: &'static str) -> Self {
        Category {
            name,
            ..Default::default()
        }
    }
    fn miss(&mut self, what: String) {
        self.missing += 1;
        if self.examples.len() < 5 {
            self.examples.push(what);
        }
    }
    pub fn ok(&self) -> bool {
        self.missing == 0 && self.extra == 0
    }
}

#[derive(Debug, Default)]
pub struct Comparison {
    pub categories: Vec<Category>,
}

impl Comparison {
    pub fn get(&self, name: &str) -> &Category {
        self.categories
            .iter()
            .find(|c| c.name == name)
            .expect("category")
    }
    pub fn summary(&self) -> String {
        self.categories
            .iter()
            .map(|c| {
                if c.ok() {
                    format!("{} {}/{}", c.name, c.total, c.total)
                } else {
                    format!(
                        "{} {}/{} (-{} +{})",
                        c.name,
                        c.total - c.missing,
                        c.total,
                        c.missing,
                        c.extra
                    )
                }
            })
            .collect::<Vec<_>>()
            .join(", ")
    }
}

fn close(a: Pt, b: Pt) -> bool {
    (a.x - b.x).abs() <= TOL && (a.y - b.y).abs() <= TOL
}

fn near(a: Pt, b: Pt, tol: Nm) -> bool {
    (a.x - b.x).abs() <= tol && (a.y - b.y).abs() <= tol
}

fn closen(a: Nm, b: Nm) -> bool {
    (a - b).abs() <= TOL
}

fn angle_eq(a: f64, b: f64) -> bool {
    let d = (a - b).rem_euclid(360.0);
    d < 0.01 || d > 359.99
}

/// Bounding box of everything on Edge.Cuts
fn edge_box(b: &Board) -> Option<(Pt, Pt)> {
    let mut min = Pt::new(Nm::MAX, Nm::MAX);
    let mut max = Pt::new(Nm::MIN, Nm::MIN);
    let mut any = false;
    for lp in crate::outline::loops(b) {
        for v in lp {
            for p in v.points() {
                min = Pt::new(min.x.min(p.x), min.y.min(p.y));
                max = Pt::new(max.x.max(p.x), max.y.max(p.y));
                any = true;
            }
        }
    }
    any.then_some((min, max))
}

/// A simple grid index over points for tolerant lookups
type Cells<T> = HashMap<(Nm, Nm), Vec<(Pt, T, bool)>>;

struct Grid<T> {
    cells: Cells<T>,
}

const CELL: Nm = 10_000;

impl<T: Clone> Grid<T> {
    fn new() -> Self {
        Grid {
            cells: HashMap::new(),
        }
    }
    fn insert(&mut self, p: Pt, v: T) {
        self.cells
            .entry((p.x.div_euclid(CELL), p.y.div_euclid(CELL)))
            .or_default()
            .push((p, v, false));
    }
    /// Take the first unused entry near p that satisfies f
    fn take(&mut self, p: Pt, f: impl FnMut(&T) -> bool) -> Option<T> {
        self.take_within(p, TOL, f)
    }

    fn take_within(&mut self, p: Pt, tol: Nm, mut f: impl FnMut(&T) -> bool) -> Option<T> {
        let (cx, cy) = (p.x.div_euclid(CELL), p.y.div_euclid(CELL));
        for dx in -1..=1 {
            for dy in -1..=1 {
                if let Some(v) = self.cells.get_mut(&(cx + dx, cy + dy)) {
                    for e in v.iter_mut() {
                        if !e.2 && near(e.0, p, tol) && f(&e.1) {
                            e.2 = true;
                            return Some(e.1.clone());
                        }
                    }
                }
            }
        }
        None
    }
    fn unused(&self) -> usize {
        self.cells.values().flatten().filter(|e| !e.2).count()
    }
}

pub fn compare(orig: &Board, back: &Board) -> Comparison {
    let shift = match (edge_box(orig), edge_box(back)) {
        (Some((a, _)), Some((b, _))) => Pt::new(b.x - a.x, b.y - a.y),
        _ => Pt::default(),
    };
    let mv = |p: Pt| Pt::new(p.x + shift.x, p.y + shift.y);
    if std::env::var_os("K2A_DEBUG").is_some() {
        eprintln!("shift {shift:?}");
    }
    let net = |b: &Board, i: usize| b.nets.get(i).cloned().unwrap_or_default();
    let mut out = Comparison::default();

    // Nets: every named net of the original, by name (unconnected single-pad nets aside)
    let mut c = Category::new("nets");
    let back_nets: std::collections::HashSet<&String> = back.nets.iter().collect();
    for n in orig.nets.iter().skip(1) {
        if n.starts_with("unconnected-")
            || n.starts_with("Net-(")
                && !back_nets.contains(n)
                && back.nets.len() >= orig.nets.len()
        {
            // KiCad's generated names may be re-generated differently
            c.total += 1;
            continue;
        }
        c.total += 1;
        if !back_nets.contains(n) {
            c.miss(n.clone());
        }
    }
    out.categories.push(c);

    // Footprints by reference; then their pads
    let mut cf = Category::new("footprints");
    let mut cp = Category::new("pads");
    // By reference; several with one reference (or none) by the nearest still unmatched
    let mut by_ref: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, f) in back.footprints.iter().enumerate() {
        by_ref.entry(f.reference.as_str()).or_default().push(i);
    }
    let dist = |a: Pt, b: Pt| ((a.x - b.x) as f64).hypot((a.y - b.y) as f64);
    for f in &orig.footprints {
        cf.total += 1;
        let copper = |p: &&crate::kicad::Pad| !is_aperture(p);
        cp.total += f.pads.iter().filter(copper).count();
        let pick = by_ref.get_mut(f.reference.as_str()).and_then(|v| {
            let at = mv(f.place.at);
            let k = (0..v.len()).min_by(|&a, &b| {
                dist(back.footprints[v[a]].place.at, at)
                    .total_cmp(&dist(back.footprints[v[b]].place.at, at))
            })?;
            Some(v.swap_remove(k))
        });
        let Some(g) = pick.map(|i| &back.footprints[i]) else {
            cf.miss(format!("{} not found", f.reference));
            cp.missing += f.pads.iter().filter(copper).count();
            continue;
        };
        if !close(mv(f.place.at), g.place.at)
            || !angle_eq(f.place.rot, g.place.rot)
            || f.back != g.back
        {
            cf.miss(format!(
                "{}: at {:?} rot {} back {} -> {:?} rot {} back {}",
                f.reference,
                mv(f.place.at),
                f.place.rot,
                f.back,
                g.place.at,
                g.place.rot,
                g.back
            ));
        }
        let mut grid = Grid::new();
        for (i, p) in g.pads.iter().enumerate() {
            grid.insert(p.at, i);
        }
        for p in f.pads.iter().filter(copper) {
            let found = grid.take(mv(p.at), |&i| g.pads[i].number == p.number);
            let Some(i) = found else {
                cp.miss(format!(
                    "{} pad {} at {:?} not found",
                    f.reference,
                    p.number,
                    mv(p.at)
                ));
                continue;
            };
            let q = &g.pads[i];
            let mut why = Vec::new();
            let (ps, qs) = (shape_class(p), shape_class(q));
            // A circle has no orientation
            let rot_ok = angle_eq(p.rot, q.rot)
                || (ps == "circle" && qs == "circle")
                || (p.size.x == p.size.y && angle_eq(p.rot, q.rot + 90.0))
                || angle_eq(p.rot, q.rot + 180.0) && ps != "custom";
            if !rot_ok {
                why.push(format!("rot {} -> {}", p.rot, q.rot));
            }
            // Below the smallest pad Altium and KiCad hold, sizes compare as that one; a custom
            // pad's anchor hidden inside its shape adds no copper, whatever its size
            let floor = |n: Nm| n.max(MIN_PAD);
            let size_ok = (closen(floor(p.size.x), floor(q.size.x))
                && closen(floor(p.size.y), floor(q.size.y)))
                || (p.kind == PadKind::Npth && closen(q.size.x, p.drill.x))
                || (ps == "custom"
                    && angle_eq(p.rot, q.rot)
                    && (qs != "custom" || p.anchor_circle == q.anchor_circle)
                    && anchor_hidden(p, p.size)
                    && anchor_hidden(p, q.size));
            if !size_ok {
                why.push(format!("size {:?} -> {:?}", p.size, q.size));
            }
            if !(closen(p.drill.x, q.drill.x) && closen(p.drill.y, q.drill.y)) {
                why.push(format!("drill {:?} -> {:?}", p.drill, q.drill));
            }
            // A custom pad comes back as its anchor plus copper shapes
            let anchor = if p.anchor_circle { "circle" } else { "rect" };
            if ps == "custom" && qs == anchor {
            } else if ps != qs && !(ps == "roundrect" && qs == "roundrect") {
                why.push(format!("shape {ps} -> {qs}"));
            } else if ps == "roundrect" && (p.rratio - q.rratio).abs() > 0.006 {
                why.push(format!("corner ratio {} -> {}", p.rratio, q.rratio));
            }
            if kind_class(p.kind) != kind_class(q.kind) {
                why.push(format!("kind {:?} -> {:?}", p.kind, q.kind));
            }
            if net(orig, p.net) != net(back, q.net)
                && !(p.net == 0 && net(back, q.net).starts_with("unconnected-"))
            {
                why.push(format!("net {} -> {}", net(orig, p.net), net(back, q.net)));
            }
            if !why.is_empty() {
                cp.miss(format!(
                    "{} pad {}: {}",
                    f.reference,
                    p.number,
                    why.join(", ")
                ));
            }
        }
    }
    cf.extra = back.footprints.len().saturating_sub(orig.footprints.len());
    out.categories.push(cf);
    out.categories.push(cp);

    // Tracks, as unordered segments
    let mut ct = Category::new("tracks");
    let mut grid = Grid::new();
    for (i, t) in back.tracks.iter().enumerate() {
        grid.insert(t.start, (i, false));
        grid.insert(t.end, (i, true));
    }
    let mut used = vec![false; back.tracks.len()];
    // Tracks shorter than the importer's snap distance can merge into their neighbours
    let tiny = |a: Pt, b: Pt| (a.x - b.x).abs() < 2 * SNAP && (a.y - b.y).abs() < 2 * SNAP;
    for t in orig.tracks.iter().filter(|t| !tiny(t.start, t.end)) {
        ct.total += 1;
        let (s, e) = (mv(t.start), mv(t.end));
        let mut found = None;
        for tol in [TOL, SNAP] {
            found = grid.take_within(s, tol, |&(i, rev)| {
                let q = &back.tracks[i];
                let other = if rev { q.start } else { q.end };
                !used[i]
                    && near(other, e, tol)
                    && q.layer == t.layer
                    && closen(q.width, t.width)
                    && net(back, q.net) == net(orig, t.net)
            });
            if found.is_some() {
                break;
            }
        }
        match found {
            Some((i, _)) => used[i] = true,
            None => ct.miss(format!(
                "{} {:?}-{:?} w {} net {}",
                t.layer,
                s,
                e,
                t.width,
                net(orig, t.net)
            )),
        }
    }
    // Footprint copper drawn as lines, arcs or circles (custom pad shapes too) comes back from
    // KiCad's importer as board tracks: those are expected, segment by segment
    let mut expect: Vec<(String, Pt, Pt)> = Vec::new();
    let mut allow_arcs = 0usize;
    for f in &orig.footprints {
        let mut drawn: Vec<crate::kicad::Drawing> = f
            .drawings
            .iter()
            .filter(|d| d.layer.ends_with(".Cu"))
            .cloned()
            .collect();
        for p in f.pads.iter().filter(|p| p.shape == PadShape::Custom) {
            let smd = matches!(p.kind, PadKind::Smd | PadKind::Connect);
            let cu: Vec<String> = if smd {
                vec![if p.on("B.Cu") && !p.on("F.Cu") {
                    "B.Cu".into()
                } else {
                    "F.Cu".into()
                }]
            } else {
                orig.copper.iter().filter(|c| p.on(c)).cloned().collect()
            };
            for c in cu {
                for d in &p.primitives {
                    let mut d = d.clone();
                    d.layer = c.clone();
                    drawn.push(d);
                }
            }
        }
        for d in drawn {
            let edges = |pts: &[Pt]| {
                (0..pts.len())
                    .map(|i| (pts[i], pts[(i + 1) % pts.len()]))
                    .collect::<Vec<_>>()
            };
            match &d.shape {
                Shape::Line { a, b } => expect.push((d.layer.clone(), mv(*a), mv(*b))),
                Shape::Arc { start, end, .. } => {
                    // A very flat arc comes back straight
                    allow_arcs += 1;
                    expect.push((d.layer.clone(), mv(*start), mv(*end)));
                }
                Shape::Circle { .. } => allow_arcs += 2,
                Shape::Rect { a, b } if !d.filled || d.width > 0 => {
                    for (u, v) in edges(&[*a, Pt::new(b.x, a.y), *b, Pt::new(a.x, b.y)]) {
                        expect.push((d.layer.clone(), mv(u), mv(v)));
                    }
                }
                Shape::Poly(p) if !d.filled || d.width > 0 => {
                    for (u, v) in edges(p) {
                        expect.push((d.layer.clone(), mv(u), mv(v)));
                    }
                }
                _ => {}
            }
        }
    }
    // Board drawings on copper come back as tracks as well
    for d in orig.drawings.iter().filter(|d| d.layer.ends_with(".Cu")) {
        let edges = |pts: &[Pt]| {
            (0..pts.len())
                .map(|i| (pts[i], pts[(i + 1) % pts.len()]))
                .collect::<Vec<_>>()
        };
        match &d.shape {
            Shape::Line { a, b } => expect.push((d.layer.clone(), mv(*a), mv(*b))),
            Shape::Arc { start, end, .. } => {
                allow_arcs += 1;
                expect.push((d.layer.clone(), mv(*start), mv(*end)));
            }
            Shape::Circle { .. } => allow_arcs += 2,
            Shape::Rect { a, b } if !d.filled || d.width > 0 => {
                for (u, v) in edges(&[*a, Pt::new(b.x, a.y), *b, Pt::new(a.x, b.y)]) {
                    expect.push((d.layer.clone(), mv(u), mv(v)));
                }
            }
            Shape::Poly(p) if !d.filled || d.width > 0 => {
                for (u, v) in edges(p) {
                    expect.push((d.layer.clone(), mv(u), mv(v)));
                }
            }
            _ => {}
        }
    }
    // Short tracks the importer snapped to their neighbours
    for t in orig.tracks.iter().filter(|t| tiny(t.start, t.end)) {
        expect.push((t.layer.clone(), mv(t.start), mv(t.end)));
    }
    // A via that comes back with lands removed: pcbferry's importer joins each track or arc of
    // its net that ends on the land with a stub to the via's centre (Altium connects anywhere on
    // the land, KiCad only at the centre once the land may go)
    {
        let index = crate::vias::Index::new(orig);
        // track and arc ends by 1 mm cell: layer, point, width, net
        type End<'b> = (&'b str, Pt, Nm, usize);
        let mut ends: HashMap<(i64, i64), Vec<End>> = HashMap::new();
        let cell = |p: Pt| (p.x.div_euclid(1_000_000), p.y.div_euclid(1_000_000));
        let pieces = orig
            .tracks
            .iter()
            .map(|t| (&t.layer, t.start, t.end, t.width, t.net))
            .chain(
                orig.arcs
                    .iter()
                    .map(|a| (&a.layer, a.start, a.end, a.width, a.net)),
            );
        for (layer, a, b, w, n) in pieces {
            for p in [a, b] {
                ends.entry(cell(p)).or_default().push((layer, p, w, n));
            }
        }
        for v in orig.vias.iter().filter(|v| !index.removed(v).is_empty()) {
            let (cx, cy) = cell(v.at);
            for dx in -1..=1 {
                for dy in -1..=1 {
                    for &(layer, p, w, n) in ends.get(&(cx + dx, cy + dy)).into_iter().flatten() {
                        let d = ((p.x - v.at.x) as f64).hypot((p.y - v.at.y) as f64);
                        if n == v.net && p != v.at && d <= (v.size / 2 + w / 2) as f64 {
                            expect.push((layer.to_string(), mv(p), mv(v.at)));
                        }
                    }
                }
            }
        }
    }
    let expected = |q: &crate::kicad::Track| {
        tiny(q.start, q.end)
            || expect.iter().any(|(l, u, v)| {
                *l == q.layer
                    && ((near(*u, q.start, SNAP) && near(*v, q.end, SNAP))
                        || (near(*u, q.end, SNAP) && near(*v, q.start, SNAP)))
            })
    };
    ct.extra = (0..back.tracks.len())
        .filter(|&i| !used[i] && !expected(&back.tracks[i]))
        .count();
    out.categories.push(ct);

    // Arc tracks
    let mut ca = Category::new("arcs");
    let mut agrid = Grid::new();
    for (i, a) in back.arcs.iter().enumerate() {
        agrid.insert(a.mid, i);
    }
    for a in &orig.arcs {
        ca.total += 1;
        let (s, m, e) = (mv(a.start), mv(a.mid), mv(a.end));
        let mut found = None;
        for tol in [TOL, SNAP] {
            found = agrid.take_within(m, tol, |&i| {
                let q = &back.arcs[i];
                ((near(q.start, s, tol) && near(q.end, e, tol))
                    || (near(q.start, e, tol) && near(q.end, s, tol)))
                    && q.layer == a.layer
                    && closen(q.width, a.width)
                    && net(back, q.net) == net(orig, a.net)
            });
            if found.is_some() {
                break;
            }
        }
        if found.is_none() {
            let straight = back.tracks.iter().enumerate().position(|(i, q)| {
                !used[i]
                    && q.layer == a.layer
                    && ((near(q.start, s, SNAP) && near(q.end, e, SNAP))
                        || (near(q.start, e, SNAP) && near(q.end, s, SNAP)))
            });
            match straight {
                Some(i) => used[i] = true,
                None => ca.miss(format!("{} {:?} {:?} {:?}", a.layer, s, m, e)),
            }
        }
    }
    ca.extra = agrid.unused().saturating_sub(allow_arcs);
    // Arcs that came back straight used up some tracks
    let extra_now = (0..back.tracks.len())
        .filter(|&i| !used[i] && !expected(&back.tracks[i]))
        .count();
    if let Some(c) = out.categories.iter_mut().find(|c| c.name == "tracks") {
        c.extra = extra_now;
        if c.extra > 0 && std::env::var_os("K2A_DEBUG").is_some() {
            for q in (0..back.tracks.len())
                .filter(|&i| !used[i] && !expected(&back.tracks[i]))
                .map(|i| &back.tracks[i])
            {
                c.examples.push(format!(
                    "extra {} {:?}-{:?} w {} net {}",
                    q.layer,
                    q.start,
                    q.end,
                    q.width,
                    net(back, q.net)
                ));
            }
        }
    }
    out.categories.push(ca);

    // Vias
    let mut cv = Category::new("vias");
    let mut vgrid = Grid::new();
    for (i, v) in back.vias.iter().enumerate() {
        vgrid.insert(v.at, i);
    }
    for v in &orig.vias {
        cv.total += 1;
        let found = vgrid.take(mv(v.at), |&i| {
            let q = &back.vias[i];
            closen(q.size, v.size)
                && closen(q.drill, v.drill)
                && net(back, q.net) == net(orig, v.net)
                && q.top == v.top
                && q.bottom == v.bottom
        });
        if found.is_none() {
            cv.miss(format!(
                "{:?} {} / {} {}",
                mv(v.at),
                v.size,
                v.drill,
                net(orig, v.net)
            ));
        }
    }
    cv.extra = vgrid.unused();
    out.categories.push(cv);

    // Zones: same layer and net, and the same filled area within 0.1 %
    let mut cz = Category::new("zone fills");
    let area_of = |b: &Board, layer: &str, n: &str| -> f64 {
        b.zones
            .iter()
            .filter(|z| !z.keepout && net(b, z.net) == n)
            .flat_map(|z| z.fills.iter())
            .filter(|(l, _)| l == layer)
            .map(|(_, p)| poly_area(p))
            .sum()
    };
    let mut seen = std::collections::HashSet::new();
    for z in orig.zones.iter().filter(|z| !z.keepout) {
        for (l, _) in &z.fills {
            let key = (l.clone(), net(orig, z.net));
            if !seen.insert(key.clone()) {
                continue;
            }
            cz.total += 1;
            let (a, b) = (area_of(orig, &key.0, &key.1), area_of(back, &key.0, &key.1));
            if (a - b).abs() > a.max(1.0) * 1e-3 {
                cz.miss(format!(
                    "{} {}: {:.3} mm2 -> {:.3} mm2",
                    key.0,
                    key.1,
                    a / 1e12,
                    b / 1e12
                ));
            }
        }
    }
    out.categories.push(cz);

    // Rule areas: layers, restrictions and outline area
    let mut ck = Category::new("keepouts");
    let sig = |b: &Board, z: &crate::kicad::Zone| {
        let mut ls: Vec<String> = Vec::new();
        for l in &z.layers {
            match l.as_str() {
                "*.Cu" => ls.extend(b.copper.iter().cloned()),
                "F&B.Cu" => ls.extend(["F.Cu".to_string(), "B.Cu".to_string()]),
                l if l.ends_with(".Cu") => ls.push(l.to_string()),
                _ => {}
            }
        }
        ls.sort();
        ls.dedup();
        (ls, z.no_vias, z.no_tracks, z.no_pour, z.no_pads)
    };
    let mut kb: Vec<_> = back
        .zones
        .iter()
        .filter(|z| z.keepout)
        .map(|z| (sig(back, z), poly_area(&z.outline)))
        .collect();
    for z in orig
        .zones
        .iter()
        .filter(|z| z.keepout && (z.no_vias || z.no_tracks || z.no_pour || z.no_pads))
    {
        let (s, a) = (sig(orig, z), poly_area(&z.outline));
        // Altium keep-outs are on one copper layer or on all of them, and keep out vias,
        // tracks and pads; pours are kept out by a polygon cutout on each layer, which comes
        // back as a rule area of its own
        let mut parts: Vec<_> = Vec::new();
        if s.1 || s.2 || s.4 {
            if s.0.len() == orig.copper.len() {
                parts.push((s.0.clone(), s.1, s.2, false, s.4));
            } else {
                parts.extend(s.0.iter().map(|l| (vec![l.clone()], s.1, s.2, false, s.4)));
            }
        }
        if s.3 {
            parts.extend(
                s.0.iter()
                    .map(|l| (vec![l.clone()], false, false, true, false)),
            );
        }
        for s in parts {
            ck.total += 1;
            match kb
                .iter()
                .position(|(t, b)| *t == s && (a - b).abs() <= a.max(1.0) * 1e-4)
            {
                Some(i) => {
                    kb.remove(i);
                }
                None => ck.miss(format!("{:?} {:.3} mm2", s, a / 1e12)),
            }
        }
    }
    ck.extra = kb.len();
    out.categories.push(ck);

    // Outline: the same loops, compared by area and length
    let mut co = Category::new("outline");
    let (lo, lb) = (crate::outline::loops(orig), crate::outline::loops(back));
    co.total = lo.len();
    let measure = |lp: &Vec<crate::outline::Vertex>| {
        let pts: Vec<Pt> = lp.iter().flat_map(|v| v.points()).collect();
        poly_area(&pts)
    };
    let mut areas_b: Vec<f64> = lb.iter().map(measure).collect();
    for l in &lo {
        let a = measure(l);
        match areas_b
            .iter()
            .position(|&b| (a - b).abs() <= a.max(1.0) * 1e-4)
        {
            Some(i) => {
                areas_b.remove(i);
            }
            None => co.miss(format!("loop of {:.3} mm2", a / 1e12)),
        }
    }
    co.extra = areas_b.len();
    out.categories.push(co);

    // Footprint graphics: count per layer
    let mut cg = Category::new("footprint graphics");
    let count = |b: &Board, imported: bool| {
        let mut m: HashMap<String, usize> = HashMap::new();
        for f in &b.footprints {
            for d in &f.drawings {
                // Copper comes back as pads and tracks (see above); Eco and Margin have no
                // Altium kind, so KiCad's importer puts them on a free user layer
                // A pad on paste or mask alone becomes shapes on that layer in KiCad's import;
                // those are compared as aperture pads below
                if imported && aperture_at(orig, &d.layer, &d.shape, &mv) {
                    continue;
                }
                if d.layer != "Edge.Cuts"
                    && !d.layer.ends_with(".Cu")
                    && !UNKINDED.contains(&d.layer.as_str())
                {
                    *m.entry(d.layer.clone()).or_default() += segments(&d.shape, d.filled, d.width);
                }
            }
        }
        m
    };
    let (mo, mb) = (count(orig, false), count(back, true));

    // Texts: board texts and footprint fields, by content and layer; placed within a third of
    // their height (Altium keeps no anchor, only the lower left corner, and KiCad's importer
    // measures the text again), and turned the same
    let mut cx = Category::new("texts");
    let texts = |b: &Board, moved: bool| {
        let mut v: Vec<crate::kicad::Text> = b.texts.clone();
        for f in &b.footprints {
            v.extend(f.reference_text.iter().cloned());
            v.extend(f.value_text.iter().cloned());
            v.extend(f.texts.iter().cloned());
        }
        v.retain(|t| !t.text.is_empty() && !UNKINDED.contains(&t.layer.as_str()));
        // the converter writes a text of many lines as a text per line
        if moved {
            v = v.iter().flat_map(crate::convert::text_lines).collect();
            v.retain(|t| !t.text.is_empty());
        }
        if moved {
            for t in &mut v {
                t.at = mv(t.at);
            }
        }
        v
    };
    let (to, mut tb) = (texts(orig, true), texts(back, false));
    // A text starting with '.' reads as an Altium special string to KiCad's importer
    for t in to.iter().filter(|t| t.visible && !t.text.starts_with('.')) {
        cx.total += 1;
        let tol = (t.height / 3).max(25_000);
        let plain = crate::convert::strip_markup(&t.text);
        let k = tb.iter().position(|q| {
            q.text == plain && q.layer == t.layer && near(q.at, t.at, tol) && angle_eq(q.rot, t.rot)
        });
        match k {
            Some(i) => {
                if std::env::var_os("K2A_DEBUG").is_some() {
                    let q = &tb[i];
                    eprintln!("text dx {} dy {}", q.at.x - t.at.x, q.at.y - t.at.y);
                }
                tb.swap_remove(i);
            }
            None => {
                let nearest = tb
                    .iter()
                    .filter(|q| q.text == plain)
                    .min_by_key(|q| (q.at.x - t.at.x).abs() + (q.at.y - t.at.y).abs());
                cx.miss(format!(
                    "{:?} on {} at {:?} rot {} -> {:?}",
                    t.text,
                    t.layer,
                    t.at,
                    t.rot,
                    nearest.map(|q| (q.layer.clone(), q.at, q.rot))
                ));
            }
        }
    }
    out.categories.push(cx);

    // 3D models that the PcbDoc carries (embedded, or found on this machine): each comes back on
    // its footprint, at the same offset and turned the same
    let mut cm = Category::new("3d models");
    for f in &orig.footprints {
        let Some(g) = back
            .footprints
            .iter()
            .find(|g| g.reference == f.reference && close(g.place.at, mv(f.place.at)))
        else {
            continue;
        };
        let mut gm: Vec<&crate::kicad::Model> = g.models.iter().collect();
        for m in f.models.iter().filter(|m| !m.hide && carried(m, f, orig)) {
            cm.total += 1;
            let same = |a: f64, b: f64| ((a - b + 180.0).rem_euclid(360.0) - 180.0).abs() < 0.01;
            let k = gm.iter().position(|q| {
                (0..3).all(|i| {
                    (q.offset[i] - m.offset[i]).abs() < 1e-4 && same(q.rotate[i], m.rotate[i])
                })
            });
            match k {
                Some(i) => {
                    gm.remove(i);
                }
                None => cm.miss(format!(
                    "{} {}: offset {:?} rotate {:?} -> {:?}",
                    f.reference,
                    m.path,
                    m.offset,
                    m.rotate,
                    g.models
                        .iter()
                        .map(|q| (q.offset, q.rotate))
                        .collect::<Vec<_>>()
                )),
            }
        }
    }
    out.categories.push(cm);

    // Aperture pads (paste or mask only): something drawn there on that layer
    let mut cap = Category::new("aperture pads");
    for f in &orig.footprints {
        for p in f.pads.iter().filter(|p| is_aperture(p)) {
            let ls: Vec<String> = p
                .layers
                .iter()
                .flat_map(|l| match l.as_str() {
                    "*.Mask" => vec!["F.Mask".to_string(), "B.Mask".to_string()],
                    "*.Paste" => vec!["F.Paste".to_string(), "B.Paste".to_string()],
                    _ => vec![l.clone()],
                })
                .collect();
            for l in &ls {
                cap.total += 1;
                let c = mv(p.at);
                let hit = back
                    .footprints
                    .iter()
                    .flat_map(|g| g.drawings.iter())
                    .any(|d| &d.layer == l && covers(&d.shape, d.width, c));
                if !hit {
                    cap.miss(format!("{} pad on {l} at {c:?}", f.reference));
                }
            }
        }
    }
    out.categories.push(cap);
    for (l, n) in &mo {
        cg.total += n;
        let k = mb.get(l).copied().unwrap_or(0);
        if k < *n {
            cg.missing += n - k;
            cg.examples.push(format!("{l}: {n} -> {k}"));
        } else if k > *n {
            cg.extra += k - n;
            cg.examples.push(format!("{l}: {n} -> {k}"));
        }
    }
    out.categories.push(cg);

    out
}

/// Graphic pieces an Altium file carries for a KiCad shape: a polygon edge by edge, and a
/// filled one with an outline width as the region plus its edges (Altium regions have no width)
fn segments(s: &Shape, filled: bool, width: Nm) -> usize {
    let edges = match s {
        Shape::Rect { .. } => 4,
        Shape::Poly(p) => (0..p.len())
            .filter(|&i| p[i] != p[(i + 1) % p.len()])
            .count(),
        _ => return 1,
    };
    match (filled, width > 0) {
        (true, true) => 1 + edges,
        (true, false) => 1,
        (false, _) => edges,
    }
}

fn shape_class(p: &crate::kicad::Pad) -> &'static str {
    match p.shape {
        PadShape::Circle => "circle",
        PadShape::Oval if p.size.x == p.size.y => "circle",
        PadShape::Oval => "oval",
        PadShape::Rect => "rect",
        PadShape::RoundRect if p.rratio <= 0.0 => "rect",
        PadShape::RoundRect => "roundrect",
        PadShape::ChamferedRect => "chamfered",
        PadShape::Trapezoid => "trapezoid",
        PadShape::Custom => "custom",
    }
}

fn kind_class(k: PadKind) -> u8 {
    match k {
        PadKind::Smd | PadKind::Connect => 0,
        PadKind::Thru => 1,
        PadKind::Npth => 2,
    }
}

pub fn poly_area(p: &[Pt]) -> f64 {
    let mut a = 0.0;
    for i in 0..p.len() {
        let (u, v) = (p[i], p[(i + 1) % p.len()]);
        a += u.x as f64 * v.y as f64 - v.x as f64 * u.y as f64;
    }
    (a / 2.0).abs()
}

/// Per footprint and layer, how many graphic pieces each board has (for finding differences)
pub fn graphics_by_footprint(orig: &Board, back: &Board) -> Vec<(String, String, usize, usize)> {
    let count = |b: &Board| {
        let mut m: HashMap<(String, String), usize> = HashMap::new();
        for f in &b.footprints {
            for d in &f.drawings {
                if d.layer != "Edge.Cuts" {
                    *m.entry((f.reference.clone(), d.layer.clone())).or_default() +=
                        segments(&d.shape, d.filled, d.width);
                }
            }
        }
        m
    };
    let (a, b) = (count(orig), count(back));
    let mut out: Vec<_> = a
        .iter()
        .filter_map(|(k, &n)| {
            let m = b.get(k).copied().unwrap_or(0);
            (m != n).then(|| (k.0.clone(), k.1.clone(), n, m))
        })
        .collect();
    out.sort();
    out
}

fn bbox(s: &Shape) -> (Pt, Pt) {
    let pts: Vec<Pt> = match s {
        Shape::Line { a, b } | Shape::Rect { a, b } => vec![*a, *b],
        Shape::Arc { start, mid, end } => vec![*start, *mid, *end],
        Shape::Circle { center, radius } => vec![
            Pt::new(center.x - radius, center.y - radius),
            Pt::new(center.x + radius, center.y + radius),
        ],
        Shape::Poly(p) => p.clone(),
    };
    let min = Pt::new(
        pts.iter().map(|p| p.x).min().unwrap_or(0),
        pts.iter().map(|p| p.y).min().unwrap_or(0),
    );
    let max = Pt::new(
        pts.iter().map(|p| p.x).max().unwrap_or(0),
        pts.iter().map(|p| p.y).max().unwrap_or(0),
    );
    (min, max)
}

/// Whether a shape (with its line width) covers a point, by bounding box
fn covers(s: &Shape, width: Nm, p: Pt) -> bool {
    let (a, b) = bbox(s);
    let w = width / 2 + TOL;
    p.x >= a.x - w && p.x <= b.x + w && p.y >= a.y - w && p.y <= b.y + w
}

/// Whether a shape in the imported board sits on an aperture pad of the original
fn aperture_at(orig: &Board, layer: &str, s: &Shape, mv: &dyn Fn(Pt) -> Pt) -> bool {
    let (a, b) = bbox(s);
    orig.footprints.iter().flat_map(|f| f.pads.iter()).any(|p| {
        is_aperture(p)
            && p.layers.iter().any(|l| {
                l == layer
                    || (l == "*.Mask" && layer.ends_with(".Mask"))
                    || (l == "*.Paste" && layer.ends_with(".Paste"))
            })
            && {
                let c = mv(p.at);
                let r = p.size.x.max(p.size.y);
                a.x >= c.x - r && b.x <= c.x + r && a.y >= c.y - r && b.y <= c.y + r
            }
    })
}

/// Prove containment in one filled primitive. Sampling the anchor misses notches
/// and gaps between primitives. If only a union covers it, report the change.
fn anchor_hidden(p: &crate::kicad::Pad, size: Pt) -> bool {
    let (sin, cos) = p.rot.to_radians().sin_cos();
    let local = |v: Pt| {
        let x = v.x as f64 - p.at.x as f64;
        let y = v.y as f64 - p.at.y as f64;
        (x * cos - y * sin, x * sin + y * cos)
    };
    let (w, h) = (size.x as f64 / 2., size.y as f64 / 2.);
    let circle = p.anchor_circle;
    // The centre must be inside and no boundary edge may enter the anchor.
    // Test separation on the box axes and the edge normal (or closest
    // distance for a disc). A shared boundary is harmless.
    let contains = |points: &[Pt]| {
        if points.len() < 3 {
            return false;
        }
        let mut odd = false;
        let mut a = local(points[points.len() - 1]);
        for &v in points {
            let b = local(v);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            if dx == 0. && dy == 0. {
                continue;
            }
            let cross = a.0 * b.1 - a.1 * b.0;
            if (a.1 > 0.) != (b.1 > 0.) && cross / dy > 0. {
                odd = !odd;
            }
            let enters = if circle {
                let t = (-(a.0 * dx + a.1 * dy) / (dx * dx + dy * dy)).clamp(0., 1.);
                (a.0 + t * dx).hypot(a.1 + t * dy) < w
            } else {
                a.0.min(b.0) < w
                    && a.0.max(b.0) > -w
                    && a.1.min(b.1) < h
                    && a.1.max(b.1) > -h
                    && cross.abs() < w * dy.abs() + h * dx.abs()
            };
            if enters {
                return false;
            }
            a = b;
        }
        odd
    };
    p.primitives.iter().any(|d| {
        d.filled
            && match &d.shape {
                Shape::Poly(pts) => contains(pts),
                Shape::Rect { a, b } => contains(&[*a, Pt::new(b.x, a.y), *b, Pt::new(a.x, b.y)]),
                Shape::Circle { center, radius } => {
                    let (x, y) = local(*center);
                    let farthest = if circle {
                        x.hypot(y) + w
                    } else {
                        (x.abs() + w).hypot(y.abs() + h)
                    };
                    farthest <= *radius as f64
                }
                _ => false,
            }
    })
}

/// A pad on paste or mask alone (a hole is a pad even without copper)
fn is_aperture(p: &crate::kicad::Pad) -> bool {
    matches!(p.kind, PadKind::Smd | PadKind::Connect)
        && !p.layers.iter().any(|l| l.ends_with(".Cu"))
}

/// Whether the converter could carry a model: embedded in the board, or a STEP file it finds
fn carried(m: &crate::kicad::Model, f: &crate::kicad::Footprint, b: &Board) -> bool {
    match m.path.strip_prefix("kicad-embed://") {
        Some(n) => f.embedded.contains_key(n) || b.embedded.contains_key(n),
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A board of one footprint at 50,50 (turned 90°) with these pads
    fn board(pads: &[(&str, &str, &str, &str)]) -> Board {
        let pads: String = pads
            .iter()
            .map(|(n, shape, size, rest)| {
                format!(r#"(pad "{n}" smd {shape} (at 0 0) (size {size}) (layers "F.Cu") {rest})"#)
            })
            .collect();
        crate::kicad::read(&format!(
            r#"(kicad_pcb (version 20241229) (generator "pcbnew") (generator_version "9.0")
                 (layers (0 "F.Cu" signal) (31 "B.Cu" signal))
                 (footprint "L:F" (layer "F.Cu") (at 50 50 90)
                   (property "Reference" "K1" (at 0 0) (layer "F.SilkS")) {pads}))"#
        ))
        .unwrap()
    }

    /// A custom pad: its anchor (rect or circle) and a filled 2 mm square
    fn custom(anchor: &str) -> String {
        format!(
            r#"(options (clearance outline) (anchor {anchor}))
               (primitives (gr_poly (pts (xy -1 -1) (xy 1 -1) (xy 1 1) (xy -1 1)) (width 0)))"#
        )
    }

    fn pad_misses(orig: &Board, back: &Board) -> Vec<String> {
        compare(orig, back).get("pads").examples.clone()
    }

    #[test]
    fn a_pad_below_altiums_smallest_comes_back_at_it() {
        let (rect, circle) = (custom("rect"), custom("circle"));
        let orig = board(&[
            ("1", "custom", "0.000001 0.000001", &rect),
            ("2", "rect", "0.000001 0.000001", ""),
            ("3", "custom", "0.0000005 0.0000005", &circle),
            ("4", "rect", "1 0.5", ""),
        ]);
        let back = board(&[
            ("1", "custom", "0.001 0.001", &rect),
            ("2", "rect", "0.001 0.001", ""),
            ("3", "custom", "0.001 0.001", &circle),
            ("4", "rect", "1 0.5", ""),
        ]);
        assert_eq!(pad_misses(&orig, &back), Vec::<String>::new());
        // A real difference still counts: a pad that grew, one that shrank to the smallest
        let back = board(&[
            ("1", "custom", "0.001 0.001", &rect),
            ("2", "rect", "0.002 0.001", ""),
            ("3", "custom", "0.001 0.001", &circle),
            ("4", "rect", "0.001 0.001", ""),
        ]);
        let m = pad_misses(&orig, &back);
        assert_eq!(m.len(), 2, "{m:?}");
        assert!(m[0].starts_with("K1 pad 2: size"), "{m:?}");
        assert!(m[1].starts_with("K1 pad 4: size"), "{m:?}");
    }

    #[test]
    fn a_custom_pads_anchor_counts_only_outside_its_shape() {
        let rect = custom("rect");
        let orig = board(&[
            ("1", "custom", "0.5 1.5", &rect),
            ("2", "custom", "3 0.5", &rect),
        ]);
        // Pad 1's anchor stays inside the 2 mm square: the copper is the same
        let back = board(&[
            ("1", "custom", "0.3 0.4", &rect),
            ("2", "custom", "3 0.5", &rect),
        ]);
        assert_eq!(pad_misses(&orig, &back), Vec::<String>::new());
        // Pad 2's anchor sticks out of it (3 mm): its size is copper; pad 1's at 2.5 mm too
        let back = board(&[
            ("1", "custom", "0.5 2.5", &rect),
            ("2", "custom", "1.5 0.5", &rect),
        ]);
        let m = pad_misses(&orig, &back);
        assert_eq!(m.len(), 2, "{m:?}");
        assert!(m[0].starts_with("K1 pad 1: size"), "{m:?}");
        assert!(m[1].starts_with("K1 pad 2: size"), "{m:?}");
    }

    #[test]
    fn concave_anchor_regression() {
        // A 2 mm square with a notch down from the top edge to y=0.25.
        let shape = r#"(options (clearance outline) (anchor rect))
          (primitives (gr_poly (pts (xy -1 -1) (xy 1 -1) (xy 1 1)
          (xy 0.1 1) (xy 0.1 0.25) (xy -0.1 0.25) (xy -0.1 1) (xy -1 1)) (width 0)))"#;
        for shape in [
            shape.to_owned(),
            shape.replace("anchor rect", "anchor circle"),
        ] {
            let shape = shape.as_str();
            let old = board(&[("1", "custom", "0.4 0.4", shape)]);
            let new = board(&[("1", "custom", "1.5 1.5", shape)]);
            assert!(
                !pad_misses(&old, &new).is_empty(),
                "changed copper passed as identical"
            );
        }
    }
}
