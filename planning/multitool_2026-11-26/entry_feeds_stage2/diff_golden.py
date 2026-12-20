#!/usr/bin/env python3
"""Entry feeds in the plan, Stage 2: the golden diff proof.

Claim: the generation stage of `EntryFeedRule` changes F values only. It
moves no target, no move count, no move type and no intent, and each F
that it changes goes DOWN to the plunge feed or the ramp feed of a rule.

Inputs (made by `every_op_keeps_its_toolpath_g_opgolden` with
`RS_CAM_OPGOLDEN_DUMP_GCODE=<dir>`, once before and once after the stage):

- `<dir>/<op>__<arm>.nc`: the program that the session export door writes;
- `<dir>/<op>__<arm>.moves.tsv`: the rule (`#rule <plunge> <ramp>`) and
  each move (`index`, target, move type, feed, intent) of the case op.

Optional: the golden TOML before and after the bless. Then the script also
asserts that only `moves_hash` and `gcode_hash` changed.

Usage:
  diff_golden.py BEFORE_DIR AFTER_DIR [GOLDEN_BEFORE GOLDEN_AFTER]

Exit 0 when every assertion holds; an AssertionError names the first
break.
"""

import pathlib
import re
import sys
import tomllib

F_WORD = re.compile(r"\s?F(-?[0-9]+(?:\.[0-9]*)?)")
FEED_FIELD = re.compile(r"feed_rate: [^,}]+")
# A rest arm also exports its prior op: a Pocket on a flat fixture, an
# Adaptive3d on a mesh fixture (`common::op_fixtures::case_session`).
PRIOR_ARMS = ("pocket__fresh", "adaptive3d__fresh")
# The post prints F with at most this many decimals; a new F must equal a
# rule feed within half a unit of the last printed digit.
F_TOL = 0.5


def read_moves(path):
    lines = path.read_text().splitlines()
    head = lines[0].split("\t")
    assert head[0] == "#rule", f"{path}: no rule line"
    rule = (float(head[1]), float(head[2]))
    moves = [line.split("\t") for line in lines[1:]]
    return rule, moves


def check_moves(name, before, after, report):
    rule_b, mb = read_moves(before)
    rule_a, ma = read_moves(after)
    assert rule_b == rule_a, f"{name}: the rule changed {rule_b} -> {rule_a}"
    assert len(mb) == len(ma), f"{name}: move count {len(mb)} -> {len(ma)}"
    lowered = 0
    for b, a in zip(mb, ma):
        idx, target_b, type_b, feed_b, intent_b = b
        _, target_a, type_a, feed_a, intent_a = a
        assert target_b == target_a, f"{name} move {idx}: target {target_b} -> {target_a}"
        assert intent_b == intent_a, f"{name} move {idx}: intent {intent_b} -> {intent_a}"
        assert FEED_FIELD.sub("", type_b) == FEED_FIELD.sub("", type_a), (
            f"{name} move {idx}: move type {type_b} -> {type_a}"
        )
        if feed_b == feed_a:
            continue
        fb, fa = float(feed_b), float(feed_a)
        assert fa < fb, f"{name} move {idx}: F went UP {fb} -> {fa}"
        assert fa in rule_a, f"{name} move {idx}: new F {fa} is not the plunge or ramp feed {rule_a}"
        lowered += 1
        report.setdefault(name, {}).setdefault(intent_a, 0)
        report[name][intent_a] += 1
    return rule_a, lowered


def check_program(name, before, after, allowed):
    # A comment line (the K6 warning header names feeds) is compared
    # apart: the script returns the comment lines that only one side has.
    def split(path):
        text = path.read_text().splitlines()
        notes = [t for t in text if t.startswith(("(", ";", "%"))]
        motion = [t for t in text if not t.startswith(("(", ";", "%"))]
        return notes, motion

    nb, lb = split(before)
    na, la = split(after)
    notes = [f"- {t}" for t in nb if t not in na] + [f"+ {t}" for t in na if t not in nb]
    assert len(lb) == len(la), f"{name}.nc: line count {len(lb)} -> {len(la)}"
    modal_b = modal_a = None
    changed = 0
    for n, (b, a) in enumerate(zip(lb, la), start=1):
        assert F_WORD.sub("", b) == F_WORD.sub("", a), (
            f"{name}.nc motion line {n}: a word other than F changed:\n  {b}\n  {a}"
        )
        mb, ma = F_WORD.search(b), F_WORD.search(a)
        if mb:
            modal_b = float(mb.group(1))
        if ma:
            modal_a = float(ma.group(1))
        if not re.match(r"G0?[123]\b", a) or modal_b == modal_a:
            continue
        assert modal_a < modal_b, f"{name}.nc motion line {n}: F went UP {modal_b} -> {modal_a}"
        assert any(abs(modal_a - f) <= F_TOL for f in allowed), (
            f"{name}.nc motion line {n}: new F {modal_a} is not a rule feed {sorted(allowed)}"
        )
        changed += 1
    return changed, notes


def check_golden(before, after):
    gb = tomllib.loads(pathlib.Path(before).read_text())
    ga = tomllib.loads(pathlib.Path(after).read_text())
    assert gb.keys() == ga.keys(), "the golden arm set changed"
    moved = {}
    for arm in gb:
        fields = set(gb[arm]) | set(ga[arm])
        diff = sorted(f for f in fields if gb[arm].get(f) != ga[arm].get(f))
        bad = [f for f in diff if f not in ("moves_hash", "gcode_hash")]
        assert not bad, f"golden {arm}: a field other than a hash moved: {bad}"
        if diff:
            moved[arm] = diff
    return moved


def main():
    before, after = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    names_b = sorted(p.name for p in before.iterdir())
    names_a = sorted(p.name for p in after.iterdir())
    assert names_b == names_a, "the dumped file sets differ"
    arms = sorted(p[: -len(".nc")] for p in names_a if p.endswith(".nc"))
    rules = {}
    report = {}
    moves_lowered = {}
    for arm in arms:
        mv = f"{arm}.moves.tsv"
        if mv in names_a:
            rules[arm], moves_lowered[arm] = check_moves(arm, before / mv, after / mv, report)
    prior = set()
    for p in PRIOR_ARMS:
        prior.update(rules[p])
    program_changed = {}
    notes = {}
    for arm in arms:
        allowed = set(rules.get(arm, ())) | (prior if "rest" in arm else set())
        program_changed[arm], notes[arm] = check_program(
            arm, before / f"{arm}.nc", after / f"{arm}.nc", allowed
        )
    print(f"arms: {len(arms)}; arms with a rule: {len(rules)}")
    print("arms whose moves moved (lowered F count, by intent):")
    for arm in arms:
        if moves_lowered.get(arm):
            by = ", ".join(f"{k} {v}" for k, v in sorted(report[arm].items()))
            print(f"  {arm}: {moves_lowered[arm]} ({by}); rule {rules[arm]}")
    print("arms whose program F changed (motion lines):")
    for arm in arms:
        if program_changed[arm]:
            print(f"  {arm}: {program_changed[arm]}")
    print("comment lines that changed (- before only, + after only):")
    for arm in arms:
        for line in notes[arm]:
            print(f"  {arm}: {line}")
    if len(sys.argv) == 5:
        moved = check_golden(sys.argv[3], sys.argv[4])
        print(f"golden: {len(moved)} arms moved, hash fields only:")
        for arm, fields in sorted(moved.items()):
            print(f"  {arm}: {', '.join(fields)}")
    print("PASS: only F values changed; each changed F went down to a rule feed")


if __name__ == "__main__":
    main()
