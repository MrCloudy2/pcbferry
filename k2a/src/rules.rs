//! Design rules (Rules6) and net classes (Classes6) from the KiCad project and board setup.
//!
//! Altium rules have a scope and a priority (1 = first); KiCad's net classes become Altium net
//! classes with their own Clearance, Width and RoutingVias rules ahead of the board-wide ones.

use crate::altium::{mil, Buf, Doc, Props};
use crate::kicad::{Board, Nm};
use crate::project::Project;

/// Altium's rule kinds as stored ahead of each rule's properties
mod kind {
    pub const CLEARANCE: (u16, &str) = (0, "Clearance");
    pub const WIDTH: (u16, &str) = (2, "Width");
    pub const ROUTING_VIAS: (u16, &str) = (11, "RoutingVias");
    pub const SOLDER_MASK_EXPANSION: (u16, &str) = (13, "SolderMaskExpansion");
    pub const PASTE_MASK_EXPANSION: (u16, &str) = (14, "PasteMaskExpansion");
    pub const SHORT_CIRCUIT: (u16, &str) = (15, "ShortCircuit");
    pub const UNROUTED_NET: (u16, &str) = (16, "UnRoutedNet");
    pub const MINIMUM_ANNULAR_RING: (u16, &str) = (19, "MinimumAnnularRing");
    pub const NET_ANTENNAE: (u16, &str) = (56, "NetAntennae");
    pub const POLYGON_CONNECT: (u16, &str) = (20, "PolygonConnect");
    pub const HOLE_SIZE: (u16, &str) = (42, "HoleSize");
    pub const DIFF_PAIRS_ROUTING: (u16, &str) = (51, "DiffPairsRouting");
    pub const HOLE_TO_HOLE: (u16, &str) = (52, "HoleToHoleClearance");
    pub const MASK_SLIVER: (u16, &str) = (53, "MinimumSolderMaskSliver");
    pub const SILK_TO_MASK: (u16, &str) = (54, "SilkToSolderMaskClearance");
    pub const SILK_TO_SILK: (u16, &str) = (55, "SilkToSilkClearance");
    pub const BOARD_OUTLINE: (u16, &str) = (63, "BoardOutlineClearance");
}

struct Writer<'a> {
    doc: &'a mut Doc,
    n: usize,
    /// Rule names so far: Altium wants each name once, so a repeated one gets "_2", "_3"...
    names: std::collections::HashSet<String>,
}

impl Writer<'_> {
    /// One rule: the kind's id, then its properties
    fn rule(
        &mut self,
        k: (u16, &str),
        name: &str,
        scope1: &str,
        scope2: &str,
        priority: usize,
        f: impl FnOnce(&mut Props),
    ) {
        let mut unique = name.to_string();
        let mut k2 = 2;
        while self.names.contains(&unique) {
            unique = format!("{name}_{k2}");
            k2 += 1;
        }
        self.names.insert(unique.clone());
        let name = unique;
        let mut p = Props::new();
        p.bool("SELECTION", false)
            .set("LAYER", "UNKNOWN")
            .bool("LOCKED", false);
        p.bool("POLYGONOUTLINE", false)
            .bool("USERROUTED", true)
            .bool("KEEPOUT", false)
            .num("UNIONINDEX", 0);
        p.set("RULEKIND", k.1).set(
            "NETSCOPE",
            if k.0 == kind::CLEARANCE.0 {
                "DifferentNets"
            } else {
                "AnyNet"
            },
        );
        p.set("LAYERKIND", "SameLayer")
            .set("SCOPE1EXPRESSION", scope1)
            .set("SCOPE2EXPRESSION", scope2);
        p.set("NAME", name.as_str())
            .bool("ENABLED", true)
            .num("PRIORITY", priority)
            .set("COMMENT", "");
        p.set("UNIQUEID", crate::convert::unique_id(3_000_000 + self.n))
            .bool("DEFINEDBYLOGICALDOCUMENT", false);
        f(&mut p);
        let mut b = Buf::default();
        b.u16(k.0).bytes(&p.encode());
        self.doc.storage("Rules6").push(&b.0);
        self.n += 1;
    }
}

/// KiCad's DRC passes a gap that misses its rule by up to 0.0005 mm (its DRC epsilon); Altium
/// has no such margin, and flagged video's 0.1995 mm gaps against 0.2 mm by the dozen
const DRC_EPSILON: Nm = 500;

/// A clearance as Altium checks it, KiCad's less its DRC epsilon
fn gap(g: Nm) -> String {
    mil((g - DRC_EPSILON).max(0))
}

/// A name inside a query's quotes
fn quote(name: &str) -> String {
    name.replace('\'', "''")
}

fn scope_class(name: &str) -> String {
    format!("InNetClass('{}')", quote(name))
}

/// The longest scope written for a list of polygons. Altium's own KiCad importer writes a
/// polygon clearance scope of 1265 characters (36 `InNamedPolygon` terms, jetson-nano-baseboard
/// imported and saved by Altium Designer), the longest in the native files at hand; a list is
/// kept well under that and split over several rules beyond it
const MAX_SCOPE: usize = 1000;

/// Terms joined with " Or ", in as few scopes as keep each within MAX_SCOPE. `wrap` makes the
/// scope of the joined terms and their number
fn or_scopes(terms: &[String], wrap: impl Fn(&str, usize) -> String) -> Vec<String> {
    let mut out = Vec::new();
    let mut part: Vec<&str> = Vec::new();
    for t in terms {
        part.push(t);
        if part.len() > 1 && wrap(&part.join(" Or "), part.len()).len() > MAX_SCOPE {
            part.pop();
            out.push(wrap(&part.join(" Or "), part.len()));
            part = vec![t];
        }
    }
    if !part.is_empty() {
        out.push(wrap(&part.join(" Or "), part.len()));
    }
    out
}

/// Polygons themselves, as a Polygon Connect rule's second scope must name them, in one or more
/// scopes. InNamedPolygon matches only the copper a polygon has poured, so a connect rule scoped
/// with it never reaches the pour being built and Altium falls back to the board-wide rule.
/// Altium's queries put each comparison in brackets of its own when they are combined
fn scope_polygons(names: &[&str]) -> Vec<String> {
    let terms: Vec<String> = names
        .iter()
        .map(|n| format!("(Name = '{}')", quote(n)))
        .collect();
    or_scopes(&terms, |s, n| {
        if n == 1 {
            format!("IsPolygon And {s}")
        } else {
            format!("IsPolygon And ({s})")
        }
    })
}

/// A length for a rule's name: "0.5mm"
fn mm_name(nm: Nm) -> String {
    let s = format!("{:.6}", nm as f64 / 1e6);
    format!("{}mm", s.trim_end_matches('0').trim_end_matches('.'))
}

/// How a polygon joins copper, as a rule writes it
#[derive(Clone, PartialEq)]
enum Style {
    Direct,
    NoConnect,
    /// Spoke width, air gap, and whether the spokes run diagonally
    Relief(Nm, Nm, bool),
}

impl Style {
    /// For the rule's name: "Direct", "Relief_0.5mm_0.5mm" (spoke width, then air gap)
    fn name(&self) -> String {
        match self {
            Style::Direct => "Direct".into(),
            Style::NoConnect => "NoConnect".into(),
            Style::Relief(w, g, _) => format!("Relief_{}_{}", mm_name(*w), mm_name(*g)),
        }
    }

    fn write(&self, p: &mut Props) {
        match self {
            Style::Direct => {
                p.set("CONNECTSTYLE", "Direct");
            }
            Style::NoConnect => {
                p.set("CONNECTSTYLE", "NoConnect");
            }
            Style::Relief(w, g, diagonal) => {
                p.set("CONNECTSTYLE", "Relief")
                    .set("RELIEFCONDUCTORWIDTH", mil(*w));
                p.set("AIRGAPWIDTH", mil(*g)).num("RELIEFENTRIES", 4).set(
                    "POLYGONRELIEFANGLE",
                    if *diagonal { "45 Angle" } else { "90 Angle" },
                );
            }
        }
    }
}

/// Polygons that share a Polygon Connect rule: its first scope and style, and the polygons, in
/// the order they first come
type ConnectGroups<'a> = Vec<((String, Style), Vec<&'a str>)>;

fn add_to_group<'a>(groups: &mut ConnectGroups<'a>, key: (String, Style), name: &'a str) {
    match groups.iter_mut().find(|(k, _)| *k == key) {
        Some((_, names)) => names.push(name),
        None => groups.push((key, vec![name])),
    }
}

/// Whether KiCad runs a pad's thermal spokes diagonally: Altium's relief has only two angles,
/// along the pad's axes ("90 Angle") or across them ("45 Angle")
fn diagonal(p: &crate::kicad::Pad) -> bool {
    let a = p.spoke_angle.rem_euclid(90.0);
    (22.5..67.5).contains(&a)
}

/// The pads of a zone's net on its layers that KiCad joins with diagonal spokes, as a query, or
/// None when there are none. A part whose every such pad is diagonal is named whole, else its
/// pads one by one
fn diagonal_pads(b: &Board, z: &crate::kicad::Zone) -> Option<String> {
    use std::collections::BTreeMap;
    // designator -> pad name -> (pads, diagonal pads)
    let mut parts: BTreeMap<&str, BTreeMap<&str, (usize, usize)>> = BTreeMap::new();
    for fp in &b.footprints {
        if fp.reference.is_empty() {
            continue;
        }
        for p in &fp.pads {
            if p.net != z.net || !z.layers.iter().any(|l| p.on(l)) {
                continue;
            }
            let e = parts
                .entry(&fp.reference)
                .or_default()
                .entry(&p.number)
                .or_default();
            e.0 += 1;
            e.1 += diagonal(p) as usize;
        }
    }
    let mut terms = Vec::new();
    for (part, pads) in &parts {
        let diag: Vec<&str> = pads
            .iter()
            .filter(|(_, &(n, d))| 2 * d >= n && d > 0)
            .map(|(name, _)| *name)
            .collect();
        if diag.is_empty() {
            continue;
        }
        if diag.len() == pads.len() {
            terms.push(format!("InComponent('{}')", quote(part)));
        } else {
            // A pad's Name in a query is "designator-number", though the pad shows the number
            terms.extend(
                diag.iter()
                    .map(|n| format!("(Name = '{}')", quote(&format!("{part}-{n}")))),
            );
        }
    }
    (!terms.is_empty()).then(|| format!("IsPad And ({})", terms.join(" Or ")))
}

/// Sizes the board actually uses, so maximum limits never flag what is already there
struct Used {
    min_track: Nm,
    max_track: Nm,
    max_via: Nm,
    max_via_drill: Nm,
    max_hole: Nm,
    min_hole: Nm,
}

fn used(b: &Board) -> Used {
    let max_track = b
        .tracks
        .iter()
        .map(|t| t.width)
        .chain(b.arcs.iter().map(|a| a.width))
        .max()
        .unwrap_or(0);
    let min_track = b
        .tracks
        .iter()
        .map(|t| t.width)
        .chain(b.arcs.iter().map(|a| a.width))
        .filter(|&w| w > 0)
        .min()
        .unwrap_or(0);
    let max_via = b.vias.iter().map(|v| v.size).max().unwrap_or(0);
    let max_via_drill = b.vias.iter().map(|v| v.drill).max().unwrap_or(0);
    let holes = b
        .footprints
        .iter()
        .flat_map(|f| f.pads.iter())
        .filter(|p| p.drill.x > 0)
        .map(|p| p.drill.x.max(p.drill.y))
        .chain(b.vias.iter().map(|v| v.drill));
    let (mut min_hole, mut max_hole) = (Nm::MAX, 0);
    for h in holes {
        min_hole = min_hole.min(h);
        max_hole = max_hole.max(h);
    }
    Used {
        min_track,
        max_track,
        max_via,
        max_via_drill,
        max_hole,
        min_hole: if min_hole == Nm::MAX { 0 } else { min_hole },
    }
}

pub fn write(doc: &mut Doc, b: &Board, project: Option<&Project>, polygons: &[Vec<String>]) {
    let empty = Project::default();
    let pr = project.unwrap_or(&empty);
    let u = used(b);
    let def = pr.default_class();
    // Net classes other than Default, with at least one net in them
    let classes: Vec<_> = pr
        .classes
        .iter()
        .filter(|c| c.name != "Default")
        .filter(|c| b.nets.iter().skip(1).any(|n| pr.class_of(n) == c.name))
        .collect();

    for (i, c) in classes.iter().enumerate() {
        let mut p = Props::new();
        p.bool("SELECTION", false)
            .set("LAYER", "MULTILAYER")
            .bool("LOCKED", false);
        p.bool("POLYGONOUTLINE", false)
            .bool("USERROUTED", true)
            .bool("KEEPOUT", false)
            .num("UNIONINDEX", 0);
        p.set("NAME", c.name.as_str())
            .num("KIND", 0)
            .bool("SUPERCLASS", false);
        for (k, n) in b
            .nets
            .iter()
            .skip(1)
            .filter(|n| pr.class_of(n) == c.name)
            .enumerate()
        {
            p.set(&format!("M{k}"), crate::altium::net_name(n));
        }
        p.bool("SELECTED", false)
            .set("UNIQUEID", crate::convert::unique_id(2_000_000 + i));
        doc.storage("Classes6").push(&p.encode());
    }

    let mut w = Writer {
        doc,
        n: 0,
        names: Default::default(),
    };
    let last = classes.len() + 1;

    // Clearance: per class first, the board-wide one last
    let base_clear = def
        .and_then(|d| d.clearance)
        .or(pr.rules.min_clearance)
        .unwrap_or(200_000);
    // Polygon clearance where a zone asks for more than the board does. These come first: Altium
    // takes only the first rule that matches a pair, and a class rule or the board-wide one
    // ahead of them would leave the pour at the smaller gap.
    // One rule per gap for all the polygons that ask for it (#34), the widest first: between two
    // such polygons the wider of their gaps holds, as in KiCad, and as Altium's own KiCad
    // importer orders them
    let mut by_gap: std::collections::BTreeMap<Nm, Vec<String>> = Default::default();
    for (zi, z) in b.zones.iter().enumerate() {
        if z.keepout || z.clearance <= base_clear {
            continue;
        }
        for name in polygons.get(zi).into_iter().flatten() {
            by_gap
                .entry(z.clearance)
                .or_default()
                .push(format!("InNamedPolygon('{}')", quote(name)));
        }
    }
    let mut prio = 1;
    for (&g, terms) in by_gap.iter().rev() {
        for scope in or_scopes(terms, |s, _| s.to_string()) {
            w.rule(
                kind::CLEARANCE,
                &format!("Clearance_Polygons_{}", mm_name(g)),
                &scope,
                "All",
                prio,
                |p| {
                    p.set("GAP", gap(g)).set("GENERICCLEARANCE", gap(g));
                },
            );
            prio += 1;
        }
    }
    // KiCad's local clearances, a pad's over its footprint's, both over the net classes (the
    // pads of pic_programmer's solder jumper are 0.25 mm apart, as their footprint allows, in a
    // 0.28 mm class). After the zones', so a pour keeps its own distance from them
    let mut local: Vec<(String, String, Nm)> = Vec::new();
    for fp in b.footprints.iter().filter(|f| !f.reference.is_empty()) {
        for p in &fp.pads {
            if let Some(c) = p.clearance {
                let name = format!("{}-{}", fp.reference, p.number);
                local.push((name.clone(), format!("(Name = '{}')", quote(&name)), c));
            }
        }
    }
    for fp in b.footprints.iter().filter(|f| !f.reference.is_empty()) {
        if let Some(c) = fp.clearance {
            local.push((
                fp.reference.clone(),
                format!("InComponent('{}')", quote(&fp.reference)),
                c,
            ));
        }
    }
    let mut seen = std::collections::HashSet::new();
    for (name, scope, c) in local {
        if !seen.insert(scope.clone()) {
            continue;
        }
        w.rule(
            kind::CLEARANCE,
            &format!("Clearance_{name}"),
            &scope,
            "All",
            prio,
            |p| {
                p.set("GAP", gap(c)).set("GENERICCLEARANCE", gap(c));
            },
        );
        prio += 1;
    }
    for c in &classes {
        if let Some(g) = c.clearance {
            w.rule(
                kind::CLEARANCE,
                &format!("Clearance_{}", c.name),
                &scope_class(&c.name),
                "All",
                prio,
                |p| {
                    p.set("GAP", gap(g)).set("GENERICCLEARANCE", gap(g));
                },
            );
            prio += 1;
        }
    }
    w.rule(kind::CLEARANCE, "Clearance", "All", "All", prio, |p| {
        p.set("GAP", gap(base_clear))
            .set("GENERICCLEARANCE", gap(base_clear));
    });

    // Track width: preferred from the class, the minimum from the board, the maximum what is used.
    // Altium takes a minimum of 0 as no limit at all (its DRC report shows Min=99999mil), so
    // without one from KiCad the narrowest track the board has is the minimum
    let min_w = pr
        .rules
        .min_track_width
        .filter(|&w| w > 0)
        .unwrap_or(u.min_track);
    let widths: Vec<Nm> = pr.classes.iter().filter_map(|c| c.track_width).collect();
    let max_w = widths
        .iter()
        .copied()
        .chain([u.max_track, min_w])
        .max()
        .unwrap_or(0)
        .max(254_000);
    for (i, c) in classes.iter().enumerate() {
        if let Some(t) = c.track_width {
            w.rule(
                kind::WIDTH,
                &format!("Width_{}", c.name),
                &scope_class(&c.name),
                "All",
                i + 1,
                |p| {
                    p.set("MAXLIMIT", mil(max_w))
                        .set("MINLIMIT", mil(min_w.min(t)))
                        .set("PREFEREDWIDTH", mil(t));
                },
            );
        }
    }
    let pref = def.and_then(|d| d.track_width).unwrap_or(250_000);
    w.rule(kind::WIDTH, "Width", "All", "All", last, |p| {
        p.set("MAXLIMIT", mil(max_w))
            .set("MINLIMIT", mil(min_w.min(pref)))
            .set("PREFEREDWIDTH", mil(pref));
    });

    // Vias
    let min_via = pr.rules.min_via_diameter.unwrap_or(0);
    let min_drill = pr.rules.min_through_hole.unwrap_or(0);
    let via_rule = |p: &mut Props, d: Nm, h: Nm| {
        p.set("HOLEWIDTH", mil(h))
            .set("MINHOLEWIDTH", mil(min_drill.min(h)))
            .set("MAXHOLEWIDTH", mil(u.max_via_drill.max(h)));
        p.set("WIDTH", mil(d))
            .set("MINWIDTH", mil(min_via.min(d)))
            .set("MAXWIDTH", mil(u.max_via.max(d)));
        p.set("VIASTYLE", "Through Hole");
    };
    for (i, c) in classes.iter().enumerate() {
        if let (Some(d), Some(h)) = (c.via_diameter, c.via_drill) {
            w.rule(
                kind::ROUTING_VIAS,
                &format!("RoutingVias_{}", c.name),
                &scope_class(&c.name),
                "All",
                i + 1,
                |p| via_rule(p, d, h),
            );
        }
    }
    let (d, h) = (
        def.and_then(|c| c.via_diameter).unwrap_or(600_000),
        def.and_then(|c| c.via_drill).unwrap_or(300_000),
    );
    w.rule(kind::ROUTING_VIAS, "RoutingVias", "All", "All", last, |p| {
        via_rule(p, d, h)
    });

    // Differential pairs, where the Default class says how
    if let (Some(dw), Some(dg)) = (
        def.and_then(|c| c.diff_pair_width),
        def.and_then(|c| c.diff_pair_gap),
    ) {
        w.rule(
            kind::DIFF_PAIRS_ROUTING,
            "DiffPairsRouting",
            "All",
            "All",
            1,
            |p| {
                p.set("MAXLIMIT", mil(dg))
                    .set("MINLIMIT", mil(dg))
                    .set("MOSTFREQGAP", mil(dg));
                p.set("TOPLAYER_PREFWIDTH", mil(dw))
                    .set("MAXWIDTH", mil(dw))
                    .set("MINWIDTH", mil(dw));
            },
        );
    }

    // Holes
    let lo = if min_drill > 0 {
        min_drill.min(u.min_hole.max(1))
    } else {
        u.min_hole.min(25_400)
    };
    w.rule(kind::HOLE_SIZE, "HoleSize", "All", "All", 1, |p| {
        p.bool("ABSOLUTEVALUES", true)
            .set("MINLIMIT", mil(lo))
            .set("MAXLIMIT", mil(u.max_hole.max(2_540_000)));
    });
    if let Some(g) = pr.rules.min_hole_to_hole {
        w.rule(
            kind::HOLE_TO_HOLE,
            "HoleToHoleClearance",
            "All",
            "All",
            1,
            |p| {
                p.set("GAP", gap(g)).bool("ALLOWSTACKEDMICROVIAS", false);
            },
        );
    }
    if let Some(r) = pr.rules.min_annular {
        // KiCad checks the ring of vias and plated holes, not of unplated ones (jetson's J2
        // mounting holes: 3 mm in a 3.05 mm pad)
        w.rule(
            kind::MINIMUM_ANNULAR_RING,
            "MinimumAnnularRing",
            "IsVia Or (IsPad And (PadIsPlated = 'True'))",
            "All",
            1,
            |p| {
                p.set("MINIMUMRING", mil(r));
            },
        );
    }
    // Dangling vias and tracks are warnings in KiCad unless the board says otherwise: the rules
    // are written disabled then, so Altium does not add its own default for every object
    for (name, scope, on) in [
        ("NetAntennae_Vias", "IsVia", pr.rules.dangling_via_error),
        (
            "NetAntennae",
            "IsTrack Or IsArc",
            pr.rules.dangling_track_error,
        ),
    ] {
        w.rule(kind::NET_ANTENNAE, name, scope, "All", 1, |p| {
            p.remove("ENABLED")
                .bool("ENABLED", on)
                .set("NETANTENNAETOLERANCE", "0mil");
            if !on {
                p.remove("COMMENT")
                    .set("COMMENT", "KiCad reports this as a warning");
            }
        });
    }
    if let Some(g) = pr.rules.min_copper_edge {
        // KiCad's is copper to edge; Altium's takes every object, silkscreen too, which
        // KiCad checks against its own silk clearance instead
        w.rule(
            kind::BOARD_OUTLINE,
            "BoardOutlineClearance",
            "OnCopper Or OnMultiLayer",
            "All",
            1,
            |p| {
                p.set("GAP", gap(g)).set("GENERICCLEARANCE", gap(g));
            },
        );
    }
    // Silkscreen to exposed copper and mask openings: KiCad's silk clearance, none without one
    // (Altium otherwise adds its own 10 mil rule, which KiCad's demos break by the hundred)
    let silk = pr.rules.min_silk_clearance.unwrap_or(0);
    w.rule(
        kind::SILK_TO_MASK,
        "SilkToSolderMaskClearance",
        "All",
        "All",
        1,
        |p| {
            p.set("MINSILKSCREENTOMASKGAP", mil(silk))
                .bool("CLEARANCETOEXPOSEDCOPPER", true);
        },
    );
    if let Some(g) = pr.rules.min_silk_clearance {
        w.rule(
            kind::SILK_TO_SILK,
            "SilkToSilkClearance",
            "All",
            "All",
            1,
            |p| {
                p.set("SILKTOSILKCLEARANCE", mil(g));
            },
        );
    }

    // Mask and paste, from the board's setup
    w.rule(
        kind::SOLDER_MASK_EXPANSION,
        "SolderMaskExpansion",
        "All",
        "All",
        1,
        |p| {
            p.set("EXPANSION", mil(b.mask_expansion))
                .bool("ISTENTINGTOP", false)
                .bool("ISTENTINGBOTTOM", false);
        },
    );
    w.rule(
        kind::PASTE_MASK_EXPANSION,
        "PasteMaskExpansion",
        "All",
        "All",
        1,
        |p| {
            p.set("EXPANSION", mil(b.paste_expansion));
            if b.paste_ratio != 0.0 {
                // Altium's percentage is of the pad area; KiCad's ratio of its side
                let area = ((1.0 + 2.0 * b.paste_ratio).powi(2) - 1.0) * 100.0;
                p.set("PERCENTAGE", format!("{area:.3}"))
                    .set("USEPASTE", "Percent");
            }
        },
    );
    // KiCad's minimum mask web, 0 (no check) when it has none: Altium's own default is 10 mil
    w.rule(
        kind::MASK_SLIVER,
        "MinimumSolderMaskSliver",
        "All",
        "All",
        1,
        |p| {
            p.set("MINSOLDERMASKWIDTH", mil(b.mask_min_width));
        },
    );

    // How copper joins polygons. The first scope is the pad or via, the second the polygon.
    // KiCad joins vias to a zone solidly whatever the zone says about pads
    let direct = |p: &mut Props| {
        p.set("CONNECTSTYLE", "Direct");
    };
    w.rule(
        kind::POLYGON_CONNECT,
        "PolygonConnect_Vias",
        "IsVia",
        "IsPolygon",
        1,
        direct,
    );
    // Then pads, each zone as KiCad set it, in three rounds so each polygon keeps its rules in
    // order: surface pads of "thru_hole_only" zones, then pads KiCad joins with diagonal spokes,
    // then the zone's own style. Polygons that share a rule share one (#34); a rule's second
    // scope names only its own polygons, so the order between rules of a round does not matter
    let mut rounds: [ConnectGroups; 3] = Default::default();
    for (zi, z) in b.zones.iter().enumerate() {
        if z.keepout {
            continue;
        }
        let names = polygons.get(zi).map(Vec::as_slice).unwrap_or_default();
        if names.is_empty() {
            continue;
        }
        let relief = |diagonal| Style::Relief(z.thermal_bridge, z.thermal_gap, diagonal);
        let mut keys = [None, None, None];
        match z.connect.as_str() {
            "solid" => keys[2] = Some(("All".to_string(), Style::Direct)),
            "none" => keys[2] = Some(("IsPad".to_string(), Style::NoConnect)),
            connect => {
                if connect == "thru_hole_only" {
                    // Surface pads solid, through-hole pads with thermals
                    keys[0] = Some(("IsPad And (HoleSize = 0)".to_string(), Style::Direct));
                }
                // Pads KiCad joins with diagonal spokes (round pads, by default), ahead of the
                // zone's own rule: spokes along the axes of a fine-pitch grid run into the
                // neighbouring pads and Altium leaves the pad cut off (jetson's J18). Grouped
                // only with polygons whose list of such pads is the same
                keys[1] = diagonal_pads(b, z).map(|scope| (scope, relief(true)));
                keys[2] = Some(("IsPad".to_string(), relief(false)));
            }
        }
        for (round, key) in rounds.iter_mut().zip(keys) {
            if let Some(key) = key {
                for name in names {
                    add_to_group(round, key.clone(), name);
                }
            }
        }
    }
    // The zones' most common style, last, for every polygon: the others' own rules come ahead
    // of it, so only the polygons that differ are named
    let common = rounds[2]
        .iter()
        .enumerate()
        .max_by_key(|(i, (_, names))| (names.len(), std::cmp::Reverse(*i)))
        .map(|(i, _)| i);
    let common = common.map(|i| rounds[2].remove(i));
    let mut prio = 2;
    for (round, suffix) in rounds.iter().zip(["_SMD", "_45", ""]) {
        for ((scope1, connect), names) in round {
            for scope2 in scope_polygons(names) {
                w.rule(
                    kind::POLYGON_CONNECT,
                    &format!("PolygonConnect_{}{suffix}", connect.name()),
                    scope1,
                    &scope2,
                    prio,
                    |p| connect.write(p),
                );
                prio += 1;
            }
        }
    }
    if let Some(((scope1, connect), _)) = &common {
        w.rule(
            kind::POLYGON_CONNECT,
            &format!("PolygonConnect_{}", connect.name()),
            scope1,
            "IsPolygon",
            prio,
            |p| connect.write(p),
        );
        prio += 1;
    }
    w.rule(
        kind::POLYGON_CONNECT,
        "PolygonConnect",
        "All",
        "All",
        prio,
        |p| {
            p.set("CONNECTSTYLE", "Relief")
                .set("RELIEFCONDUCTORWIDTH", mil(500_000))
                .set("AIRGAPWIDTH", mil(500_000));
            p.num("RELIEFENTRIES", 4)
                .set("POLYGONRELIEFANGLE", "90 Angle");
        },
    );

    w.rule(kind::SHORT_CIRCUIT, "ShortCircuit", "All", "All", 1, |p| {
        p.bool("ALLOWED", false);
    });
    w.rule(kind::UNROUTED_NET, "UnRoutedNet", "All", "All", 1, |p| {
        p.bool("CHECKBADCONNECTIONS", false);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rules of a written doc as (kind id, properties)
    fn rules(doc: &Doc) -> Vec<(u16, std::collections::HashMap<String, String>)> {
        let d = &doc.storages["Rules6"].data;
        let mut out = Vec::new();
        let mut i = 0;
        while i < d.len() {
            let id = u16::from_le_bytes([d[i], d[i + 1]]);
            let n = u32::from_le_bytes(d[i + 2..i + 6].try_into().unwrap()) as usize;
            let text = String::from_utf8_lossy(&d[i + 6..i + 6 + n - 1]).into_owned();
            let kv = text
                .split('|')
                .filter_map(|f| f.split_once('='))
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            out.push((id, kv));
            i += 6 + n;
        }
        out
    }

    #[test]
    fn classes_get_rules_ahead_of_the_board() {
        let b = Board {
            nets: vec!["".into(), "+5V".into(), "SIG".into()],
            ..Default::default()
        };
        let p = crate::project::parse(
            r#"{"board": {"design_settings": {"rules": {"min_track_width": 0.15, "min_hole_to_hole": 0.25}}},
                "net_settings": {"classes": [{"name": "Default", "clearance": 0.2, "track_width": 0.25, "via_diameter": 0.6, "via_drill": 0.3},
                                             {"name": "pwr", "clearance": 0.3, "track_width": 0.5}],
                                 "netclass_patterns": [{"netclass": "pwr", "pattern": "+*V"}]}}"#,
        )
        .unwrap();
        let mut doc = Doc::default();
        write(&mut doc, &b, Some(&p), &[]);
        let r = rules(&doc);
        let find = |name: &str| {
            r.iter()
                .find(|(_, kv)| kv["NAME"] == name)
                .unwrap_or_else(|| panic!("{name}"))
        };
        let (id, c) = find("Clearance_pwr");
        assert_eq!(
            (*id, c["SCOPE1EXPRESSION"].as_str(), c["PRIORITY"].as_str()),
            (0, "InNetClass('pwr')", "1")
        );
        // KiCad's 0.3 mm less its 0.0005 mm DRC epsilon
        assert_eq!(c["GAP"], "11.7913mil");
        let (_, c) = find("Clearance");
        assert_eq!(
            (
                c["SCOPE1EXPRESSION"].as_str(),
                c["PRIORITY"].as_str(),
                c["GAP"].as_str()
            ),
            ("All", "2", "7.8543mil")
        );
        let (id, w) = find("Width_pwr");
        assert_eq!(
            (*id, w["PREFEREDWIDTH"].as_str(), w["MINLIMIT"].as_str()),
            (2, "19.685mil", "5.9055mil")
        );
        assert_eq!(find("HoleToHoleClearance").1["GAP"], "9.8228mil");
        // The class lists its nets
        let c = String::from_utf8_lossy(&doc.storages["Classes6"].data).into_owned();
        assert!(
            c.contains("|NAME=pwr|KIND=0") && c.contains("|M0=+5V|") && !c.contains("SIG"),
            "{c}"
        );
    }

    type Rules = Vec<(u16, std::collections::HashMap<String, String>)>;

    fn zone(connect: &str, clearance: Nm) -> crate::kicad::Zone {
        crate::kicad::Zone {
            net: 1,
            layers: vec!["F.Cu".into()],
            outline: Vec::new(),
            keepout: false,
            no_vias: false,
            no_tracks: false,
            no_pour: false,
            no_pads: false,
            no_footprints: false,
            priority: 0,
            clearance,
            connect: connect.into(),
            thermal_gap: 250_000,
            thermal_bridge: 300_000,
            min_thickness: 250_000,
            fills: Vec::new(),
        }
    }

    /// Zones written with a Default class of 0.2 mm, each with the polygons named
    fn zone_rules(zones: Vec<crate::kicad::Zone>, polys: &[&[&str]]) -> Rules {
        let b = Board {
            nets: vec!["".into(), "GND".into()],
            zones,
            ..Default::default()
        };
        let p = crate::project::parse(
            r#"{"net_settings": {"classes": [{"name": "Default", "clearance": 0.2}]}}"#,
        )
        .unwrap();
        let polys: Vec<Vec<String>> = polys
            .iter()
            .map(|l| l.iter().map(|n| n.to_string()).collect())
            .collect();
        let mut doc = Doc::default();
        write(&mut doc, &b, Some(&p), &polys);
        rules(&doc)
    }

    /// The rule of a kind Altium applies first, by priority, to a polygon's copper (`scope`
    /// "SCOPE1EXPRESSION": clearance) or to a pad joining it (`scope` "SCOPE2EXPRESSION":
    /// Polygon Connect): the first whose scope is everything, any polygon or names this one
    fn first_for<'a>(
        r: &'a Rules,
        k: (u16, &str),
        scope: &str,
        name: &str,
    ) -> &'a std::collections::HashMap<String, String> {
        let mut of_kind: Vec<_> = r
            .iter()
            .filter(|(id, _)| *id == k.0)
            .map(|(_, kv)| kv)
            .collect();
        of_kind.sort_by_key(|kv| kv["PRIORITY"].parse::<usize>().unwrap());
        of_kind
            .into_iter()
            .find(|kv| {
                let s = &kv[scope];
                let pad = scope == "SCOPE1EXPRESSION"
                    || ["All", "IsPad"].contains(&kv["SCOPE1EXPRESSION"].as_str());
                pad && (s == "All"
                    || s == "IsPolygon"
                    || s.contains(&format!("InNamedPolygon('{name}')"))
                    || s.contains(&format!("(Name = '{name}')")))
            })
            .unwrap_or_else(|| panic!("no rule for {name}"))
    }

    #[test]
    fn zone_rules_reach_their_polygons() {
        let b = Board {
            nets: vec!["".into(), "GND".into()],
            zones: vec![zone("solid", 500_000), zone("thru_hole_only", 0)],
            ..Default::default()
        };
        let p = crate::project::parse(
            r#"{"net_settings": {"classes": [{"name": "Default", "clearance": 0.2},
                                             {"name": "pwr", "clearance": 0.3}],
                                 "netclass_patterns": [{"netclass": "pwr", "pattern": "GND"}]}}"#,
        )
        .unwrap();
        let mut doc = Doc::default();
        let polys = vec![vec!["Polygon 0".to_string()], vec!["Polygon 1".to_string()]];
        write(&mut doc, &b, Some(&p), &polys);
        let r = rules(&doc);
        let get = |name: &str| {
            let kv = &r
                .iter()
                .find(|(_, kv)| kv["NAME"] == name)
                .unwrap_or_else(|| panic!("{name}"))
                .1;
            (
                kv["SCOPE1EXPRESSION"].clone(),
                kv["SCOPE2EXPRESSION"].clone(),
                kv["PRIORITY"].clone(),
                kv.get("CONNECTSTYLE").cloned().unwrap_or_default(),
            )
        };
        let s = |a: &str, b: &str, p: &str, c: &str| (a.into(), b.into(), p.into(), c.into());
        // The zone's own clearance ahead of the class and the board
        assert_eq!(
            get("Clearance_Polygons_0.5mm"),
            s("InNamedPolygon('Polygon 0')", "All", "1", "")
        );
        assert_eq!(get("Clearance_pwr").2, "2");
        assert_eq!(get("Clearance").2, "3");
        // Vias always solid; pads by the zone, named as the polygon itself
        assert_eq!(
            get("PolygonConnect_Vias"),
            s("IsVia", "IsPolygon", "1", "Direct")
        );
        assert_eq!(
            get("PolygonConnect_Direct_SMD"),
            s(
                "IsPad And (HoleSize = 0)",
                "IsPolygon And (Name = 'Polygon 1')",
                "2",
                "Direct"
            )
        );
        assert_eq!(
            get("PolygonConnect_Relief_0.3mm_0.25mm"),
            s("IsPad", "IsPolygon And (Name = 'Polygon 1')", "3", "Relief")
        );
        // The most common style (a tie: the first zone's) for the polygons not named
        assert_eq!(
            get("PolygonConnect_Direct"),
            s("All", "IsPolygon", "4", "Direct")
        );
        assert_eq!(get("PolygonConnect").2, "5");
    }

    /// One rule per setting, not per polygon (#34): a zone on two layers and another zone like
    /// it share their rules, a zone that differs gets its own, and every polygon still meets its
    /// own zone's rule first
    #[test]
    fn polygons_share_rules_by_setting() {
        let mut two_layers = zone("thermal", 500_000);
        two_layers.layers = vec!["F.Cu".into(), "B.Cu".into()];
        let mut wide = zone("thermal", 800_000);
        wide.thermal_gap = 500_000;
        let mut keepout = zone("thermal", 900_000);
        keepout.keepout = true;
        let r = zone_rules(
            vec![
                two_layers,
                zone("thermal", 500_000),
                wide,
                zone("solid", 100_000),
                keepout,
                zone("none", 500_000),
            ],
            &[
                &["Polygon 0", "Polygon 1"],
                &["Polygon 2"],
                &["Polygon 3"],
                &["Polygon 4"],
                &[],
                &["Polygon 5"],
            ],
        );
        let list = |k: (u16, &str)| -> Vec<(String, String, String)> {
            let mut v: Vec<_> = r
                .iter()
                .filter(|(id, _)| *id == k.0)
                .map(|(_, kv)| {
                    (
                        kv["PRIORITY"].clone(),
                        kv["NAME"].clone(),
                        kv["SCOPE1EXPRESSION"].clone() + " / " + &kv["SCOPE2EXPRESSION"],
                    )
                })
                .collect();
            v.sort_by_key(|(p, _, _)| p.parse::<usize>().unwrap());
            v
        };
        let s = |p: &str, n: &str, sc: &str| (p.to_string(), n.to_string(), sc.to_string());
        // The widest gap first; the solid zone's 0.1 mm is under the board's and needs none
        assert_eq!(
            list(kind::CLEARANCE),
            vec![
                s(
                    "1",
                    "Clearance_Polygons_0.8mm",
                    "InNamedPolygon('Polygon 3') / All"
                ),
                s(
                    "2",
                    "Clearance_Polygons_0.5mm",
                    "InNamedPolygon('Polygon 0') Or InNamedPolygon('Polygon 1') \
                     Or InNamedPolygon('Polygon 2') Or InNamedPolygon('Polygon 5') / All"
                ),
                s("3", "Clearance", "All / All"),
            ]
        );
        assert_eq!(
            list(kind::POLYGON_CONNECT),
            vec![
                s("1", "PolygonConnect_Vias", "IsVia / IsPolygon"),
                s(
                    "2",
                    "PolygonConnect_Relief_0.3mm_0.5mm",
                    "IsPad / IsPolygon And (Name = 'Polygon 3')"
                ),
                s(
                    "3",
                    "PolygonConnect_Direct",
                    "All / IsPolygon And (Name = 'Polygon 4')"
                ),
                s(
                    "4",
                    "PolygonConnect_NoConnect",
                    "IsPad / IsPolygon And (Name = 'Polygon 5')"
                ),
                s(
                    "5",
                    "PolygonConnect_Relief_0.3mm_0.25mm",
                    "IsPad / IsPolygon"
                ),
                s("6", "PolygonConnect", "All / All"),
            ]
        );
        // Each polygon as its zone has it
        let clear = |n: &str| first_for(&r, kind::CLEARANCE, "SCOPE1EXPRESSION", n)["GAP"].clone();
        for n in ["Polygon 0", "Polygon 1", "Polygon 2", "Polygon 5"] {
            assert_eq!(clear(n), gap(500_000), "{n}");
        }
        assert_eq!(clear("Polygon 3"), gap(800_000));
        assert_eq!(clear("Polygon 4"), gap(200_000));
        let connect = |n: &str| {
            let kv = first_for(&r, kind::POLYGON_CONNECT, "SCOPE2EXPRESSION", n);
            (
                kv["CONNECTSTYLE"].clone(),
                kv.get("AIRGAPWIDTH").cloned().unwrap_or_default(),
            )
        };
        let relief = |g| ("Relief".to_string(), mil(g));
        for n in ["Polygon 0", "Polygon 1", "Polygon 2"] {
            assert_eq!(connect(n), relief(250_000), "{n}");
        }
        assert_eq!(connect("Polygon 3"), relief(500_000));
        assert_eq!(connect("Polygon 4"), ("Direct".into(), String::new()));
        assert_eq!(connect("Polygon 5"), ("NoConnect".into(), String::new()));
    }

    /// A list too long for one scope goes over several rules, each name once
    #[test]
    fn long_polygon_lists_split() {
        let mut zones = Vec::new();
        let mut names = Vec::new();
        // 150 solid zones, the common style, and 100 that join no pads, all at 0.5 mm
        for i in 0..250 {
            zones.push(zone(if i < 150 { "solid" } else { "none" }, 500_000));
            names.push(format!("Polygon {i}"));
        }
        let polys: Vec<[&str; 1]> = names.iter().map(|n| [n.as_str()]).collect();
        let polys: Vec<&[&str]> = polys.iter().map(|p| p.as_slice()).collect();
        let r = zone_rules(zones, &polys);
        let named = |prefix: &str, scope: &str| -> Vec<(String, String, usize)> {
            let mut v: Vec<_> = r
                .iter()
                .filter(|(_, kv)| kv["NAME"].starts_with(prefix))
                .map(|(_, kv)| {
                    (
                        kv["NAME"].clone(),
                        kv[scope].clone(),
                        kv["PRIORITY"].parse::<usize>().unwrap(),
                    )
                })
                .collect();
            v.sort_by_key(|x| x.2);
            v
        };
        let clear = named("Clearance_Polygons_0.5mm", "SCOPE1EXPRESSION");
        let none = named("PolygonConnect_NoConnect", "SCOPE2EXPRESSION");
        for (list, of_each) in [(&clear, 250), (&none, 100)] {
            assert!(list.len() > 1);
            let mut seen = Vec::new();
            for (i, (name, scope, prio)) in list.iter().enumerate() {
                assert!(scope.len() <= MAX_SCOPE, "{name}: {}", scope.len());
                assert_eq!(*prio, list[0].2 + i, "{name}");
                seen.extend(
                    scope
                        .split('\'')
                        .filter(|t| t.starts_with("Polygon "))
                        .map(String::from),
                );
            }
            seen.sort();
            seen.dedup();
            assert_eq!(seen.len(), of_each);
        }
        // Names are unique: the first one plain, then numbered
        assert_eq!(clear[0].0, "Clearance_Polygons_0.5mm");
        assert_eq!(clear[1].0, "Clearance_Polygons_0.5mm_2");
        let mut all: Vec<&String> = r.iter().map(|(_, kv)| &kv["NAME"]).collect();
        let n = all.len();
        all.sort();
        all.dedup();
        assert_eq!(all.len(), n);
        // A split rule still names each polygon with brackets of its own
        assert!(none[0]
            .1
            .starts_with("IsPolygon And ((Name = 'Polygon 150') Or (Name = "));
        // all of them ahead of the board-wide rules
        let prio = |name: &str| {
            r.iter().find(|(_, kv)| kv["NAME"] == name).unwrap().1["PRIORITY"]
                .parse::<usize>()
                .unwrap()
        };
        assert_eq!(prio("Clearance"), clear.last().unwrap().2 + 1);
        assert!(none.last().unwrap().2 < prio("PolygonConnect_Direct"));
        assert_eq!(
            r.iter()
                .find(|(_, kv)| kv["NAME"] == "PolygonConnect_Direct")
                .unwrap()
                .1["SCOPE2EXPRESSION"],
            "IsPolygon"
        );
    }

    /// Round pads get KiCad's 45 degree spokes, the others stay along the pad's axes
    #[test]
    fn diagonal_spokes_where_kicad_has_them() {
        let pad = |n: &str, shape: &str, net: &str, extra: &str| {
            format!(
                r#"(pad "{n}" smd {shape} (at 0 0) (size 0.64 0.64) (layers "F.Cu") (net {net}){extra})"#
            )
        };
        let fp = |r: &str, pads: &[String]| {
            format!(
                r#"(footprint "x" (layer "F.Cu") (at 0 0) (property "Reference" "{r}" (at 0 0) (layer "F.SilkS")) {})"#,
                pads.join(" ")
            )
        };
        // Two zones alike on A, and one on B
        let zone_a = r#"(zone (net 1) (net_name "A") (layer "F.Cu") (connect_pads (clearance 0.1))
                  (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5))
                  (polygon (pts (xy 0 0) (xy 9 0) (xy 9 9))))"#;
        let src = format!(
            r#"(kicad_pcb (version 20240108) (layers (0 "F.Cu" signal) (31 "B.Cu" signal))
                (net 0 "") (net 1 "A") (net 2 "B")
                {} {} {} {}
                {zone_a} {zone_a}
                (zone (net 2) (net_name "B") (layer "F.Cu") (connect_pads (clearance 0.1))
                  (fill yes (thermal_gap 0.5) (thermal_bridge_width 0.5))
                  (polygon (pts (xy 0 0) (xy 9 0) (xy 9 9)))))"#,
            // every pad of U1 on A is round: the part is named whole
            fp(
                "U1",
                &[
                    pad("1", "circle", "1 \"A\"", ""),
                    pad("2", "rect", "2 \"B\"", "")
                ]
            ),
            // U2 mixes them, and its pad 3 asks for 90 degrees
            fp(
                "U2",
                &[
                    pad("1", "circle", "1 \"A\"", ""),
                    pad("2", "rect", "1 \"A\"", ""),
                    pad("3", "circle", "1 \"A\"", " (thermal_bridge_angle 90)"),
                    pad("4", "rect", "1 \"A\"", " (thermal_bridge_angle 45)"),
                ]
            ),
            // nothing round on A
            fp("U3", &[pad("1", "roundrect", "1 \"A\"", "")]),
            fp("U4", &[pad("1", "circle", "2 \"B\"", "")]),
        );
        let b = crate::kicad::read(&src).unwrap();
        let mut doc = Doc::default();
        let polys: Vec<Vec<String>> = (0..3).map(|i| vec![format!("Polygon {i}")]).collect();
        write(&mut doc, &b, None, &polys);
        let r = rules(&doc);
        let get = |name: &str| {
            r.iter()
                .find(|(_, kv)| kv["NAME"] == name)
                .map(|(_, kv)| kv.clone())
                .unwrap_or_else(|| panic!("{name}"))
        };
        let prio = |kv: &std::collections::HashMap<String, String>| {
            kv["PRIORITY"].parse::<usize>().unwrap()
        };
        // A's two polygons share one rule: their zones list the same pads
        let diag = get("PolygonConnect_Relief_0.5mm_0.5mm_45");
        assert_eq!(
            diag["SCOPE1EXPRESSION"],
            "IsPad And (InComponent('U1') Or (Name = 'U2-1') Or (Name = 'U2-4'))"
        );
        assert_eq!(
            diag["SCOPE2EXPRESSION"],
            "IsPolygon And ((Name = 'Polygon 0') Or (Name = 'Polygon 1'))"
        );
        assert_eq!(diag["POLYGONRELIEFANGLE"], "45 Angle");
        assert_eq!(diag["RELIEFCONDUCTORWIDTH"], "19.685mil");
        // B's pads differ: a rule of its own
        let diag_b = get("PolygonConnect_Relief_0.5mm_0.5mm_45_2");
        assert_eq!(
            (
                diag_b["SCOPE1EXPRESSION"].as_str(),
                diag_b["SCOPE2EXPRESSION"].as_str()
            ),
            (
                "IsPad And (InComponent('U4'))",
                "IsPolygon And (Name = 'Polygon 2')"
            )
        );
        // The zones' own style, the same for all three, after them
        let zone = get("PolygonConnect_Relief_0.5mm_0.5mm");
        assert_eq!(zone["POLYGONRELIEFANGLE"], "90 Angle");
        assert_eq!(zone["SCOPE2EXPRESSION"], "IsPolygon");
        assert!(prio(&diag) < prio(&zone) && prio(&diag_b) < prio(&zone));
    }

    /// The annular ring of vias and plated pads only; dangling copper checked only where KiCad
    /// calls it an error
    #[test]
    fn annular_ring_and_antennae_as_kicad_checks_them() {
        let p = crate::project::parse(
            r#"{"board": {"design_settings": {"rules": {"min_via_annular_width": 0.1},
                 "rule_severities": {"via_dangling": "error", "track_dangling": "warning"}}}}"#,
        )
        .unwrap();
        let mut doc = Doc::default();
        write(&mut doc, &Board::default(), Some(&p), &[]);
        let r = rules(&doc);
        let get = |name: &str| {
            r.iter()
                .find(|(_, kv)| kv["NAME"] == name)
                .unwrap()
                .1
                .clone()
        };
        assert_eq!(
            get("MinimumAnnularRing")["SCOPE1EXPRESSION"],
            "IsVia Or (IsPad And (PadIsPlated = 'True'))"
        );
        let (vias, tracks) = (get("NetAntennae_Vias"), get("NetAntennae"));
        assert_eq!(
            (vias["ENABLED"].as_str(), vias["SCOPE1EXPRESSION"].as_str()),
            ("TRUE", "IsVia")
        );
        assert_eq!(
            (
                tracks["ENABLED"].as_str(),
                tracks["SCOPE1EXPRESSION"].as_str()
            ),
            ("FALSE", "IsTrack Or IsArc")
        );
        // each key once: Altium reads the first
        let d = String::from_utf8_lossy(&doc.storages["Rules6"].data).into_owned();
        let rule = d.split("NAME=NetAntennae|").nth(1).unwrap();
        assert_eq!(
            rule.split('\0').next().unwrap().matches("ENABLED=").count(),
            1
        );
    }

    /// A pad's own clearance, then its footprint's, ahead of the net classes
    #[test]
    fn local_clearances_over_the_classes() {
        let b = crate::kicad::read(
            r#"(kicad_pcb (version 20240108) (layers (0 "F.Cu" signal) (31 "B.Cu" signal))
                (net 0 "") (net 1 "VCC")
                (footprint "x" (layer "F.Cu") (at 0 0)
                  (property "Reference" "JP1" (at 0 0) (layer "F.SilkS"))
                  (clearance 0.25)
                  (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu") (net 1 "VCC") (clearance 0.4))
                  (pad "2" smd rect (at 2 0) (size 1 1) (layers "F.Cu") (net 1 "VCC"))))"#,
        )
        .unwrap();
        let p = crate::project::parse(
            r#"{"net_settings": {"classes": [{"name": "Default", "clearance": 0.2},
                                             {"name": "POWER", "clearance": 0.28}],
                                 "netclass_patterns": [{"netclass": "POWER", "pattern": "VCC"}]}}"#,
        )
        .unwrap();
        let mut doc = Doc::default();
        write(&mut doc, &b, Some(&p), &[]);
        let r = rules(&doc);
        let order: Vec<(String, String)> = r
            .iter()
            .filter(|(id, _)| *id == kind::CLEARANCE.0)
            .map(|(_, kv)| (kv["SCOPE1EXPRESSION"].clone(), kv["PRIORITY"].clone()))
            .collect();
        let s = |a: &str, p: &str| (a.to_string(), p.to_string());
        assert_eq!(
            order,
            vec![
                s("(Name = 'JP1-1')", "1"),
                s("InComponent('JP1')", "2"),
                s("InNetClass('POWER')", "3"),
                s("All", "4"),
            ]
        );
    }
}
