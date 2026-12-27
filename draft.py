"""Exercise the 2.0.0 → 3.0.0 draft upgrade in an isolated tenant."""
import argparse
import base64
import hashlib
import json
import re
import subprocess
from pathlib import Path
import sys
import urllib.parse
import urllib.request
from http.server import ThreadingHTTPServer
from unittest.mock import patch

ORIGIN = "https://cloud.example.org"
PASSWORD = "fixture-only-app-password"
SHARES = "/nc/ocs/v2.php/apps/files_sharing/api/v1/shares"
DOWNLOAD = "/nc/remote.php/dav/files/ada/demo.txt"
PREVIOUS = [{"id": "a", "label": "old"}, {"id": "gone"}]
CURRENT = [{"id": "a", "label": "new"}, {"id": "b"}]
INPUT = {"source": "poll", "previous": PREVIOUS}


class DavServer(ThreadingHTTPServer):
    """Add DAV methods to the fixture's local handler only."""
    def __init__(self, address, handler):
        for verb in ("PROPFIND", "SEARCH", "REPORT", "MKCOL", "COPY", "MOVE"):
            setattr(handler, "do_" + verb, handler.handle_request)
        super().__init__(address, handler)


def install(api, call, bundle, version, base="/nc"):
    data = json.loads(bundle.read_bytes())
    assert data["manifest"]["version"] == version
    component = base64.b64decode(data["component"])
    if version == "3.0.0":
        assert component == Path("plugin.wasm").read_bytes()
    digest = hashlib.sha256(component).hexdigest()
    plugin = api.install(call, bundle)
    names = ("api", "changes") if version == "2.0.0" else ("api", "changes", "download", "read")
    kinds = {name: f"tenantpkg.nextcloud.nextcloud.{name}@{version}:{digest}" for name in names}
    assert set(plugin["kinds"]) == set(kinds.values())
    request, = [c for c in plugin["credentialRequests"] if "Bearer" not in c["label"]]
    activation = dict(package="nextcloud", version=version, installation=plugin["installation"],
                      enabled=True, approvedTypes=[request["id"]], acknowledgeUnsigned=True)
    operations = plugin.get("operations", [])
    if version == "3.0.0":
        assert sum(o["operation"].startswith("choices:") for o in operations) == 18
        operations = [o for o in operations if not o["operation"].startswith("choices:")]
        assert [(o["kind"], o["operation"]) for o in operations] == [(kinds["download"], "binary-download")]
    call("PluginService/SetPluginActivation", **activation, operations=[dict(o, approved=True) for o in operations])
    account = call("CredentialService/CreateCredential", name=f"Fixture {version}", type=request["id"],
                    fields=dict(origin=ORIGIN + base, username="ada", password=PASSWORD))["credential"]
    return kinds, account["id"], activation


def node(node_id, kind, **config):
    return dict(id=node_id, type=kind, configJson=json.dumps(config))


def project(field):
    return node("out", "core.set", keepOnlySet=True,
                 assignments=[dict(name="result", value="{{ $json." + field + " }}")])


def describe(call, kinds):
    token = call("AuthService/IssueApiToken", name="Nextcloud discovery",
                 scopes=["flows:read", "credentials:read"])["token"]
    def page(args):
        body = dict(jsonrpc="2.0", id=1, method="tools/call",
                    params=dict(name="describe_node_type", arguments=args))
        req = urllib.request.Request(call.url + "/mcp", json.dumps(body).encode(), {
            "Authorization": "Bearer " + token, "Content-Type": "application/json",
            "Accept": "application/json, text/event-stream", "MCP-Protocol-Version": "2025-06-18"})
        with urllib.request.urlopen(req, timeout=15) as response:
            data = response.read().decode()
        if not data.startswith("{"):
            data = next(line[5:] for line in data.splitlines() if line.startswith("data:") and "result" in line)
        assert PASSWORD not in data
        return json.loads(data)["result"]["structuredContent"]

    for key, kind in kinds.items():
        args = {"type": kind}
        if key == "api":
            args["config"] = {"resource": "file"}
        pages = []
        seen = set()
        while True:
            result = page(args)
            assert not result.get("changed")
            pages.append(result)
            cursor = result.get("next_cursor")
            if not cursor:
                break
            assert cursor not in seen and len(seen) < 32
            seen.add(cursor)
            args["cursor"] = cursor
        assert kind in str(pages)
        if key == "api":
            assert "file.upload" in str(pages)


def pages(call):
    """Collect all output pages for the core fixture, which reads the first 50."""
    def invoke(method, **args):
        response = call(method, **args)
        if method == "RunService/GetNodeData" and int(response.get("total", 0)) > 50:
            items = json.loads(response["itemsJson"])
            while len(items) < int(response["total"]):
                page = call(method, **args, offset=len(items), limit=500)
                rows = json.loads(page["itemsJson"])
                assert rows
                items.extend(rows)
            response["itemsJson"] = json.dumps(items)
        return response
    return invoke


def mappings(api, candidate):
    """Compare installed requests with the original v2 route table, on loopback only."""
    catalog = subprocess.check_output(["git", "show", "v2.0.0:src/catalog.rs"], text=True)
    routes = re.findall(r'\(\s*"(\w+\.\w+)",\s*"([A-Z]+)",\s*"([^"]*)",\s*"([^"]*)",?\s*\)', catalog)
    assert len(routes) == 77
    requests = []

    def respond(method, path, headers, body):
        requests.append((method, path.split("?")[0]))
        assert headers["x-fixture-origin"] == ORIGIN and headers["Authorization"].startswith("Basic ")
        if op == "task.complete" and method == "GET":
            return 200, b"BEGIN:VTODO\r\nEND:VTODO\r\n", {"ETag": '"abc"'}
        if method in ("PROPFIND", "SEARCH", "REPORT"):
            return 207, b'<multistatus xmlns="DAV:"><response><href>/x</href></response></multistatus>'
        if op == "deck.cards":
            return 200, {"cards": [{"id": 1}]}
        if path.startswith("/nc/ocs/"):
            assert headers["OCS-APIRequest"] == "true"
            return 200, {"ocs": {"meta": {"status": "ok"}, "data": {"id": 1}}}
        return 200, {"id": 1}

    with patch.object(api, "ThreadingHTTPServer", DavServer), api.tenant(respond) as call:
        kinds, account, _ = install(api, call, candidate, "3.0.0")
        for op, method, route, fields in routes:
            requests.clear()
            resource = op.split(".")[0]
            config = dict(resource=resource, operation=op, credential=account)
            if method == "DELETE" or op == "user.disable":
                config["confirm"] = True
            component = {"task": "VTODO", "event": "VEVENT", "contact": "VCARD"}.get(resource, "TEXT")
            special = dict(options={"title": "Sample"}, method="GET", uri="https://example.org/hook",
                           content=f"BEGIN:{component}\nEND:{component}")
            for name in fields.split():
                if not name.endswith("?"):
                    config[name] = special.get(name, "1")
            path = "/nc/" + re.sub(r":\w+", "1", route.replace(":me", "ada"))
            expected = [(method, path)]
            if op == "task.complete":
                expected.append(("PUT", path))
            result = api.run(call, kinds["api"], config, [{}])
            assert result["status"] == "succeeded", (op, result.get("error"))
            assert requests == expected, (op, requests, expected)
        print("All 77 v2 actions matched the installed candidate's methods and paths")


def verify(api, old, candidate):
    calls = []
    shares = CURRENT
    content = b"demo"

    def respond(method, path, headers, body):
        if headers["x-fixture-origin"] == "https://sink.example.org":
            assert path == "/file" and method == "POST"
            assert not headers.get("Authorization") and body == content
            calls.append(path)
            return 200, {"verified": len(body)}
        assert headers["x-fixture-origin"] == ORIGIN
        assert headers["Authorization"] == "Basic " + base64.b64encode(f"ada:{PASSWORD}".encode()).decode()
        calls.append(path)
        if method == "PROPFIND":
            assert headers["Depth"] == "0"
            return (500 if path.endswith("/15") else 404), b""
        if method == "POST":
            assert path == "/nc/ocs/v2.php/apps/spreed/api/v1/chat/room"
            assert json.loads(body) == {"message": "Hello Ada", "replyTo": 41}
            return None, None
        assert method == "GET" and not body
        if path == DOWNLOAD:
            return 200, content, {"ETag": '"abc"'}
        if path == DOWNLOAD + ".partial":
            return 206, b"partial"
        if path == DOWNLOAD + ".missing":
            return 404, b"missing"
        if path == DOWNLOAD + ".stale":
            assert headers["If-Match"] == '"old"'
            return 412, b"conflict"
        if path == DOWNLOAD + ".large":
            return 200, bytes(64 * 1024 * 1024 + 1)
        if path == DOWNLOAD + ".cancel":
            run = call.sql("SELECT id FROM runs WHERE status='running'")
            call("RunService/CancelRun", runId=run)
            return 200, content
        if path.endswith("/boards"):
            return 404, b"app unavailable"
        if path.endswith("/room"):
            rooms = [dict(displayName="Invoices", token=token) for token in ("one", "two")]
            return 200, {"ocs": {"meta": {"status": "ok"}, "data": rooms}}
        if path.startswith("/nc/ocs/v2.php/cloud/users?"):
            params = urllib.parse.parse_qs(urllib.parse.urlsplit(path).query)
            assert params["limit"] == ["1"] and headers["OCS-APIRequest"] == "true"
            offset = int(params["offset"][0])
            users = [] if offset == 9 and params.get("search") == ["short"] else [str(offset)]
            return 200, {"ocs": {"meta": {"status": "ok"}, "data": {"users": users}}}
        assert path == SHARES and headers["OCS-APIRequest"] == "true"
        return 200, {"ocs": {"meta": {"status": "ok"}, "data": shares}}

    with patch.object(api, "ThreadingHTTPServer", DavServer), api.tenant(respond) as call:
        legacy, old_id, _ = install(api, call, old, "2.0.0")
        flow = call("FlowService/CreateFlow", name="Nextcloud polling")["flow"]
        start, = flow["nodes"]

        def reopen():
            return call("FlowService/GetFlow", id=flow["id"])["flow"]

        def save(kinds, credential, field, *, compare=False, **settings):
            operation = settings.pop("operation", "share.list")
            if "read" in kinds:
                settings["resource"] = operation.split(".")[0]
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

        def execute(draft, expected, path=SHARES, item=INPUT):
            calls.clear()
            run = call("RunService/StartRun", flowId=draft["id"], draft=draft,
                       inputJson=json.dumps([item]))["runId"]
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
        text_result = {"read": [{"base64": "ZGVtbw==", "etag": '"abc"'}],
                       "out": [{"result": "ZGVtbw=="}]}
        baseline = save(legacy, old_id, "base64", operation="file.download", path="{{file}}")
        execute(baseline, text_result, DOWNLOAD, {"file": "demo.txt"})
        before = save(legacy, old_id, "nextcloud", compare=True, keepInputAndSnapshot=True)
        execute(before, full)
        version = before["draftVersion"]
        call("VersionService/PublishFlow", flowId=flow["id"], expectedDraftVersion=version,
             expectedPublishedVersion=before.get("publishedVersion", "0"))
        print("2.0.0 merged snapshot and comparison passed")
        kinds, account, activation = install(api, call, candidate, "3.0.0")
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
        download = save(kinds, account, "base64", operation="file.download", path="{{ $json.file }}",
                        keepInputAndSnapshot=False)
        execute(download, text_result, DOWNLOAD, {"file": "demo.txt"})
        # Host redaction rejects non-UTF-8 authenticated replies before the guest sees them.
        content = b"\x00\xff"
        execute(download, None, DOWNLOAD, {"file": "demo.txt"})
        call("VersionService/RestoreVersion", flowId=flow["id"], version=version,
             expectedDraftVersion=download["draftVersion"])
        assert reopen()["nodes"] == before["nodes"] and calls == [DOWNLOAD]
        print("3.0.0 full/empty snapshot branches, direct lists, download and 2.0.0 rollback passed")
        calls.clear()
        describe(call, kinds)
        assert not calls
        invalid = dict(credential=account, operation="file.delete", resource="user", confirm=True)
        try:
            call("FlowService/SaveFlow", flow=dict(name="Invalid pair", nodes=[
                node("start", "trigger.start"), node("bad", kinds["api"], **invalid)],
                edges=[{"from":"start", "to":"bad"}]))
        except RuntimeError as err:
            assert "valid operation" in str(err)
        else:
            raise AssertionError("Mismatched pair saved")
        private_id = call("CredentialService/CreateCredential", name="Private", type=activation["approvedTypes"][0],
                          fields=dict(origin="https://192.168.10.20/nc", username="ada",
                                      password=PASSWORD))["credential"]["id"]
        private = api.run(call, kinds["api"], {"credential":private_id}, [{}])
        assert private["status"] == "failed" and not calls
        delete = dict(credential=account, operation="file.delete", resource="file",
                      path="{{ $json.path }}", confirm=True)
        assert api.run(call, kinds["api"], delete, [{"path":"a"}, {"path":"../b"}])["status"] == "failed"
        assert not calls
        board = dict(credential=account, operation="deck.findBoard", resource="deck", name="Board")
        assert "404" in api.run(call, kinds["read"], board, [{}])["error"]
        calls.clear()
        room = dict(credential=account, operation="talk.findRoom", resource="talk", name="Invoices")
        assert "Multiple" in api.run(call, kinds["read"], room, [{}])["error"]
        calls.clear()
        users = dict(credential=account, operation="user.list", resource="user", limit=1, allPages=True)
        assert api.run(call, kinds["read"], users, [{}] * 103)["status"] == "failed"
        assert not calls
        result = api.run(call, kinds["read"], dict(users, search="short"), [{}])
        assert len(calls) == 10 and json.loads(result["itemsJson"]) == [{"userid": str(i)} for i in range(9)]
        calls.clear()
        assert "offset 10" in api.run(call, kinds["read"], users, [{}])["error"]
        assert len(calls) == 10
        calls.clear()
        read = dict(resource="file", operation="file.exists", path="/{{ $json.order.id }}", credential=account)
        for count in (17, 1024):
            rows = [{"order": {"id": i}} for i in range(count)]
            result = api.run(pages(call), kinds["read"], read, rows, collect=True)
            assert len(calls) == count, (len(calls), result.get("error"))
            assert len(result["failures"]) == 1 and "500" in str(result["failures"])
            actual = json.loads(result["itemsJson"])
            assert actual == [{"path": f"/{i}", "exists": False} for i in range(count) if i != 15], (
                count, len(actual), actual[:1], actual[-1:], result.keys())
            calls.clear()
        assert api.run(call, kinds["read"], read, [{}] * 1025)["status"] == "failed"
        assert not calls
        send = dict(credential=account, resource="talk", operation="talk.send", token="room",
                    message="Hello {{ $json.name }}", options='{"replyTo":"{{ $json.id }}"}',
                    path="{{ $json.invalid.hidden }}")
        result = api.run(call, kinds["api"], send, [{"name": "Ada", "id": 41}] * 2)
        assert "outcome unknown" in result["error"] and len(calls) == 1, (calls, result.get("error"))
        calls.clear()
        content = b"%PDF-1.6\n\x00\xff"
        params = dict(credential=account)
        file = [dict(path="demo.txt")]
        result = api.run(call, kinds["download"], params, file)
        assert result["status"] == "succeeded", result.get("error")
        item, = json.loads(result["itemsJson"])
        assert item["binary"]["size"] == len(content) and item["etag"] == '"abc"'
        assert calls == [DOWNLOAD]
        calls.clear()
        mixed = [dict(path="demo.txt.missing"), dict(path="demo.txt.stale"), *file]
        result = api.run(call, kinds["download"], dict(params, etag='"old"'), mixed, collect=True)
        assert len(json.loads(result["itemsJson"])) == 1
        assert len(result["failures"]) == 2 and "404" in str(result["failures"][0])
        assert "412" in str(result["failures"][1]) and len(calls) == 3
        calls.clear()
        content = b"%PDF-1.6\n" + bytes(range(256)) * 9000 + b"%%EOF\n"
        binary = call("FlowService/CreateFlow", name="Binary handoff")["flow"]
        trigger, = binary["nodes"]
        binary.update(nodes=[trigger, node("download", kinds["download"], **params),
                             node("sink", "core.http", method="POST", url="https://sink.example.org/file",
                                  bodyType="binary", responseFormat="json")],
                      edges=[{"from": trigger["id"], "to": "download"}, {"from": "download", "to": "sink"}])
        run = call("RunService/StartRun", flowId=binary["id"], draft=binary, inputJson=json.dumps(file))["runId"]
        call("RunService/WatchRun", runId=run)
        assert call("RunService/GetRun", runId=run)["state"]["run"]["status"] == "succeeded"
        assert calls == [DOWNLOAD, "/file"]
        content = b"demo"
        calls.clear()
        stored = call.sql("SELECT count(*) FROM binary_objects")
        for suffix in ("partial", "large", "cancel"):
            result = api.run(call, kinds["download"], params, file + [dict(path="demo.txt." + suffix)])
            assert result["status"] in ("failed", "cancelled", "canceled"), result.get("status")
            assert calls == [DOWNLOAD, DOWNLOAD + "." + suffix]
            assert call.sql("SELECT count(*) FROM binary_objects") == stored
            calls.clear()
        call("PluginService/SetPluginActivation", **activation, operations=[])
        try:
            result = api.run(call, kinds["download"], params, file)
            assert result["status"] == "failed"
        except RuntimeError as err:
            assert "binary-download" in str(err) or "approval" in str(err)
        assert not calls
        print("Batch windows, error output, expressions, lost reply, binary grant and revocation passed")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    parser.add_argument("--core", type=Path, default=Path("../../wormation"))
    parser.add_argument("--mappings", action="store_true", help="Also test all routes against the local v2.0.0 tag")
    args = parser.parse_args()
    sys.path.insert(0, str(args.core.resolve() / "crates/plugin-host/fixtures"))
    import integration

    verify(integration, args.baseline, args.candidate)
    if args.mappings:
        mappings(integration, args.candidate)
