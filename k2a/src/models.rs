//! 3D models: each STEP file embedded once in the PcbDoc (Models storage, zlib), and a component
//! body per footprint model saying where it sits (ComponentBodies6).

use crate::altium::{mil, Buf, Doc, Props};
use crate::convert::Report;
use crate::kicad::{rotate, Board, Footprint, Model, Nm, Pt};
use crate::pathvars::{is_library_var, PathVars};
use base64::Engine;
use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

/// Where KiCad installs its 3D models, when no ${KICADn_3DMODEL_DIR} says otherwise
fn default_dirs() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = Vec::new();
    for n in (6..=10).rev() {
        if let Some(d) = std::env::var_os(format!("KICAD{n}_3DMODEL_DIR")) {
            v.push(d.into());
        }
    }
    if let Some(d) = std::env::var_os("KISYS3DMOD") {
        v.push(d.into());
    }
    for d in [
        "/usr/share/kicad/3dmodels",
        "/usr/local/share/kicad/3dmodels",
        "/Applications/KiCad/KiCad.app/Contents/SharedSupport/3dmodels",
    ] {
        v.push(d.into());
    }
    if let Some(home) = std::env::var_os("HOME") {
        for n in (6..=10).rev() {
            v.push(Path::new(&home).join(format!(".local/share/kicad/{n}.0/3dmodels")));
        }
    }
    for n in (6..=10).rev() {
        v.push(format!("C:\\Program Files\\KiCad\\{n}.0\\share\\kicad\\3dmodels").into());
    }
    v
}

/// The candidates for a model path: ${VARIABLES} expanded, and STEP in place of VRML
fn candidates(path: &str, board_dir: &Path, vars: &PathVars) -> Vec<PathBuf> {
    let mut bases: Vec<PathBuf> = Vec::new();
    if let Ok(p) = vars.expand(path) {
        // Relative to the board; an absolute path stays as it is
        bases.push(board_dir.join(p));
    }
    // Under a variable: also in KiCad's 3D library, wherever it is
    if let Some((var, tail)) = path.strip_prefix("${").and_then(|r| r.split_once('}')) {
        let tail = tail.trim_start_matches(['/', '\\']);
        if var != "KIPRJMOD" {
            let settings = if is_library_var(var) {
                vars.library_dirs()
            } else {
                Vec::new()
            };
            for d in settings.into_iter().chain(default_dirs()) {
                bases.push(d.join(tail));
            }
        }
    }
    let mut out = Vec::new();
    for p in bases {
        // Altium takes STEP only: a .wrl's STEP twin, which KiCad's libraries ship
        for ext in ["step", "stp", "STEP", "STP"] {
            out.push(p.with_extension(ext));
        }
        out.push(p);
    }
    out
}

/// Why a model was left out
#[derive(Debug, PartialEq)]
enum Missing {
    /// Its path has variables nothing defines: (them, the path)
    Unset(Vec<String>, String),
    /// No file in KiCad's 3D library, which may not be installed here
    Library(String),
    /// No file where its path points: (the path, as expanded)
    File(String, String),
    /// Embedded data that can't be read
    Bad(String),
}

/// The notes for the models left out: one per variable nothing defines, then KiCad's library,
/// then the rest
fn missing_notes(missing: &[Missing], vars: &PathVars) -> Vec<String> {
    let mut notes = Vec::new();
    let models = |n: usize| {
        if n == 1 {
            "3D model".to_string()
        } else {
            format!("{n} 3D models")
        }
    };
    let mut names: Vec<&str> = Vec::new();
    for m in missing {
        if let Missing::Unset(v, _) = m {
            for n in v {
                if !names.contains(&n.as_str()) {
                    names.push(n);
                }
            }
        }
    }
    let settings = match &vars.settings_file {
        Some(f) => format!("KiCad's path settings in {}", f.display()),
        None => "KiCad's path settings (no kicad_common.json found)".to_string(),
    };
    for name in names {
        let paths: Vec<&str> = missing
            .iter()
            .filter_map(|m| match m {
                Missing::Unset(v, p) if v.iter().any(|x| x == name) => Some(p.as_str()),
                _ => None,
            })
            .collect();
        notes.push(format!(
            "{} left out: the path variable ${{{name}}} is not defined (not in the environment, \
             the project's text variables or {settings}; KiCad: Preferences > Configure Paths); \
             {}{}",
            models(paths.len()),
            if paths.len() > 1 { "first: " } else { "" },
            paths[0]
        ));
    }
    let lib: Vec<&str> = missing
        .iter()
        .filter_map(|m| match m {
            Missing::Library(p) => Some(p.as_str()),
            _ => None,
        })
        .collect();
    match lib.len() {
        0 => {}
        1 => notes.push(format!(
            "3D model left out: no STEP file found for {} (is KiCad's 3D library installed? \
             KICADn_3DMODEL_DIR points to it)",
            lib[0]
        )),
        n => notes.push(format!(
            "{n} 3D models left out: no STEP file found for them (is KiCad's 3D library \
             installed? KICADn_3DMODEL_DIR points to it); first: no STEP file found for {}",
            lib[0]
        )),
    }
    let rest: Vec<String> = missing
        .iter()
        .filter_map(|m| match m {
            Missing::File(p, e) if p == e => Some(format!("no STEP file found for {p}")),
            Missing::File(p, e) => Some(format!("no STEP file found for {p} ({e})")),
            Missing::Bad(e) => Some(e.clone()),
            _ => None,
        })
        .collect();
    match rest.len() {
        0 => {}
        1 => notes.push(format!("3D model left out: {}", rest[0])),
        n => notes.push(format!(
            "{n} 3D models left out: no STEP file found for them; first: {}",
            rest[0]
        )),
    }
    notes
}

/// A model's STEP data, if it can be found
fn load(
    m: &Model,
    fp: &Footprint,
    b: &Board,
    board_dir: &Path,
    vars: &PathVars,
) -> Result<(String, Vec<u8>), Missing> {
    if let Some(name) = m.path.strip_prefix("kicad-embed://") {
        let bad = |e: String| Missing::Bad(format!("{name}: {e}"));
        let data = fp
            .embedded
            .get(name)
            .or_else(|| b.embedded.get(name))
            .ok_or(Missing::Bad(format!("embedded {name} has no data")))?;
        let z = base64::engine::general_purpose::STANDARD
            .decode(data)
            .map_err(|e| bad(e.to_string()))?;
        let mut out = Vec::new();
        ruzstd::decoding::StreamingDecoder::new(z.as_slice())
            .map_err(|e| bad(e.to_string()))?
            .read_to_end(&mut out)
            .map_err(|e| bad(e.to_string()))?;
        return Ok((name.to_string(), out));
    }
    for c in candidates(&m.path, board_dir, vars) {
        let is_step = matches!(
            c.extension()
                .and_then(|e| e.to_str())
                .map(|e| e.to_ascii_lowercase())
                .as_deref(),
            Some("step" | "stp")
        );
        if is_step && c.is_file() {
            let data =
                std::fs::read(&c).map_err(|e| Missing::Bad(format!("{}: {e}", c.display())))?;
            let name = c.file_name().unwrap().to_string_lossy().into_owned();
            return Ok((name, data));
        }
    }
    let path = m.path.clone();
    let var = path.strip_prefix("${").and_then(|r| r.split_once('}'));
    Err(match vars.expand(&path) {
        Err(unset) if !unset.iter().all(|v| is_library_var(v)) => Missing::Unset(
            unset.into_iter().filter(|v| !is_library_var(v)).collect(),
            path,
        ),
        _ if var.is_some_and(|(v, _)| is_library_var(v)) => Missing::Library(path),
        Err(_) => Missing::Library(path),
        Ok(e) => Missing::File(path, e),
    })
}

/// Altium's GUID form: {XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}, derived from the content
fn guid(data: &[u8]) -> String {
    let mut h: [u64; 2] = [0xcbf2_9ce4_8422_2325, 0x8422_2325_cbf2_9ce4];
    for (i, &b) in data.iter().enumerate() {
        let k = i & 1;
        h[k] ^= b as u64;
        h[k] = h[k].wrapping_mul(0x0100_0000_01b3);
    }
    let x = format!("{:016X}{:016X}", h[0], h[1]);
    format!(
        "{{{}-{}-{}-{}-{}}}",
        &x[0..8],
        &x[8..12],
        &x[12..16],
        &x[16..20],
        &x[20..32]
    )
}

fn crc32(data: &[u8]) -> u32 {
    let mut c = flate2::Crc::new();
    c.update(data);
    c.sum()
}

/// Altium's model checksum: the sum of every byte of the STEP file (as on disk, uncompressed)
/// times its position, plus 73. Altium checks it when it loads an embedded model and drops the
/// data of a model whose checksum is wrong; saving the board then dies on that model (access
/// violation in Altium.PCB.DataModel.dll, #36). The model record has it signed, the body
/// unsigned, as Altium writes them
pub(crate) fn checksum(data: &[u8]) -> u32 {
    data.iter().enumerate().fold(73u32, |s, (i, &b)| {
        s.wrapping_add((i as u32).wrapping_mul(b as u32))
    })
}

/// The footprint's extent for the body's outline: its courtyard, else its pads
fn outline(fp: &Footprint) -> Vec<Pt> {
    let mut pts: Vec<Pt> = fp
        .drawings
        .iter()
        .filter(|d| d.layer.ends_with("CrtYd"))
        .flat_map(|d| match &d.shape {
            crate::kicad::Shape::Line { a, b } | crate::kicad::Shape::Rect { a, b } => vec![*a, *b],
            crate::kicad::Shape::Poly(p) => p.clone(),
            crate::kicad::Shape::Arc { start, mid, end } => vec![*start, *mid, *end],
            crate::kicad::Shape::Circle { center, radius } => {
                vec![
                    Pt::new(center.x - radius, center.y - radius),
                    Pt::new(center.x + radius, center.y + radius),
                ]
            }
        })
        .collect();
    if pts.is_empty() {
        for p in &fp.pads {
            let r = p.size.x.max(p.size.y) / 2;
            pts.push(Pt::new(p.at.x - r, p.at.y - r));
            pts.push(Pt::new(p.at.x + r, p.at.y + r));
        }
    }
    if pts.is_empty() {
        let a = fp.place.at;
        pts = vec![
            Pt::new(a.x - 500_000, a.y - 500_000),
            Pt::new(a.x + 500_000, a.y + 500_000),
        ];
    }
    let (x0, x1) = (
        pts.iter().map(|p| p.x).min().unwrap(),
        pts.iter().map(|p| p.x).max().unwrap(),
    );
    let (y0, y1) = (
        pts.iter().map(|p| p.y).min().unwrap(),
        pts.iter().map(|p| p.y).max().unwrap(),
    );
    vec![
        Pt::new(x0, y0),
        Pt::new(x1, y0),
        Pt::new(x1, y1),
        Pt::new(x0, y1),
    ]
}

/// Mechanical layers the bodies go on, with Altium's 3D body kinds
pub const BODY_TOP: u16 = 57;
pub const BODY_BOTTOM: u16 = 58;

pub fn write(doc: &mut Doc, b: &Board, board_dir: &Path, vars: &PathVars, report: &mut Report) {
    // Each STEP file once, by content
    let mut index: HashMap<u32, (String, String)> = HashMap::new();
    let mut missing = Vec::new();
    for (ci, fp) in b.footprints.iter().enumerate() {
        for m in fp.models.iter().filter(|m| !m.hide) {
            let (name, data) = match load(m, fp, b, board_dir, vars) {
                Ok(x) => x,
                Err(e) => {
                    if !missing.contains(&e) {
                        missing.push(e);
                    }
                    continue;
                }
            };
            if m.scale.iter().any(|s| (s - 1.0).abs() > 1e-9) {
                report.warnings.push(format!(
                    "{}: 3D model scaled in KiCad; Altium has no scale, written at 1:1",
                    fp.reference
                ));
            }
            let crc = crc32(&data);
            let sum = checksum(&data);
            let (id, name) = match index.get(&crc) {
                Some(x) => x.clone(),
                None => {
                    let id = guid(&data);
                    let n = doc.storage("Models").count;
                    let mut z =
                        flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
                    z.write_all(&data).unwrap();
                    doc.streams
                        .insert(format!("Models/{n}"), z.finish().unwrap());
                    let mut p = Props::new();
                    p.bool("EMBED", true)
                        .set("MODELSOURCE", "Undefined")
                        .set("ID", id.as_str());
                    p.set("ROTX", "0.000")
                        .set("ROTY", "0.000")
                        .set("ROTZ", "0.000")
                        .set("DZ", "0");
                    p.num("CHECKSUM", sum as i32).set("NAME", name.as_str());
                    doc.storage("Models").push(&p.encode());
                    index.insert(crc, (id.clone(), name.clone()));
                    (id, name)
                }
            };
            body(doc, fp, ci as u16, m, &id, &name, sum, b.thickness);
        }
    }
    report.warnings.extend(missing_notes(&missing, vars));
}

/// The component body: the inverse of how KiCad's importer places an Altium body
#[allow(clippy::too_many_arguments)]
fn body(
    doc: &mut Doc,
    fp: &Footprint,
    comp: u16,
    m: &Model,
    id: &str,
    name: &str,
    sum: u32,
    thickness: Nm,
) {
    let theta = fp.place.rot;
    let mm = |v: f64| (v * 1e6).round() as Nm;
    // KiCad's offset is in the footprint's frame, y up; the importer turns it by the footprint's
    // orientation (negated for the back) after flipping y
    let (ox, oy) = (mm(m.offset[0]), mm(m.offset[1]));
    let (pos, rz) = if fp.back {
        let d = rotate(Pt::new(ox, oy), theta);
        (
            Pt::new(fp.place.at.x + d.x, fp.place.at.y + d.y),
            -theta - m.rotate[2],
        )
    } else {
        let d = rotate(Pt::new(ox, oy), -theta);
        (
            Pt::new(fp.place.at.x + d.x, fp.place.at.y - d.y),
            theta - m.rotate[2],
        )
    };
    let norm = |a: f64| {
        let a = a.rem_euclid(360.0);
        format!(
            "{:.3}",
            if a.abs() < 5e-4 || (360.0 - a) < 5e-4 {
                0.0
            } else {
                a
            }
        )
    };
    let layer = if fp.back { BODY_BOTTOM } else { BODY_TOP };
    let mut p = Props::new();
    p.set("V7_LAYER", format!("MECHANICAL{layer}"))
        .set("NAME", " ")
        .num("KIND", 0)
        .num("SUBPOLYINDEX", -1);
    p.num("UNIONINDEX", 0)
        .set("ARCRESOLUTION", "0.5mil")
        .bool("ISSHAPEBASED", false);
    p.set("CAVITYHEIGHT", "0mil")
        .set("STANDOFFHEIGHT", mil(0))
        .set("OVERALLHEIGHT", mil(thickness.max(1_000_000)));
    p.num("BODYPROJECTION", fp.back as u8)
        .set("BODYCOLOR3D", "8421504");
    p.set("BODYOPACITY3D", format!("{:.3}", m.opacity));
    p.set("MODELID", id)
        .num("MODEL.CHECKSUM", sum)
        .bool("MODEL.EMBED", true)
        .set("MODEL.NAME", name);
    p.set("MODEL.2D.X", mil(pos.x))
        .set("MODEL.2D.Y", mil(crate::convert::Y_FLIP - pos.y));
    p.set("MODEL.2D.ROTATION", "0.000");
    p.set("MODEL.3D.ROTX", norm(-m.rotate[0]))
        .set("MODEL.3D.ROTY", norm(-m.rotate[1]))
        .set("MODEL.3D.ROTZ", norm(rz));
    p.set("MODEL.3D.DZ", mil(mm(m.offset[2])))
        .num("MODEL.MODELTYPE", 1)
        .set("MODEL.MODELSOURCE", "Undefined");

    let l = crate::convert::mech_layer(layer);
    let mut s = Buf::default();
    s.u8(l.v6).u8(0x0c).u8(0).u16(0xffff).u16(0xffff).u16(comp);
    s.bytes(&[0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0, 0]);
    s.bytes(&p.encode());
    let o = outline(fp);
    s.u32(o.len() as u32);
    for q in &o {
        let (x, y) = crate::convert::coords(*q);
        s.f64(x as f64).f64(y as f64);
    }
    let mut r = Buf::default();
    r.u8(12).block(&s.0);
    doc.storage("ComponentBodies6").push(&r.0);
}

#[test]
fn checksum_is_altiums() {
    // 73 + 0*'A' + 1*'B' + 2*'\r' + 3*'\n'
    assert_eq!(checksum(b"AB\r\n"), 73 + 66 + 2 * 13 + 3 * 10);
    // Wraps past 2^32
    let big = vec![0xffu8; 200_000];
    let expect = (0..200_000u64).map(|i| i * 255).sum::<u64>() + 73;
    assert_eq!(checksum(&big), (expect % (1u64 << 32)) as u32);
}

/// Every body's model has a record with its STEP data and Altium's checksum of that data, on the
/// record (signed) and on the body (unsigned): Altium drops the data of a model whose checksum is
/// wrong, and saving the board then crashed (#36)
#[test]
fn every_body_finds_its_model_with_altiums_checksum() {
    use std::io::Read;
    let dir = std::env::temp_dir().join(format!("k2a-models-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let step = b"ISO-10303-21;\r\nHEADER;\r\nENDSEC;\r\nEND-ISO-10303-21;\r\n".repeat(50);
    std::fs::write(dir.join("m.step"), &step).unwrap();
    let fp = |r: &str, at: &str, rot: &str, z: &str| {
        format!(
            r#"(footprint "L:F" (layer "F.Cu") (at {at})
                 (property "Reference" "{r}" (at 0 0) (layer "F.SilkS"))
                 (pad "1" smd rect (at 0 0) (size 1 1) (layers "F.Cu"))
                 (model "${{KIPRJMOD}}/m.step" (offset (xyz 0 0 {z})) (scale (xyz 1 1 1))
                   (rotate (xyz 0 0 {rot}))))"#
        )
    };
    let text = format!(
        r#"(kicad_pcb (version 20240108) (layers (0 "F.Cu" signal) (31 "B.Cu" signal))
             (net 0 "") {} {})"#,
        fp("U1", "10 10", "0", "0"),
        fp("U2", "30 10 90", "0", "0.24"),
    );
    let b = crate::kicad::read(&text).unwrap();
    let (doc, _) = crate::convert::convert(&b, None, &dir);
    let _ = std::fs::remove_dir_all(&dir);

    let props = |r: &[u8]| -> HashMap<String, String> {
        String::from_utf8_lossy(r)
            .split(['|', '\0'])
            .filter_map(|kv| kv.split_once('='))
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect()
    };
    let d = &doc.storages["Models"].data;
    let (mut records, mut i) = (Vec::new(), 0);
    while i < d.len() {
        let n = u32::from_le_bytes(d[i..i + 4].try_into().unwrap()) as usize;
        records.push(props(&d[i + 4..i + 4 + n]));
        i += 4 + n;
    }
    assert_eq!(records.len(), 1);
    let want = checksum(&step);
    for (n, m) in records.iter().enumerate() {
        let z = &doc.streams[&format!("Models/{n}")];
        let mut data = Vec::new();
        flate2::read::ZlibDecoder::new(z.as_slice())
            .read_to_end(&mut data)
            .unwrap();
        assert_eq!(data, step, "Models/{n} holds the STEP file");
        assert_eq!(m["CHECKSUM"], (checksum(&data) as i32).to_string());
    }
    let d = &doc.storages["ComponentBodies6"].data;
    let (mut bodies, mut i) = (Vec::new(), 0);
    while i < d.len() {
        let n = u32::from_le_bytes(d[i + 1..i + 5].try_into().unwrap()) as usize;
        bodies.push(props(&d[i + 5..i + 5 + n]));
        i += 5 + n;
    }
    assert_eq!(bodies.len(), 2);
    for body in &bodies {
        assert!(records.iter().any(|m| m["ID"] == body["MODELID"]));
        assert_eq!(body["MODEL.CHECKSUM"], want.to_string());
    }
}
