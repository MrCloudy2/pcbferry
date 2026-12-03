#!/usr/bin/env python3
"""End-to-end check of the plugin package, as KiCad would run it (minus the dialogs).

    plugin/test_plugin.py dist/pcbferry-kicad-plugin-X.zip DIST_DIR PROJECT.PrjPcb|PROJECT.kicad_pro ...

Unpacks the package, runs it with plain Python as KiCad's exec runtime does (it needs
nothing installed: olefile is bundled), serves DIST_DIR over local HTTP so the plugin
downloads the engine there instead of from GitHub, then converts each project: an Altium
one with the import action's code (its summary checked), a KiCad one with the export
action's (the engine's pcbferry, its read-back check passed).
"""
import functools
import http.server
import json
import os
import subprocess
import sys
import tempfile
import threading
import zipfile
from pathlib import Path

package, dist = Path(sys.argv[1]).resolve(), Path(sys.argv[2]).resolve()
projects = [str(Path(p).resolve()) for p in sys.argv[3:]]  # the run happens in the plugin folder
with tempfile.TemporaryDirectory() as tmp:
    tmp = Path(tmp)
    with zipfile.ZipFile(package) as z:
        z.extractall(tmp)
        for info in z.infolist():  # (extractall drops the exec bits)
            if info.external_attr >> 16:
                (tmp / info.filename).chmod(info.external_attr >> 16 & 0o777)
        actions = {a["identifier"]: a for a in json.loads(z.read("plugins/plugin.json"))["actions"]}
        # KiCad 10.0.0 only runs a bare file name in the plugin folder, and needs its exec bit
        assert actions["import-altium"]["entrypoint"] == "pcbferry-import.sh"
        assert actions["export-altium"]["entrypoint"] == "pcbferry-export.sh"
        for action in actions.values():
            assert (z.getinfo("plugins/" + action["entrypoint"]).external_attr >> 16) & 0o111
            for icon in action["icons-light"] + action["icons-dark"]:
                z.getinfo("plugins/" + icon)
    plugin = tmp / "plugins"
    py = sys.executable

    # The export launcher starts the import one with the export script (a stand-in Python
    # says what it was asked to run)
    (tmp / "bin").mkdir()
    (tmp / "bin" / "python3").write_text('#!/bin/sh\necho "python3 $*"\n')
    (tmp / "bin" / "python3").chmod(0o755)
    subprocess.run([str(plugin / "pcbferry-export.sh")], check=True, env=dict(
        os.environ, PATH=f"{tmp / 'bin'}:/usr/bin:/bin", XDG_DATA_HOME=str(tmp / "launcher")))
    launched = (tmp / "launcher" / "pcbferry" / "plugin.log").read_text()
    assert "python3 export_altium.py" in launched, launched

    server = http.server.ThreadingHTTPServer(
        ("127.0.0.1", 0), functools.partial(http.server.SimpleHTTPRequestHandler, directory=dist))
    threading.Thread(target=server.serve_forever, daemon=True).start()
    manifest = json.loads((plugin / "engine.json").read_text())
    manifest["base_url"] = f"http://127.0.0.1:{server.server_port}/"
    (plugin / "engine.json").write_text(json.dumps(manifest))

    script = """
import json, sys
from pathlib import Path
import dialogs, engine, export_altium, import_altium, olefile
cli = engine.installed() or engine.install()
failed = 0
for src in map(Path, sys.argv[1:]):
    if src.suffix == ".kicad_pro":
        out = Path("out") / f"{src.stem}-altium"
        code, log = export_altium.convert(cli, engine.converter(cli), src, out)
        checks, notes = export_altium.summary(log)
        ok = (code == 0 and (out / f"{src.stem}.PrjPcb").is_file()
              and (out / f"{src.stem}.PcbDoc").is_file() and (out / "pcbferry.log").is_file()
              and [c.split(":")[0] for c in checks if c.startswith("•")]
                  == ["• board check", "• schematic check"])
        print(src.name, "exported" if ok else f"FAILED (exit {code})")
        print(export_altium.result_message(src, out, code, log))
        failed += not ok
        continue
    out = Path("out") / src.stem
    ok, log = import_altium.convert(cli, src, out)
    summary = json.loads((out / "import-reports" / "summary.json").read_text())
    issues = {t: n for st in summary["steps"] for t, n in st.get("library_issues", {}).items() if n}
    print(src.name, "ok" if ok and not issues else f"FAILED {issues}")
    print("\\n".join(log.splitlines()[-3:]))
    failed += not (ok and not issues)

# An engine from before 0.3.0 (no pcbferry next to kicad-cli): the export says so
old = Path("old-engine/pcbferry-engine/bin")
old.mkdir(parents=True)
(old / "kicad-cli").write_text("")
shown = []
dialogs.message = lambda text, error=False: shown.append(text)
import_altium.get_engine = lambda: old / "kicad-cli"
assert export_altium.get_converter() is None and "predates" in shown[0], shown
sys.exit(failed)
"""
    env = dict(os.environ, XDG_DATA_HOME=str(tmp / "data"), LOCALAPPDATA=str(tmp / "data"))
    run = subprocess.run([py, "-c", script, *projects], cwd=plugin, env=env)
    server.shutdown()
    sys.exit(run.returncode)
