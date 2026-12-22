#!/usr/bin/env python3
"""Check the web UI audit against the code.

Read areas/*.md, parse each JSONL row, and report: bad rows, false
citations, and what no row names (source files, AppEvent variants, registry
rows, direct session reads). Run: python3 planning/web_ui_audit_2026-12-22/check_audit.py
"""
import collections, json, pathlib, re, sys

HERE = pathlib.Path(__file__).resolve().parent
REPO = HERE.parents[1]
VIZ = REPO / "crates/rs_cam_viz/src"
NEED = {
    "surface": ["id", "name", "kind", "opens_from", "purpose", "states", "size"],
    "act": ["surface", "label", "input", "writes", "undo", "continuous"],
    "read": ["surface", "data", "source", "type", "bulk", "when", "query"],
    "rule": ["surface", "rule", "owner", "kind", "sentry"],
    "hard": ["surface", "what", "why"],
}
LEGAL = {
    ("rule", "owner"): {"core", "viz_state", "viz_controller", "viz_ui"},
    ("read", "bulk"): {"small", "list", "bulk"},
    ("read", "when"): {"frame", "change", "demand", "hover"},
    ("surface", "size"): {"S", "M", "L"},
}
FENCE = re.compile(r"```jsonl\n(.*?)\n```", re.S)


def resolve(cite):
    path = cite.rsplit(":", 1)[0]
    for root in (VIZ, REPO, REPO / "crates", REPO / "crates/rs_cam_viz"):
        if (root / path).is_file():
            return root / path
    return None


def enum_variants(path, name):
    text = path.read_text()
    body = text[text.index(f"pub enum {name} {{"):]
    body = body[: body.index("\n}\n")]
    return set(re.findall(r"^    ([A-Z]\w+)\s*[,({]", body, re.M))


def registry(path, macro):
    text = path.read_text()
    body = text[text.index(f"macro_rules! {macro}"):]
    body = body[: body.index("\n}\n")]
    return re.findall(r"\(\s*(Command|Query|Job|UiCommand|UiQuery)\s*,\s*(\w+)\s*,", body)


def main():
    rows, bad, cited, uncovered = [], [], set(), ""
    lengths = {}
    for md in sorted((HERE / "areas").glob("A*.md")):
        text = md.read_text()
        blocks = FENCE.findall(text)
        if not blocks:
            bad.append(f"{md.name}: no jsonl block")
        uncovered += text.split("## Not covered", 1)[-1] if "## Not covered" in text else ""
        for n, line in enumerate("\n".join(blocks).splitlines(), 1):
            if not line.strip():
                continue
            try:
                row = json.loads(line)
            except json.JSONDecodeError as err:
                bad.append(f"{md.name} row {n}: {err}")
                continue
            row["area"] = md.stem
            missing = [k for k in NEED.get(row.get("t"), ["?"]) if k not in row]
            if missing:
                bad.append(f"{md.name} row {n} ({row.get('t')}): missing {missing}")
            for key, legal in LEGAL.items():
                kind, field = key
                if row.get("t") == kind and row.get(field) not in legal:
                    bad.append(f"{md.name} row {n}: {field} = {row.get(field)!r}")
            for cite in row.get("src") or []:
                found = resolve(str(cite))
                if found is None:
                    bad.append(f"{md.name} row {n}: no file {cite}")
                    continue
                cited.add(found)
                if found not in lengths:
                    lengths[found] = len(found.read_text(errors="ignore").splitlines())
                m = re.search(r":(\d+)", str(cite))
                if m and int(m.group(1)) > lengths[found]:
                    bad.append(f"{md.name} row {n}: past the end {cite}")
            if not row.get("src"):
                bad.append(f"{md.name} row {n}: no src")
            rows.append(row)

    table = collections.defaultdict(collections.Counter)
    for r in rows:
        table[r["area"]][r.get("t")] += 1
    for area, c in sorted(table.items()):
        print(area, dict(c))
    print("TOTAL", dict(sum(table.values(), collections.Counter())))
    print("rule owners", dict(collections.Counter(r["owner"] for r in rows if r.get("t") == "rule" and "owner" in r)))

    writes = "\n".join(json.dumps(r) for r in rows if r.get("t") == "act")
    reads = "\n".join(json.dumps(r) for r in rows if r.get("t") == "read")
    every = "\n".join(json.dumps(r) for r in rows)

    def gap(title, names, hay):
        lost = sorted(n for n in names if not re.search(rf"\b{re.escape(n)}\b", hay))
        print(f"\n{title}: {len(names) - len(lost)}/{len(names)} named")
        if lost:
            print("  not named:", ", ".join(lost))

    gap("AppEvent variants in act rows", enum_variants(VIZ / "ui/mod.rs", "AppEvent"), writes)
    core = registry(REPO / "crates/rs_cam_core/src/session/command.rs", "for_each_command")
    view = registry(VIZ / "ui_command.rs", "for_each_ui_command")
    gap("core registry rows", {n for _, n in core}, every)
    gap("view registry rows", {n for _, n in view}, every)
    methods = set()
    for d in ("ui", "app", "state", "controller"):
        for f in (VIZ / d).rglob("*.rs"):
            if "test" not in f.name:
                methods |= set(re.findall(r"session(?:\(\))?\s*\.([a-z_]+)\(", f.read_text()))
    gap("direct session methods in read rows", methods, reads)

    source = [f for f in VIZ.rglob("*.rs") if "test" not in str(f.relative_to(VIZ))]
    lost = [str(f.relative_to(VIZ)) for f in source if f not in cited]
    silent = [f for f in lost if f.rsplit("/", 1)[-1] not in uncovered]
    print(f"\nsource files cited: {len(source) - len(lost)}/{len(source)}; not cited and not admitted: {len(silent)}")
    for f in sorted(silent):
        print("  ", f)
    print(f"\nbad rows or citations: {len(bad)}")
    for b in bad[:60]:
        print("  ", b)
    return 1 if bad or silent else 0


if __name__ == "__main__":
    sys.exit(main())
