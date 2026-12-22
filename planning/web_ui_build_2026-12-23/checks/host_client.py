"""A small client of the web host for the checks. Standard library only."""
import json, struct, time, urllib.error, urllib.request
from array import array

BASE = "http://127.0.0.1:8770"


def http(path, body=None, headers=None):
    data = None if body is None else json.dumps(body).encode()
    req = urllib.request.Request(BASE + path, data=data, headers={"content-type": "application/json", **(headers or {})})
    try:
        with urllib.request.urlopen(req, timeout=280) as r:
            return r.status, r.read()
    except urllib.error.HTTPError as e:
        return e.code, e.read()


def state():
    return json.loads(http("/api/state")[1])


def tool(name, args=None, **more):
    code, raw = http(f"/api/tool/{name}", {"args": args or {}, **more})
    return code, json.loads(raw)


def ok(name, args=None, **more):
    code, answer = tool(name, args, **more)
    assert code < 300 and answer["ok"], (name, code, str(answer)[:400])
    return answer["result"]


def bulk(path, body=None):
    code, raw = http(path, body)
    if code != 200:
        return code, json.loads(raw), {}
    magic, n = struct.unpack_from("<II", raw)
    assert magic == 0x31435352
    head = json.loads(raw[8 : 8 + n])
    out = {}
    for name, a in head["arrays"].items():
        start = 8 + n + a["offset"]
        assert start % 4 == 0
        size = 1 if a["type"] == "u8" else 4
        assert start + a["len"] * size <= len(raw)
        v = array({"f32": "f", "u32": "I", "u8": "B"}[a["type"]])
        v.frombytes(raw[start : start + a["len"] * size])
        out[name] = v
    return code, head["meta"], out


def until(test, seconds=240, step=0.2):
    end = time.time() + seconds
    while time.time() < end:
        s = state()
        if test(s):
            return s
        time.sleep(step)
    raise AssertionError("time is over: " + json.dumps(state()["jobs"])[:500])


def idle(s):
    return s["jobs"]["plan"] is None and not any(l["active"] or l["queued"] for l in s["jobs"]["lanes"])
