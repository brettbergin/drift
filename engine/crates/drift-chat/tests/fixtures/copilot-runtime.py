#!/usr/bin/python3
"""Offline SDK fixture. Fail on a prompt, ambient token or unsafe session."""
import json
import os
import pathlib
import sys
import time

home = pathlib.Path.home()
assert pathlib.Path.cwd() != home and "GH_TOKEN" not in os.environ
assert "--stdio" in sys.argv and "--no-auto-update" in sys.argv
mode = (home / "mode").read_text() if (home / "mode").exists() else ""
model = "demo" if mode == "shop" else "fixture"
account = dict(accountId="one", login="octo", kind="gitHub", supportsInference=True)
flow = {"flowId": "secret"}
opened = False
active = False

def send(frame):
    data = json.dumps(dict(jsonrpc="2.0", **frame)).encode()
    sys.stdout.buffer.write(b"Content-Length: %d\r\n\r\n" % len(data) + data)
    sys.stdout.buffer.flush()

while line := sys.stdin.buffer.readline():
    length = int(line.split(b":")[1])
    assert sys.stdin.buffer.readline() == b"\r\n"
    req = json.loads(sys.stdin.buffer.read(length))
    method, params = req["method"], req["params"]
    if method == "connect":
        result = dict(ok=True, protocolVersion=4, version="1.0.129")
    elif method == "auth.getStatus":
        result = dict(isAuthenticated=mode in ("rules", "shop"), authType="user")
    elif method == "account.list":
        result = [account] if (home / "saved").exists() or mode == "edit" else []
    elif method == "account.authenticate.begin":
        assert params == {"kind":"gitHub", "method":"web"}
        result = flow
    elif method == "account.authenticate.advance":
        assert params == flow
        if not opened:
            host = "github.com.invalid" if mode == "bad_url" else "github.com"
            url = "https://" + host + "/login/oauth/authorize?client_id=fixture&redirect_uri=http%3A%2F%2F127.0.0.1%3A3456%2Fcallback&state=test&code_challenge=pkce&code_challenge_method=S256"
            result = dict(kind="open-url", url=url)
            opened = True
        elif mode == "cancel":
            time.sleep(8)
            sys.exit(1)
        elif mode == "plaintext":
            result = dict(kind="plaintext-consent-required")
        else:
            (home / "saved").touch()
            result = dict(kind="completed", account=account)
    elif method == "account.authenticate.cancel":
        result = None
    elif method == "session.create":
        assert params["workingDirectory"] == params["configDirectory"]
        assert pathlib.Path(params["workingDirectory"]).samefile(pathlib.Path.cwd())
        assert not params["enableConfigDiscovery"] and params["permissions"]["request"]
        assert params["tools"]["availableTools"] == []
        assert set(params["tools"]["excludedTools"]) == {"builtin:*", "mcp:*", "custom:*"}
        assert params["events"]["streaming"] and not params["extensions"]["enabled"]
        assert not params["hooks"]["enableRepositoryHooks"]
        result = {"sessionId": "test"}
    elif method == "session.account.setActive":
        assert params == {"sessionId":"test", "accountId":"one"}
        active = True
        result = None
    elif method == "session.model.list":
        assert params == {"sessionId":"test"} and (active or mode in ("rules", "shop"))
        result = {"list":[{"id":model},{"id":"blocked","policy":{"state":"disabled"}}]}
    elif method == "session.model.switchTo":
        assert params["sessionId"] == "test" and params["modelId"] == model
        result = {"modelId":model}
    elif method == "session.sendAndWait":
        assert params["sessionId"] == "test"
        prompt = params["prompt"]
        if mode == "shop" and "Create two modules." in prompt and "Previous proposal:" in prompt:
            assert "first.py:1: unexpected value" in prompt and "y = 2" not in prompt
            content = json.dumps({"plan":"Fix the assertion", "changes":[
                {"op":"create","path":"first.py","text":"x = 42\n"}]})
        elif mode == "shop" and "Create two modules." in prompt:
            content = json.dumps({"plan":"Create modules", "changes":[
                {"op":"create","path":"first.py","text":"x = 1\n"},
                {"op":"create","path":"second.py","text":"y = 2\n"}]})
        elif mode == "shop":
            assert "PAGE_SIZE = 20" in prompt and "app.py" in prompt
            if "Why does search stop at 20 products?" in prompt:
                assert "rows[:limit]" in prompt
                content = ("`app.py` passes `PAGE_SIZE = 20` to `catalog.search`. "
                           "`rows[:limit]` keeps the first 20 matches.")
            else:
                assert "Raise the search limit to 50 products." in prompt
                content = json.dumps([
                    {"path":"app.py","old":"PAGE_SIZE = 20","new":"PAGE_SIZE = 50"},
                    {"path":"app.py","old":'term = request.args.get("q", "")',
                     "new":'term = request.args.get("q", "").strip()'}])
        elif mode == "edit":
            repair = ("agent-repair" in prompt or "activity-repair" in prompt) and "Repair request" in prompt
            content = json.dumps([
                {"path":"one.py","old":"pass","new":"x=1"},
                {"path":"one.py","old":"z=0","new":"z=2" if repair else "print(2)"},
                {"path":"two.py","old":"pass","new":"y=3"}])
        elif mode == "rules":
            choice = 999 if "invent" in prompt else 0 if "unsupported" in prompt else 1
            content = json.dumps({"choice":choice,"reason":"Prefer the shared wrapper."})
        else:
            raise AssertionError("sent a prompt without consent")
        remaining = content
        hold = home / "hold-preview"
        if mode == "shop" and hold.exists():
            # In the walkthrough let AppKit capture one real streaming frame.
            first, rest = content.split("}, {", 1)
            delta = dict(type="assistant.message_delta",data={"deltaContent":first + "}"})
            send(dict(method="session.event",params={"sessionId":"test","event":delta}))
            deadline = time.monotonic() + 15
            while hold.exists() and time.monotonic() < deadline:
                time.sleep(0.02)
            remaining = ", {" + rest
        delta = dict(type="assistant.message_delta",data={"deltaContent":remaining})
        send(dict(method="session.event",params={"sessionId":"test","event":delta}))
        result = dict(aborted="agent-interrupt" in prompt,
                      response=dict(type="assistant.message",data={"content":content}))
    else:
        raise AssertionError(method)
    send(dict(id=req["id"],result=result))
