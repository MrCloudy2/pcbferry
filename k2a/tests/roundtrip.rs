//! Round trip: KiCad board -> our PcbDoc -> KiCad's own Altium importer -> compared with the
//! original. Needs a kicad-cli that can import Altium (pcbferry's engine or KiCad 10): set
//! KICAD_CLI. The boards come from KiCad's demos: set KICAD_DEMOS to that folder.

use pcbferry_k2a::{compare, kicad};
use std::path::{Path, PathBuf};
use std::process::Command;

fn kicad_cli() -> Option<PathBuf> {
    std::env::var_os("KICAD_CLI").map(PathBuf::from)
}

fn demo(rel: &str) -> Option<PathBuf> {
    let p = Path::new(&std::env::var_os("KICAD_DEMOS")?).join(rel);
    p.exists().then_some(p)
}

fn roundtrip(rel: &str) -> Option<compare::Comparison> {
    let (Some(cli), Some(src)) = (kicad_cli(), demo(rel)) else {
        eprintln!("skipped {rel}: set KICAD_CLI and KICAD_DEMOS");
        return None;
    };
    let dir = std::env::temp_dir().join(format!(
        "k2a-{}-{}",
        std::process::id(),
        rel.replace(['/', ' '], "_")
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let doc = dir.join("board.PcbDoc");
    let report = pcbferry_k2a::convert_file(&src, &doc).expect("convert");
    let back = dir.join("back.kicad_pcb");
    let out = Command::new(&cli)
        .args(["pcb", "import", "--format", "altium"])
        .arg(&doc)
        .arg("-o")
        .arg(&back)
        .current_dir(&dir)
        .output()
        .expect("kicad-cli");
    assert!(
        out.status.success() && back.exists(),
        "import failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let orig = kicad::read(&std::fs::read_to_string(&src).unwrap()).unwrap();
    let got = kicad::read(&std::fs::read_to_string(&back).unwrap()).unwrap();
    let c = compare::compare(&orig, &got);
    println!("{rel}: {}", c.summary());
    for w in &report.warnings {
        println!("  note: {w}");
    }
    for cat in &c.categories {
        for e in &cat.examples {
            println!("  {}: {e}", cat.name);
        }
    }
    let _ = std::fs::remove_dir_all(&dir);
    Some(c)
}

/// Copper must come back exactly: every pad, track, arc, via and zone fill
fn assert_copper(c: &compare::Comparison) {
    for name in [
        "nets",
        "footprints",
        "pads",
        "aperture pads",
        "tracks",
        "arcs",
        "vias",
        "zone fills",
        "keepouts",
        "outline",
        "texts",
        "3d models",
    ] {
        let cat = c.get(name);
        assert!(
            cat.ok(),
            "{name}: {} missing, {} extra: {:?}",
            cat.missing,
            cat.extra,
            cat.examples
        );
    }
}

#[test]
fn pic_programmer() {
    if let Some(c) = roundtrip("pic_programmer/pic_programmer.kicad_pcb") {
        assert_copper(&c);
    }
}

#[test]
fn video() {
    if let Some(c) = roundtrip("video/video.kicad_pcb") {
        assert_copper(&c);
    }
}

#[test]
fn stickhub() {
    if let Some(c) = roundtrip("stickhub/StickHub.kicad_pcb") {
        assert_copper(&c);
    }
}

#[test]
fn ecc83() {
    if let Some(c) = roundtrip("ecc83/ecc83-pp_v2.kicad_pcb") {
        assert_copper(&c);
    }
}

/// Every demo KiCad ships: copper must come back on all of them
#[test]
fn all_demos() {
    let Some(root) = std::env::var_os("KICAD_DEMOS").map(PathBuf::from) else {
        eprintln!("skipped: set KICAD_DEMOS");
        return;
    };
    if kicad_cli().is_none() {
        return;
    }
    let mut boards = Vec::new();
    let mut stack = vec![root.clone()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                stack.push(p);
            } else if p.extension().and_then(|x| x.to_str()) == Some("kicad_pcb") {
                boards.push(
                    p.strip_prefix(&root)
                        .unwrap()
                        .to_string_lossy()
                        .into_owned(),
                );
            }
        }
    }
    boards.sort();
    let mut failed = Vec::new();
    for b in &boards {
        let c = roundtrip(b).unwrap();
        let bad: Vec<&str> = [
            "nets",
            "footprints",
            "pads",
            "aperture pads",
            "tracks",
            "arcs",
            "vias",
            "zone fills",
            "keepouts",
            "outline",
            "texts",
            "3d models",
        ]
        .into_iter()
        .filter(|n| !c.get(n).ok())
        .collect();
        if !bad.is_empty() {
            failed.push(format!("{b}: {}", bad.join(", ")));
        }
    }
    assert!(
        failed.is_empty(),
        "{} of {} boards differ:\n{}",
        failed.len(),
        boards.len(),
        failed.join("\n")
    );
}

/// An arc that ends on the centre of a small rectangular pad connects to it (patch 0034): a
/// 0.4693 mm fan-out arc into a 0.45 x 0.40 mm pad, the shape of AFCK's 119 "unconnected" AC
/// coupling capacitors (#19). Needs pcbferry's engine: stock KiCad 10.0.7 reports it unconnected.
#[test]
fn arc_into_rectangular_pad_connects() {
    let Some(cli) = kicad_cli() else {
        eprintln!("skipped: set KICAD_CLI");
        return;
    };
    let about = Command::new(&cli)
        .args(["version", "--format", "about"])
        .output()
        .expect("kicad-cli");
    if !String::from_utf8_lossy(&about.stdout).contains("pcbferry") {
        eprintln!("skipped: KICAD_CLI is not pcbferry's engine");
        return;
    }
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/arc-into-rect-pad.kicad_pcb");
    let dir = std::env::temp_dir().join(format!("k2a-{}-arc-into-rect-pad", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let drc = dir.join("drc.json");
    let out = Command::new(&cli)
        .args(["pcb", "drc", "--format", "json", "--severity-all", "-o"])
        .arg(&drc)
        .arg(&src)
        .output()
        .expect("kicad-cli");
    assert!(
        out.status.success(),
        "pcb drc failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&drc).unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    // U2's round pad, the track, the arc and U1's rectangular pad are one net and one piece
    let unconnected = report["unconnected_items"].as_array().unwrap();
    assert!(unconnected.is_empty(), "unconnected: {unconnected:#?}");
}

/// Altium's copper without a net stays out of every net, as in Altium (patch 0030): a no-net
/// track between two GND pads and a no-net via between a top and a bottom GND pad connect
/// nothing, and KiCad's DRC reports where they touch the pads as shorts. Needs pcbferry's engine
/// (stock KiCad gives such copper the net of the pad it touches).
#[test]
fn no_net_copper_connects_nothing() {
    let Some(cli) = kicad_cli() else {
        eprintln!("skipped: set KICAD_CLI");
        return;
    };
    let about = Command::new(&cli)
        .args(["version", "--format", "about"])
        .output()
        .expect("kicad-cli");
    if !String::from_utf8_lossy(&about.stdout).contains("pcbferry") {
        eprintln!("skipped: KICAD_CLI is not pcbferry's engine");
        return;
    }
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/no-net-copper.kicad_pcb");
    let dir = std::env::temp_dir().join(format!("k2a-{}-no-net-copper", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let doc = dir.join("board.PcbDoc");
    pcbferry_k2a::convert_file(&src, &doc).expect("convert");
    let back = dir.join("back.kicad_pcb");
    let drc = dir.join("drc.json");
    for args in [
        vec!["pcb", "import", "--format", "altium", "--fill-zones"],
        vec!["pcb", "drc", "--format", "json", "--severity-all"],
    ] {
        let mut cmd = Command::new(&cli);
        cmd.args(&args).current_dir(&dir);
        if args[1] == "import" {
            cmd.arg(&doc).arg("-o").arg(&back);
        } else {
            cmd.arg("-o").arg(&drc).arg(&back);
        }
        let out = cmd.output().expect("kicad-cli");
        assert!(
            out.status.success(),
            "{args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let board = std::fs::read_to_string(&back).unwrap();
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&drc).unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    // The via stays free and without a net; the track stays a copper graphic without one
    assert!(board.contains("(free yes)"), "the no-net via isn't free");
    let unconnected = report["unconnected_items"].as_array().unwrap();
    // TP1, TP2, TP3 and TP4 (all GND) apart: three connections missing. With no-net copper
    // taking the pads' net, TP1-TP2 and TP3-TP4 join and one is missing.
    assert_eq!(unconnected.len(), 3, "unconnected: {unconnected:#?}");
    let violations: Vec<(String, String)> = report["violations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| (v["type"].as_str().unwrap_or("").to_string(), v.to_string()))
        .collect();
    // The track (a copper graphic, "Segment") touches TP1 and TP2: a short with no net
    assert!(
        violations.iter().any(|(t, v)| t == "shorting_items"
            && v.contains("Segment [<no net>]")
            && v.contains("[GND]")),
        "no short reported for the no-net track: {violations:#?}"
    );
    // The via sits wholly inside TP3 and TP4. KiCad's DRC reports a via inside a pad of
    // another net as a clearance violation, not a short, so either counts.
    assert!(
        violations
            .iter()
            .any(|(t, v)| (t == "shorting_items" || t == "clearance")
                && v.contains("Via [<no net>]")
                && v.contains("[GND]")),
        "no violation reported for the no-net via: {violations:#?}"
    );
}

/// Copper that Altium only conducts through needs no connection of its own (patch 0036): a
/// footprint region (an unnumbered custom pad) on pad 2's land but with pad 1's net is a short,
/// not an unconnected item, as Altium reports cyber60's S214 and S235 (#28). A region bridging two
/// pads of its own net still connects them, an isolated filled copper rectangle (an Altium fill)
/// needs no connection, and an isolated track, free pad (a footprint without a reference) and
/// component via (a pad with a hole and no number) still do. Needs pcbferry's engine: stock KiCad
/// 10.0.7 reports 5 unconnected items (the region and the rectangle besides those).
#[test]
fn region_pad_needs_no_connection() {
    let Some(cli) = kicad_cli() else {
        eprintln!("skipped: set KICAD_CLI");
        return;
    };
    let about = Command::new(&cli)
        .args(["version", "--format", "about"])
        .output()
        .expect("kicad-cli");
    if !String::from_utf8_lossy(&about.stdout).contains("pcbferry") {
        eprintln!("skipped: KICAD_CLI is not pcbferry's engine");
        return;
    }
    let src =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/region-pad-on-other-net.kicad_pcb");
    let dir = std::env::temp_dir().join(format!("k2a-{}-region-pad", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let drc = dir.join("drc.json");
    let out = Command::new(&cli)
        .args(["pcb", "drc", "--format", "json", "--severity-all", "-o"])
        .arg(&drc)
        .arg(&src)
        .output()
        .expect("kicad-cli");
    assert!(
        out.status.success(),
        "pcb drc failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let report: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&drc).unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    // R1's pads connect through their region; the track, the free pad and J1's via are left
    // unconnected from them, the rectangle and SW1's region are not asked to connect
    let unconnected = report["unconnected_items"].as_array().unwrap();
    assert_eq!(unconnected.len(), 3, "unconnected: {unconnected:#?}");
    let all = serde_json::Value::Array(unconnected.clone()).to_string();
    assert!(
        !all.contains("Rectangle") && !all.contains("[ROW1]"),
        "unconnected: {unconnected:#?}"
    );
    for item in ["Track [GND]", "Pad [GND] of  on", "PTH pad [GND] of J1"] {
        assert!(all.contains(item), "{item} not unconnected: {unconnected:#?}");
    }
    // SW1's region (ROW1) on pad 2 (COL) is a short
    let shorted = report["violations"].as_array().unwrap().iter().any(|v| {
        let s = v.to_string();
        v["type"] == "shorting_items"
            && s.contains("Pad 2 [COL] of SW1")
            && s.contains("Pad [ROW1] of SW1")
    });
    assert!(shorted, "no short between SW1's region and pad 2");
}
