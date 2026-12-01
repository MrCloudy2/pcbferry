use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

const USAGE: &str = "usage: kicad2altium PROJECT.kicad_pro [OUT_DIR]
       kicad2altium [--check] BOARD.kicad_pcb [OUT.PcbDoc]
       kicad2altium [--check] SHEET.kicad_sch [OUT.SchDoc]

A project becomes an Altium project: its board, every sheet, and a .PrjPcb holding them
(OUT_DIR defaults to NAME-altium next to the project).

Writes the board as an Altium Designer PCB (binary PcbDoc), or the schematic sheet as an
Altium schematic (binary SchDoc). Without OUT, next to the input.

  --check   read the result back with KiCad's Altium importer (kicad-cli, or $KICAD_CLI)
            and compare: a board object by object, a schematic by its netlist";

fn main() -> ExitCode {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        eprintln!("{USAGE}");
        return if args.is_empty() {
            ExitCode::from(2)
        } else {
            ExitCode::SUCCESS
        };
    }
    let check = args.iter().any(|a| a == "--check");
    args.retain(|a| a != "--check");
    let input = PathBuf::from(&args[0]);
    if input.extension().is_some_and(|e| e == "kicad_pro") {
        let out = args.get(1).map(PathBuf::from).unwrap_or_else(|| {
            let stem = input.file_stem().unwrap_or_default().to_string_lossy();
            input.with_file_name(format!("{stem}-altium"))
        });
        return match pcbferry_k2a::convert_project(&input, &out) {
            Ok(r) => {
                if let Some((p, b)) = &r.board {
                    println!(
                        "board -> {}: {} objects",
                        p.display(),
                        b.counts.iter().map(|(_, n)| n).sum::<usize>()
                    );
                    for w in &b.warnings {
                        println!("  note: {w}");
                    }
                }
                if let Some(s) = &r.schematic {
                    let comps: usize = s.sheets.iter().map(|(_, r)| r.components).sum();
                    println!("schematic -> {} sheets, {comps} components", s.sheets.len());
                    for w in s.sheets.iter().flat_map(|(_, r)| &r.warnings) {
                        println!("  note: {w}");
                    }
                }
                println!("project: {}", r.project.display());
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("kicad2altium: {e}");
                ExitCode::FAILURE
            }
        };
    }
    if input.extension().is_some_and(|e| e == "kicad_sch") {
        return schematic(&input, args.get(1).map(PathBuf::from), check);
    }
    let output = args
        .get(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| input.with_extension("PcbDoc"));
    let report = match pcbferry_k2a::convert_file(&input, &output) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("kicad2altium: {}: {e}", input.display());
            return ExitCode::FAILURE;
        }
    };
    let counts: Vec<String> = report
        .counts
        .iter()
        .map(|(k, n)| format!("{n} {}", k.trim_end_matches('6').to_lowercase()))
        .collect();
    println!(
        "{} -> {}: {}",
        input.display(),
        output.display(),
        counts.join(", ")
    );
    for w in &report.warnings {
        println!("  note: {w}");
    }
    if check {
        return match run_check(&input, &output) {
            Ok(true) => ExitCode::SUCCESS,
            Ok(false) => ExitCode::from(1),
            Err(e) => {
                eprintln!("kicad2altium: check: {e}");
                ExitCode::FAILURE
            }
        };
    }
    ExitCode::SUCCESS
}

fn run_check(input: &Path, doc: &Path) -> Result<bool, Box<dyn std::error::Error>> {
    let cli = kicad_cli();
    let dir = std::env::temp_dir().join(format!("kicad2altium-check-{}", std::process::id()));
    std::fs::create_dir_all(&dir)?;
    let back = dir.join("back.kicad_pcb");
    let out = Command::new(&cli)
        .args(["pcb", "import", "--format", "altium"])
        .arg(std::path::absolute(doc)?)
        .arg("-o")
        .arg(&back)
        .current_dir(&dir)
        .output()
        .map_err(|e| format!("{}: {e}", cli.display()))?;
    if !out.status.success() || !back.exists() {
        return Err(format!(
            "KiCad could not read the PcbDoc: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        )
        .into());
    }
    let mut orig = pcbferry_k2a::kicad::read(&std::fs::read_to_string(input)?)?;
    // Net names as written for Altium (a backslash as '/'; the conversion notes them)
    for n in orig.nets.iter_mut() {
        *n = pcbferry_k2a::altium::net_name(n);
    }
    let got = pcbferry_k2a::kicad::read(&std::fs::read_to_string(&back)?)?;
    let c = pcbferry_k2a::compare::compare(&orig, &got);
    let _ = std::fs::remove_dir_all(&dir);
    println!("check: {}", c.summary());
    for cat in &c.categories {
        for e in &cat.examples {
            println!("  {}: {e}", cat.name);
        }
    }
    Ok(c.categories.iter().all(|c| c.ok()))
}

fn kicad_cli() -> PathBuf {
    std::env::var_os("KICAD_CLI")
        .map(PathBuf::from)
        .unwrap_or_else(|| "kicad-cli".into())
}

fn schematic(input: &Path, output: Option<PathBuf>, check: bool) -> ExitCode {
    let output = output.unwrap_or_else(|| input.with_extension("SchDoc"));
    let report = match pcbferry_k2a::sch::convert_file(input, &output) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("kicad2altium: {}: {e}", input.display());
            return ExitCode::FAILURE;
        }
    };
    for (path, r) in &report.sheets {
        println!(
            "{} -> {}: {} components, {} power ports, {} wires, {} labels",
            input.display(),
            path.display(),
            r.components,
            r.power_ports,
            r.wires,
            r.labels
        );
        for w in &r.warnings {
            println!("  note: {w}");
        }
    }
    if let Some(p) = &report.project {
        println!("project: {}", p.display());
    }
    if !check {
        return ExitCode::SUCCESS;
    }
    match pcbferry_k2a::sch::check::roundtrip(&kicad_cli(), input, &output) {
        Ok(d) => {
            println!(
                "check: {} components, {} nets: {}",
                d.components,
                d.nets,
                if d.ok() {
                    "same".to_string()
                } else {
                    format!("{} differences", d.problems.len())
                }
            );
            for p in d.problems.iter().take(40) {
                println!("  {p}");
            }
            if d.ok() {
                ExitCode::SUCCESS
            } else {
                ExitCode::from(1)
            }
        }
        Err(e) => {
            eprintln!("kicad2altium: check: {e}");
            ExitCode::FAILURE
        }
    }
}
