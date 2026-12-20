"""Verify the 1.0.1 → 2.0.0 upgrade using Wormation's disposable loopback worker."""
import argparse
import base64
import hashlib
import json
from pathlib import Path
import sys

ORIGIN = "https://cloud.example.org"
PASSWORD = "fixture-only-app-password"
SHARES = "/nc/ocs/v2.php/apps/files_sharing/api/v1/shares"
DOWNLOAD = "/nc/remote.php/dav/files/ada/demo.txt"
PREVIOUS = [{"id": "a", "label": "old"}, {"id": "gone"}]
CURRENT = [{"id": "a", "label": "new"}, {"id": "b"}]
INPUT = {"source": "poll", "previous": PREVIOUS}


def install(api, call, bundle, version):
    data = json.loads(bundle.read_bytes())
    assert data["manifest"]["version"] == version
    component = base64.b64decode(data["component"])
    if version == "2.0.0":
        assert component == Path("plugin.wasm").read_bytes()
    digest = hashlib.sha256(component).hexdigest()
    plugin = api.install(call, bundle)
    kinds = {name: f"tenantpkg.nextcloud.nextcloud.{name}@{version}:{digest}"
             for name in ("api", "changes")}
    assert set(plugin["kinds"]) == set(kinds.values())
    request, = plugin["credentialRequests"]
    call("PluginService/SetPluginActivation", package="nextcloud", version=version,
         installation=plugin["installation"], enabled=True, approvedTypes=[request["id"]],
         acknowledgeUnsigned=True)
    account = call("CredentialService/CreateCredential", name=f"Fixture {version}", type=request["id"],
                   fields=dict(origin=ORIGIN + "/nc", username="ada", password=PASSWORD))["credential"]
    return kinds, account["id"]


def node(node_id, kind, **config):
    return dict(id=node_id, type=kind, configJson=json.dumps(config))


def project(field):
    return node("out", "core.set", keepOnlySet=True,
                assignments=[dict(name="result", value="{{ $json." + field + " }}")])


def verify(api, old, candidate):
    calls = []
    shares = CURRENT
    content = b"demo"

    def respond(method, path, headers, body):
        assert method == "GET" and not body
        assert headers["x-fixture-origin"] == ORIGIN
        assert headers["Authorization"] == "Basic " + base64.b64encode(f"ada:{PASSWORD}".encode()).decode()
        calls.append(path)
        if path == DOWNLOAD:
            return 200, content, {"ETag": '"abc"'}
        assert path == SHARES and headers["OCS-APIRequest"] == "true"
        return 200, {"ocs": {"meta": {"status": "ok"}, "data": shares}}

    with api.tenant(respond) as call:
        legacy, old_id = install(api, call, old, "1.0.1")
        flow = call("FlowService/CreateFlow", name="Nextcloud polling")["flow"]
        start, = flow["nodes"]

        def reopen():
            return call("FlowService/GetFlow", id=flow["id"])["flow"]

        def save(kinds, credential, field, *, compare=False, **settings):
            operation = settings.pop("operation", "share.list")
            nodes = [start, node("read", kinds["api"], credential=credential, operation=operation,
                                 **settings), project(field)]
            edges = [{"from": start["id"], "to": "read"}, {"from": "read", "to": "out"}]
            if compare:
                nodes.append(node("changes", kinds["changes"], key="id"))
                edges.append({"from": "read", "to": "changes"})
            current = reopen()
            current.update(nodes=nodes, edges=edges)
            call("FlowService/SaveFlow", flow=current, expectedDraftVersion=current["draftVersion"])
            saved = reopen()
            read = next(n for n in saved["nodes"] if n["id"] == "read")
            assert read["type"] == kinds["api"]
            assert json.loads(read["configJson"]) == json.loads(nodes[1]["configJson"])
            return saved

        def execute(draft, expected, path=SHARES):
            calls.clear()
            run = call("RunService/StartRun", flowId=draft["id"], draft=draft,
                       inputJson=json.dumps([INPUT]))["runId"]
            call("RunService/WatchRun", runId=run)
            state = call("RunService/GetRun", runId=run)["state"]
            assert calls == [path], calls
            if expected is None:
                assert state["run"]["status"] == "failed"
                assert "Nextcloud transport failed" in state["run"]["error"]
                return
            assert state["run"]["status"] == "succeeded", state["run"].get("error")
            if not expected["read"]:
                assert all(n["status"] == "skipped" for n in state["nodes"] if n["nodeId"] == "out")
            for key, items in expected.items():
                result = call("RunService/GetNodeData", runId=run, nodeId=key, side="DATA_SIDE_OUTPUT")
                assert json.loads(result["itemsJson"]) == items, (key, result)

        full = {"read": [dict(INPUT, nextcloud=CURRENT)], "out": [{"result": CURRENT}],
                "changes": [dict(source="poll", change=change, nextcloud=record) for change, record in
                            [("updated", CURRENT[0]), ("created", CURRENT[1]), ("deleted", PREVIOUS[1])]]}
        before = save(legacy, old_id, "nextcloud", compare=True)
        execute(before, full)
        version = before["draftVersion"]
        call("VersionService/PublishFlow", flowId=flow["id"], expectedDraftVersion=version,
             expectedPublishedVersion=before.get("publishedVersion", "0"))
        print("1.0.1 merged snapshot and comparison passed")
        kinds, account = install(api, call, candidate, "2.0.0")
        assert reopen()["nodes"] == before["nodes"]
        snapshot = save(kinds, account, "nextcloud", compare=True, keepInputAndSnapshot=True)
        execute(snapshot, full)
        shares = []
        execute(snapshot, {"read": [dict(INPUT, nextcloud=[])], "out": [{"result": []}],
                           "changes": [dict(source="poll", change="deleted", nextcloud=r) for r in PREVIOUS]})
        direct = save(kinds, account, "id")
        execute(direct, {"read": []})
        shares = CURRENT
        execute(direct, {"read": CURRENT, "out": [{"result": "a"}, {"result": "b"}]})
        shares = [{"id": PASSWORD}]
        execute(direct, {"read": [{"id": "[redacted]"}], "out": [{"result": "[redacted]"}]})
        download = save(kinds, account, "base64", operation="file.download", path="demo.txt",
                        keepInputAndSnapshot=False)
        execute(download, {"read": [{"base64": "ZGVtbw==", "etag": '"abc"'}],
                           "out": [{"result": "ZGVtbw=="}]}, DOWNLOAD)
        # Host redaction rejects non-UTF-8 authenticated replies before the guest sees them.
        content = b"\x00\xff"
        execute(download, None, DOWNLOAD)
        call("VersionService/RestoreVersion", flowId=flow["id"], version=version,
             expectedDraftVersion=download["draftVersion"])
        assert reopen()["nodes"] == before["nodes"] and calls == [DOWNLOAD]
        print("2.0.0 full/empty snapshot branches, direct lists, download and 1.0.1 rollback passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--core", type=Path, default=Path("../../wormation"))
    args = parser.parse_args()
    sys.path.insert(0, str(args.core.resolve() / "crates/plugin-host/fixtures"))
    import integration

    verify(integration, args.baseline, args.candidate)
