"""Offline Wormation host checks for the component and the packaged plugin."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

cli = [os.getenv("WORMATION_SERVER", "wormation-server"), "plugin"]
with tempfile.TemporaryDirectory() as work:
    bundle = Path(work) / "nextcloud.wormation-plugin"
    subprocess.run([*cli, "pack", "--manifest", "manifest.toml", "--component",
                    "plugin.wasm", "--output", bundle], check=True)
    items = Path(work) / "items.json"
    config = Path(work) / "config.json"
    items.write_text(json.dumps([
        {"source": 1, "previous": [{"href": "a"}], "nextcloud": [{"href": "b"}]},
        {"source": 2, "previous": [], "nextcloud": [{"href": "c"}]},
    ]))
    expected = [
        {"source": 1, "change": "created", "nextcloud": {"href": "b"}},
        {"source": 1, "change": "deleted", "nextcloud": {"href": "a"}},
        {"source": 2, "change": "created", "nextcloud": {"href": "c"}},
    ]
    for artifact in ("plugin.wasm", bundle):
        for kind, settings, result in [
            ("changes", None, expected),
            ("changes", {"change": "deleted"}, expected[1:2]),
            ("changes", {"change": "bad"}, "Invalid change filter"),
            ("api", None, "Select a Nextcloud credential"),
            ("api", {"operation": "bad"}, "Unknown operation"),
        ]:
            cmd = [*cli, "test", artifact, "--items", items, "--kind", f"nextcloud.{kind}"]
            if settings is not None:
                config.write_text(json.dumps(settings))
                cmd.extend(["--config", config])
            run = subprocess.run(cmd, capture_output=True, text=True)
            if isinstance(result, str):
                assert run.returncode and result in run.stderr + run.stdout, run
            else:
                assert run.returncode == 0, run
                raw = run.stdout[run.stdout.index("{"):]
                assert json.loads(raw) == {"main": result}, raw
        print(f"{Path(artifact).name}: 5 host checks passed")
