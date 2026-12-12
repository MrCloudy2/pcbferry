//! Round trip: KiCad board -> our PcbDoc -> KiCad's own Altium importer -> compared with the
//! original. Needs a kicad-cli that can import Altium (pcbferry's engine or KiCad 10): set
//! KICAD_CLI. The boards come from KiCad's demos: set KICAD_DEMOS to that folder.

use pcbferry_k2a::{compare, kicad};
use std::path::{Path, PathBuf};
use std::process::Command;

fn kicad_cli() -> Option<PathBuf> {
    std::env::var_os("KICAD_CLI").map(PathBuf::from)
}

// KiCad creates project-local state even for DRC. Keep it out of tests/data.
fn fixture_drc(name: &str) -> Option<serde_json::Value> {
    fixture_drc_with(name, name, |board| board)
}

fn fixture_drc_with(
    name: &str,
    run: &str,
    edit: impl FnOnce(String) -> String,
) -> Option<serde_json::Value> {
    let cli = kicad_cli()?;
    let about = Command::new(&cli)
        .args(["version", "--format", "about"])
        .output()
        .unwrap();
    assert!(about.status.success(), "{about:?}");
    if !String::from_utf8_lossy(&about.stdout).contains("pcbferry") {
        eprintln!("skipped {name}: KICAD_CLI is not pcbferry's engine");
        return None;
    }
    let dir = std::env::temp_dir().join(format!("k2a-{}-{run}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("tests/data/{name}.kicad_pcb"));
    let board = edit(std::fs::read_to_string(src).unwrap());
    std::fs::write(dir.join("board.kicad_pcb"), board).unwrap();
    let out = Command::new(cli)
        .current_dir(&dir)
        .args([
            "pcb",
            "drc",
            "--all-track-errors",
            "--format",
            "json",
            "--severity-all",
            "-o",
            "drc.json",
            "board.kicad_pcb",
        ])
        .output()
        .unwrap();
    assert!(out.status.success(), "{out:?}");
    let report = serde_json::from_slice(&std::fs::read(dir.join("drc.json")).unwrap()).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    Some(report)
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

/// Copper that only touches connects, as in Altium (patch 0035): a via whose edge lies on a pad's
/// edge (PSM_REV_C's U801, #27), and a via 20 nm from a pad, the gap importing left on the
/// Inverter where Altium has a 2.5 nm overlap. Needs pcbferry's engine: stock KiCad 10.0.7
/// reports both unconnected.
#[test]
fn touching_copper_connects() {
    let Some(report) = fixture_drc("touching-copper") else {
        return;
    };

    let unconnected = report["unconnected_items"].as_array().unwrap();
    assert!(unconnected.is_empty(), "unconnected: {unconnected:#?}");
}

#[test]
fn gap_beyond_contact_tolerance_stays_open() {
    let Some(report) = fixture_drc_with("touching-copper", "gap-control", |board| {
        assert!(board.contains("115.90002"));
        board.replace("115.90002", "115.9002") // 200 nm, twice the tolerance
    }) else {
        return;
    };
    assert_eq!(report["unconnected_items"].as_array().unwrap().len(), 1);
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

/// 3D models under path variables (#38): `${VAR}` from the environment, else the project's text
/// variables, else the path variables in the KiCad settings of the version that saved the board
/// (kicad_common.json under KICAD_CONFIG_HOME/9.0; 8.0 and 10.0 point elsewhere). A model under
/// a variable nothing defines is left out with a note naming the variable. Runs kicad2altium
/// itself, so KICAD_CONFIG_HOME stays out of this process's environment.
#[test]
fn models_under_path_variables() {
    let data = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/path-var-models");
    let dir = std::env::temp_dir().join(format!("k2a-{}-path-var-models", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_kicad2altium"))
        .arg(data.join("board.kicad_pcb"))
        .arg(dir.join("board.PcbDoc"))
        .env("KICAD_CONFIG_HOME", data.join("kicad-config"))
        // Over the settings' (wrong) one
        .env("PCBFERRY_TEST_ENV_DIR", data.join("models"))
        .env_remove("PCBFERRY_TEST_SETTINGS_DIR")
        .env_remove("PCBFERRY_TEST_PROJECT_DIR")
        .env_remove("PCBFERRY_TEST_UNSET_DIR")
        .output()
        .expect("kicad2altium");
    let _ = std::fs::remove_dir_all(&dir);
    let stdout = String::from_utf8_lossy(&out.stdout);
    println!("{stdout}");
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    // M1 (settings, a .wrl's STEP twin), M2 (project), M3 (environment): three models, a body
    // each
    assert!(
        stdout.contains(" 3 models, 3 componentbodies"),
        "models not found"
    );
    let notes: Vec<&str> = stdout.lines().filter(|l| l.contains("left out")).collect();
    assert_eq!(notes.len(), 1, "{notes:#?}");
    assert!(
        notes[0].contains("${PCBFERRY_TEST_UNSET_DIR} is not defined")
            && notes[0].contains("${PCBFERRY_TEST_UNSET_DIR}/Part.3dshapes/d.step")
            && notes[0].contains("kicad-config/9.0/kicad_common.json")
            && !notes[0].contains("KiCad's 3D library"),
        "{}",
        notes[0]
    );
}

/// A custom pad whose anchor is 1 nm (#38): Altium holds 2.54 nm steps, so it comes back at
/// KiCad's smallest pad, 1 µm. The copper is the pad's shape, the same both ways: no difference.
#[test]
fn tiny_anchor_of_a_custom_pad() {
    let Some(cli) = kicad_cli() else {
        eprintln!("skipped: set KICAD_CLI");
        return;
    };
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/tiny-anchor-pad.kicad_pcb");
    let dir = std::env::temp_dir().join(format!("k2a-{}-tiny-anchor-pad", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let doc = dir.join("board.PcbDoc");
    pcbferry_k2a::convert_file(&src, &doc).expect("convert");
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
    let _ = std::fs::remove_dir_all(&dir);
    let c = compare::compare(&orig, &got);
    println!("{}", c.summary());
    let pads = c.get("pads");
    assert_eq!(pads.total, 2);
    assert!(pads.ok(), "{:?}", pads.examples);
    // It did come back at 1 µm
    let k1 = got.footprints.iter().find(|f| f.reference == "K1").unwrap();
    let p1 = k1.pads.iter().find(|p| p.number == "1").unwrap();
    assert_eq!((p1.size.x, p1.size.y), (1000, 1000));
}
