"""Offline Wormation host checks for the component and the packaged plugin."""
import json
import os
from pathlib import Path
import subprocess
import tempfile

cli = [os.getenv("WORMATION_SERVER", "wormation-server"), "plugin"]
wit = subprocess.check_output(["wasm-tools", "component", "wit", "plugin.wasm"], text=True)
assert "export wormation:node/node@0.3.0" in wit
with tempfile.TemporaryDirectory() as work:
    bundle = Path(work) / "nextcloud.wormation-plugin"
    subprocess.run([*cli, "pack", "--manifest", "manifest.toml", "--component",
                    "plugin.wasm", "--output", bundle], check=True)
    bad = Path(work) / "bad.toml"
    (bad.parent / "nextcloud.svg").write_bytes(Path("assets/nextcloud.svg").read_bytes())
    for missing in ("download-envelope", "choices:card"):
        manifest = Path("manifest.toml").read_text()
        assert manifest.count(f', "{missing}"') == 1
        bad.write_text(manifest.replace(f', "{missing}"', '')
                       .replace("assets/nextcloud.svg", "nextcloud.svg"))
        rejected = subprocess.run([*cli, "pack", "--manifest", bad, "--component", "plugin.wasm",
                                   "--output", Path(work) / "bad.wormation-plugin"],
                                  capture_output=True, text=True)
        assert rejected.returncode and any(word in rejected.stderr.lower()
                                           for word in ("execution", "requirements", missing)), rejected
    items = Path(work) / "items.json"
    config = Path(work) / "config.json"
    items.write_text(json.dumps([
        {"source": 1, "previous": [{"href": "a"}], "nextcloud": [{"href": "b"}]},
        {"source": 2, "previous": [], "nextcloud": [{"href": "c"}]},
        {"source": 3, "previous": [{"href": "d"}], "nextcloud": []},
    ]))
    expected = [
        {"source": 1, "change": "created", "nextcloud": {"href": "b"}},
        {"source": 1, "change": "deleted", "nextcloud": {"href": "a"}},
        {"source": 2, "change": "created", "nextcloud": {"href": "c"}},
        {"source": 3, "change": "deleted", "nextcloud": {"href": "d"}},
    ]
    for artifact in ("plugin.wasm", bundle):
        for kind, settings, result in [
            ("changes", None, expected),
            ("changes", {"change": "deleted"}, [expected[1], expected[3]]),
            ("changes", {"change": "bad"}, "Invalid change filter"),
            ("api", None, "Select a Nextcloud credential"),
            ("api", {"operation": "system.bad"}, "valid operation"),
            ("api", {"keepInputAndSnapshot": "false"}, "Expected boolean keepInputAndSnapshot"),
            ("api", {"resource": "user", "operation": "user.disable"}, "Confirm user.disable"),
            ("api", {"resource": "file", "operation": "system.status"}, "valid operation"),
            ("api", {"operation": "system.request", "method": "DELETE"}, "Confirm"),
            ("download", {}, "Select a Nextcloud credential"),
            ("read", {"resource": "file", "operation": "file.list"}, "Select a Nextcloud credential"),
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
        print(f"{Path(artifact).name}: 11 host checks passed")
