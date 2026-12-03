//! pcbferry on the command line: Altium -> KiCad (the same flags as the pcbferry script) and
//! KiCad -> Altium.

use pcbferry_core::run::Level;
use pcbferry_core::{a2k, altium, engine, k2a, update};
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Mutex;

const USAGE: &str = "\
usage: pcbferry [options] INPUT OUTPUT_DIR

Altium -> KiCad: INPUT is a .PrjPcb, .SchDoc or .PcbDoc; OUTPUT_DIR is created (it must be
empty unless --force) and gets NAME.kicad_pro and the rest of a KiCad project.
KiCad -> Altium: INPUT is a .kicad_pro, .kicad_pcb or .kicad_sch; OUTPUT_DIR (default
NAME-altium next to it) gets the PcbDoc, SchDocs and a .PrjPcb.

options:
  --name NAME              KiCad project name (default: the input's file name)
  --board PCBDOC           PcbDoc to use when a project lists several (default: the first)
  --check                  afterwards, check the result (Altium -> KiCad: netlist, ERC, DRC,
                           counted at the end; KiCad -> Altium: read it back with KiCad's
                           importer and compare)
  --force                  write into a non-empty output folder
  --remove-unused-lands    drop pad and via lands on inner layers where nothing connects
  --no-custom-rules        don't write the board's scoped Altium rules to NAME.kicad_dru
  --fill-zones             fill the zones the import leaves unfilled
  --footprint-slash CHAR   replace '/' in footprint names with CHAR
  -v, --verbose            also show the kicad-cli commands pcbferry runs and their output
                           (a step that fails always shows them)
  --install-engine         print the converter engine in use, downloading it first if there
                           is none (a cargo-built pcbferry), and exit
  --check-update           say whether a newer pcbferry has been released, and exit
  --custom-rules PCBDOC    print the custom rules pcbferry writes for a board, then what
                           happened to each Altium rule, and exit
  --version

The converter engine (pcbferry's patched kicad-cli) comes with the app, in the engine folder
next to pcbferry; without one it is downloaded on first use. KICAD_CLI points at another
kicad-cli, PCBFERRY_ENGINE_DIR at another unpacked engine.";

/// Shown after a mistake on the command line, instead of all of USAGE
const SEE_HELP: &str = "usage: pcbferry [options] INPUT OUTPUT_DIR (pcbferry --help says more)";

/// The terminal log. Quiet (the default) shows pcbferry's own lines; the kicad-cli command
/// and output of the step that is running are kept, and shown only if it fails.
struct Terminal {
    verbose: bool,
    step: Mutex<Vec<String>>,
}

impl Terminal {
    fn line(&self, level: Level, line: String) {
        // Locked while printing, so a failed step's lines stay together
        let mut step = self.step.lock().unwrap_or_else(|e| e.into_inner());
        for l in shown(self.verbose, &mut step, level, line) {
            eprintln!("{l}");
        }
    }
}

/// What to print for a log line; `step` keeps the running step's command and output
fn shown(verbose: bool, step: &mut Vec<String>, level: Level, line: String) -> Vec<String> {
    if verbose {
        return vec![line];
    }
    match level {
        Level::Detail => {
            if line.starts_with("$ ") {
                step.clear();
            }
            step.push(line);
            Vec::new()
        }
        Level::Info => {
            step.clear();
            vec![line]
        }
        Level::Failure => {
            let mut lines = std::mem::take(step);
            lines.push(line);
            lines
        }
    }
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut opts = a2k::Options::default();
    let mut paths: Vec<PathBuf> = Vec::new();
    let mut install_only = false;
    let mut verbose = false;
    while let Some(a) = args.next() {
        let mut value = |name: &str| args.next().ok_or_else(|| format!("{name} needs a value"));
        let r: Result<(), String> = match a.as_str() {
            "-h" | "--help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "--version" => {
                println!("pcbferry {}", engine::VERSION);
                return ExitCode::SUCCESS;
            }
            "--name" => value("--name").map(|v| opts.name = Some(v)),
            "--board" => value("--board").map(|v| opts.board = Some(v.into())),
            "--check" => {
                opts.check = true;
                Ok(())
            }
            "-v" | "--verbose" => {
                verbose = true;
                Ok(())
            }
            "--force" => {
                opts.force = true;
                Ok(())
            }
            "--remove-unused-lands" => {
                opts.remove_unused_lands = true;
                Ok(())
            }
            "--no-custom-rules" => {
                opts.no_custom_rules = true;
                Ok(())
            }
            "--fill-zones" => {
                opts.fill_zones = true;
                Ok(())
            }
            "--footprint-slash" => {
                value("--footprint-slash").map(|v| opts.footprint_slash = Some(v))
            }
            "--check-update" => return check_update(),
            "--install-engine" => {
                install_only = true;
                Ok(())
            }
            "--custom-rules" => match value("--custom-rules") {
                Ok(board) => return custom_rules(board.as_ref()),
                Err(e) => Err(e),
            },
            s if s.starts_with('-') && s.len() > 1 => Err(format!("unknown option {s}")),
            s if paths.len() == 2 => Err(format!(
                "unexpected argument {s:?}: pcbferry takes one INPUT and one OUTPUT_DIR \
                 (quote paths with spaces)"
            )),
            s => {
                paths.push(s.into());
                Ok(())
            }
        };
        if let Err(e) = r {
            eprintln!("pcbferry: {e}\n{SEE_HELP}");
            return ExitCode::from(2);
        }
    }
    let terminal = Terminal {
        verbose,
        step: Mutex::new(Vec::new()),
    };
    let log = |level: Level, line: String| terminal.line(level, line);
    if install_only {
        return match get_engine(&log) {
            Some(e) => {
                println!("{}", e.cli.display());
                ExitCode::SUCCESS
            }
            None => ExitCode::FAILURE,
        };
    }
    let Some(input) = paths.first().cloned() else {
        eprintln!("{USAGE}");
        return ExitCode::from(2);
    };
    if input.as_os_str().is_empty() {
        eprintln!("pcbferry: error: the INPUT path is empty");
        return ExitCode::from(2);
    }
    if paths.get(1).is_some_and(|o| o.as_os_str().is_empty()) {
        eprintln!("pcbferry: error: the OUTPUT_DIR path is empty");
        return ExitCode::from(2);
    }
    let ext = input
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    if ext.starts_with("kicad_") {
        let out = paths
            .get(1)
            .cloned()
            .unwrap_or_else(|| k2a::default_out(&input));
        if let Err(code) = exists(&input).and_then(|_| out_folder(&out, true)) {
            return code;
        }
        let engine = if opts.check {
            match get_engine(&log) {
                Some(e) => Some(e),
                None => return ExitCode::from(2),
            }
        } else {
            None
        };
        return match k2a::convert(&input, &out, engine.as_ref(), &log) {
            Ok(o) if o.ok => ExitCode::SUCCESS,
            Ok(_) => ExitCode::FAILURE,
            Err(e) => {
                eprintln!("pcbferry: error: {e}");
                ExitCode::FAILURE
            }
        };
    }
    // Mistakes are reported before looking for (or downloading) the engine
    if let Err(code) = exists(&input) {
        return code;
    }
    if !["prjpcb", "schdoc", "pcbdoc"]
        .iter()
        .any(|k| altium::is(&input, k))
    {
        eprintln!(
            "pcbferry: error: {}: expected an Altium .PrjPcb, .SchDoc or .PcbDoc, or a KiCad \
             .kicad_pro, .kicad_pcb or .kicad_sch",
            input.display()
        );
        return ExitCode::from(2);
    }
    let Some(out) = paths.get(1).cloned() else {
        eprintln!(
            "pcbferry: error: no OUTPUT_DIR: Altium -> KiCad needs a folder for the KiCad \
             project\n{SEE_HELP}"
        );
        return ExitCode::from(2);
    };
    if let Err(code) = out_folder(&out, opts.force) {
        return code;
    }
    let Some(engine) = get_engine(&log) else {
        return ExitCode::from(2);
    };
    match a2k::convert(&engine, &input, &out, &opts, &log) {
        Ok(o) if o.ok => ExitCode::SUCCESS,
        Ok(_) => ExitCode::FAILURE,
        Err(e) => {
            eprintln!("pcbferry: error: {e}");
            ExitCode::from(2)
        }
    }
}

fn exists(input: &Path) -> Result<(), ExitCode> {
    let path = altium::resolve(input).unwrap_or_else(|_| input.to_path_buf());
    if path.is_file() {
        return Ok(());
    }
    if path.is_dir() {
        eprintln!(
            "pcbferry: error: {} is a folder: INPUT is a design file",
            input.display()
        );
    } else {
        eprintln!("pcbferry: error: {}: no such file", input.display());
    }
    Err(ExitCode::from(2))
}

/// The output folder can be written: not a file, and empty unless `force`
fn out_folder(out: &Path, force: bool) -> Result<(), ExitCode> {
    if out.exists() && !out.is_dir() {
        eprintln!(
            "pcbferry: error: {} is a file; OUTPUT_DIR is a folder",
            out.display()
        );
        return Err(ExitCode::from(2));
    }
    if !force && out.read_dir().is_ok_and(|mut d| d.next().is_some()) {
        eprintln!(
            "pcbferry: error: {} is not empty (--force writes into it anyway)",
            out.display()
        );
        return Err(ExitCode::from(2));
    }
    Ok(())
}

fn check_update() -> ExitCode {
    match update::check() {
        Ok(Some(r)) => {
            println!(
                "pcbferry {} is out (this is {}): {}",
                r.version,
                engine::VERSION,
                r.url
            );
            ExitCode::SUCCESS
        }
        Ok(None) => {
            println!("pcbferry {}: no newer release", engine::VERSION);
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("pcbferry: error: {e}");
            ExitCode::FAILURE
        }
    }
}

fn custom_rules(board: &Path) -> ExitCode {
    if !board.is_file() {
        eprintln!("pcbferry: error: {}: no such file", board.display());
        return ExitCode::FAILURE;
    }
    match pcbferry_core::rules::custom_rules(board) {
        Ok((text, results)) => {
            print!("{text}");
            for r in results {
                println!(
                    "#> {} | {} | {}",
                    r.name,
                    r.status,
                    r.reason.unwrap_or_default()
                );
            }
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!(
                "pcbferry: error: {}: can't read it as an Altium PcbDoc ({e})",
                board.display()
            );
            ExitCode::FAILURE
        }
    }
}

fn get_engine(log: &(dyn Fn(Level, String) + Sync)) -> Option<engine::Engine> {
    if let Some(e) = engine::find() {
        return Some(e);
    }
    let info = match engine::download_info() {
        Ok(i) => i,
        Err(e) => {
            eprintln!("pcbferry: error: {e}");
            return None;
        }
    };
    log(
        Level::Info,
        format!(
            "pcbferry: downloading the converter engine ({:.0} MB), once",
            info.size as f64 / 1e6
        ),
    );
    let shown = std::sync::atomic::AtomicU64::new(0);
    let progress = |done: u64, total: u64| {
        let pct = (done * 100).checked_div(total).unwrap_or(0);
        if pct >= shown.load(std::sync::atomic::Ordering::Relaxed) + 10 {
            shown.store(pct, std::sync::atomic::Ordering::Relaxed);
            eprintln!("pcbferry:   {pct}%");
        }
    };
    match engine::install(&info, &progress) {
        Ok(e) => Some(e),
        Err(e) => {
            eprintln!("pcbferry: error: {e}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quiet_shows_a_failed_steps_details() {
        let mut step = Vec::new();
        let mut log = |level, line: &str| shown(false, &mut step, level, line.into());
        assert_eq!(
            log(Level::Info, "pcbferry: importing"),
            ["pcbferry: importing"]
        );
        assert!(log(Level::Detail, "$ kicad-cli pcb import").is_empty());
        assert!(log(Level::Detail, "  Error: can't open file").is_empty());
        // The next step's command replaces the last one's details
        assert!(log(Level::Detail, "$ kicad-cli sch import").is_empty());
        assert!(log(Level::Detail, "  Error during import").is_empty());
        assert_eq!(
            log(Level::Failure, "pcbferry: error: sch import failed"),
            [
                "$ kicad-cli sch import",
                "  Error during import",
                "pcbferry: error: sch import failed"
            ]
        );
        // A step that went well is forgotten
        assert!(log(Level::Detail, "$ kicad-cli pcb drc").is_empty());
        assert_eq!(log(Level::Info, "pcbferry: done"), ["pcbferry: done"]);
        assert_eq!(
            log(Level::Failure, "pcbferry: error: x"),
            ["pcbferry: error: x"]
        );
        assert_eq!(
            shown(true, &mut Vec::new(), Level::Detail, "$ kicad-cli".into()),
            ["$ kicad-cli"]
        );
    }
}
