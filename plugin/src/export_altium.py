"""KiCad action: convert a KiCad project to Altium with pcbferry.

Exports the project open in KiCad (or one the user picks) into NAME-altium/ next to it: the
board as a PcbDoc, every sheet as a SchDoc and a .PrjPcb holding them. The engine's pcbferry
(the app's command line, next to kicad-cli) converts, then reads the result back with the
engine's Altium importer and compares it with the original (--check).
"""
from __future__ import annotations

import os
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import dialogs  # noqa: E402
import engine  # noqa: E402
import import_altium as common  # noqa: E402 - settings, engine download, lock, open project


def get_converter() -> tuple[Path, Path] | None:
    """(kicad-cli, pcbferry) of the engine, downloading it first if there is none."""
    cli = common.get_engine()
    if cli is None:
        return None
    converter = engine.converter(cli)
    if converter.is_file():
        return cli, converter
    dialogs.message(f"The pcbferry engine in\n{cli.parent.parent}\npredates KiCad → Altium: "
                    f"it has no {converter.name} next to kicad-cli.\n\nUpdate the pcbferry "
                    "plugin to 0.3.0 or later; its first use downloads the newer engine.",
                    error=True)
    return None


def convert(cli: Path, converter: Path, project: Path, out: Path) -> tuple[int, str]:
    """pcbferry --check PROJECT OUT: (exit code, log). 0: converted and read back the
    same; 1: converted, but the check found differences or failed; else not converted."""
    env = dict(os.environ, KICAD_CLI=str(cli))
    # From an AppImage KiCad: APPDIR would make the engine load the AppImage's kifaces
    for var in ("APPDIR", "SHARUN_DIR", "KICAD_STOCK_DATA_HOME", "PCBFERRY_ENGINE_DIR"):
        env.pop(var, None)
    proc = subprocess.run([str(converter), "--check", str(project), str(out)],
                          capture_output=True, text=True, encoding="utf-8", errors="replace",
                          env=env, creationflags=dialogs.NO_WINDOW)
    log = proc.stdout + proc.stderr
    if out.is_dir():
        try:
            (out / "pcbferry.log").write_text(log, encoding="utf-8")
        except OSError:
            pass
    return proc.returncode, log


def summary(log: str) -> tuple[list[str], list[str]]:
    """(the read-back check's lines, notes and errors) from pcbferry's log."""
    checks, notes = [], []
    for line in log.splitlines():
        text = line.strip()
        if text.startswith(("pcbferry: board check:", "pcbferry: schematic check:")):
            checks.append("• " + text[len("pcbferry: "):])
        elif text.startswith("note:"):
            notes.append(text[len("note:"):].strip())
        elif line.startswith("  ") and checks:
            checks.append("    " + text)  # what differs, under its check
        elif "error:" in text:
            notes.append(text[len("pcbferry: "):] if text.startswith("pcbferry: ") else text)
    return checks, notes


def written(out: Path) -> str:
    """What the output folder holds, briefly."""
    files = sorted(out.iterdir()) if out.is_dir() else []
    sheets = [f for f in files if f.suffix.lower() == ".schdoc"]
    names = [f.name for f in files if f.suffix.lower() in (".prjpcb", ".pcbdoc")]
    if sheets:
        names.append(sheets[0].name if len(sheets) == 1 else f"{len(sheets)} SchDocs")
    return ", ".join(names)


def result_message(project: Path, out: Path, code: int, log: str) -> str:
    checks, notes = summary(log)
    if code == 0:
        text = f"✔ {project.stem} is exported to Altium:\n{out}\n{written(out)}\n\n"
    else:
        text = (f"{project.stem} is exported to Altium, but the check found differences or "
                f"failed:\n{out}\n{written(out)}\n\n")
    if checks:
        text += ("Read back with KiCad's Altium importer and compared:\n"
                 + "\n".join(checks[:12])
                 + "\n\n")
    if notes:
        text += "Worth a look:\n" + "\n".join(f"• {n}" for n in notes[:8]) + "\n\n"
    return text + ("Run Altium's DRC before manufacturing: Altium and KiCad check different "
                   "things. The log is pcbferry.log in the folder.")


def main() -> int:
    held = common.lock()
    if held is None:
        return 0
    try:
        settings = common.load_settings()
        project = common.open_project()
        if project:
            choice = dialogs.menu("KiCad to Altium. What do you want to export?", [
                (f"Export {project.stem}",
                 f"Board, schematics and an Altium project (.PrjPcb), into {project.stem}-altium/ "
                 f"next to the project. The saved files are exported: save your changes first."),
                ("Export another KiCad project",
                 "Pick a .kicad_pro; the result goes into NAME-altium/ next to it."),
            ])
            if choice is None:
                return 0
            if choice == 1:
                project = None
        if project is None:
            start = settings.get("last_kicad_dir") or os.environ.get("KIPRJMOD") or str(Path.home())
            chosen = dialogs.choose_file("KiCad project to export to Altium", start,
                                         ["*.kicad_pro"], "KiCad projects")
            if not chosen:
                return 0
            project = Path(chosen)
            settings["last_kicad_dir"] = str(project.parent)
            common.save_settings(settings)

        tools = get_converter()
        if tools is None:
            return 1
        out = common.unique(project.parent / f"{project.stem}-altium")
        with dialogs.Busy(f"Exporting {project.name} to Altium…"):
            code, log = convert(*tools, project, out)
        if code not in (0, 1) or not any(out.glob("*.PrjPcb")):
            tail = "\n".join(log.strip().splitlines()[-8:])
            dialogs.message(f"{project.name} couldn't be exported to Altium.\n\n{tail}", error=True)
            return 1
        if dialogs.ask(result_message(project, out, code, log), "Open folder", "Close"):
            dialogs.open_path(str(out))
        return 0
    finally:
        try:
            held.unlink()
        except OSError:
            pass


if __name__ == "__main__":
    sys.exit(main())
