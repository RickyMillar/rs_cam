#!/usr/bin/env python3
"""Entry feeds in the plan, Stage 4: the golden diff proof of two arms.

A copy of `../entry_feeds_stage2/diff_golden.py`, cut to the arms that
Stage 4 moves (lead ruling 2, 2026-12-20).

Claim: Stage 4 (feedopt reads `EntryFeedRule` before `smooth_feed_rates`)
changes F values only. It moves no target, no move count, no move type and
no intent, and each F that it changes goes DOWN.

Difference from the Stage 2 script: Stage 2 asserts that each new F equals
the plunge feed or the ramp feed of the rule. In Stage 4 the rule limit
enters the feed smoothing, so the moves after an entry climb from the rule
feed at the ramp rate. Their new F lies between the rule feed and the old
F. This script asserts only that each changed F goes down. It also prints
the lowest and the highest new F of each arm.

Inputs (made by `every_op_keeps_its_toolpath_g_opgolden` with
`RS_CAM_OPGOLDEN_DUMP_GCODE=<dir>`, once before and once after the stage):

- `<dir>/<op>__<arm>.nc` and `<dir>/<op>__<arm>.moves.tsv`.

Usage:
  diff_golden_stage4.py BEFORE_DIR AFTER_DIR GOLDEN_BEFORE GOLDEN_AFTER ARM..

Exit 0 when every assertion holds; an AssertionError names the first
break.
"""

import pathlib
import re
import sys
import tomllib

F_WORD = re.compile(r"\s?F(-?[0-9]+(?:\.[0-9]*)?)")
FEED_FIELD = re.compile(r"feed_rate: [^,}]+")


def read_moves(path):
    lines = path.read_text().splitlines()
    head = lines[0].split("\t")
    assert head[0] == "#rule", f"{path}: no rule line"
    rule = (float(head[1]), float(head[2]))
    moves = [line.split("\t") for line in lines[1:]]
    return rule, moves


def check_moves(name, before, after):
    rule_b, mb = read_moves(before)
    rule_a, ma = read_moves(after)
    assert rule_b == rule_a, f"{name}: the rule changed {rule_b} -> {rule_a}"
    assert len(mb) == len(ma), f"{name}: move count {len(mb)} -> {len(ma)}"
    by_intent = {}
    new_feeds = []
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
        assert fa >= min(rule_a) - 1e-9, (
            f"{name} move {idx}: new F {fa} is below the lowest rule feed {rule_a}"
        )
        by_intent[intent_a] = by_intent.get(intent_a, 0) + 1
        new_feeds.append(fa)
    return rule_a, by_intent, new_feeds


def check_program(name, before, after):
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
        changed += 1
    return changed, notes


def check_golden(before, after, arms):
    gb = tomllib.loads(pathlib.Path(before).read_text())
    ga = tomllib.loads(pathlib.Path(after).read_text())
    assert gb.keys() == ga.keys(), "the golden arm set changed"
    moved = {}
    for arm in gb:
        fields = set(gb[arm]) | set(ga[arm])
        diff = sorted(f for f in fields if gb[arm].get(f) != ga[arm].get(f))
        if not diff:
            continue
        assert arm in arms, f"golden {arm}: an arm outside {sorted(arms)} moved: {diff}"
        bad = [f for f in diff if f not in ("moves_hash", "gcode_hash")]
        assert not bad, f"golden {arm}: a field other than a hash moved: {bad}"
        moved[arm] = diff
    return moved


def main():
    before, after = pathlib.Path(sys.argv[1]), pathlib.Path(sys.argv[2])
    golden_b, golden_a = sys.argv[3], sys.argv[4]
    arms = sys.argv[5:]
    assert arms, "name at least one arm (<op>__<arm>)"
    for arm in arms:
        rule, by_intent, new_feeds = check_moves(
            arm, before / f"{arm}.moves.tsv", after / f"{arm}.moves.tsv"
        )
        assert new_feeds, f"{arm}: no F changed"
        changed, notes = check_program(arm, before / f"{arm}.nc", after / f"{arm}.nc")
        by = ", ".join(f"{k} {v}" for k, v in sorted(by_intent.items()))
        print(f"{arm}: rule {rule}")
        print(f"  moves with a lower F: {len(new_feeds)} ({by})")
        print(f"  new F range: {min(new_feeds):.4f} .. {max(new_feeds):.4f}")
        print(f"  program motion lines with a lower modal F: {changed}")
        for line in notes:
            print(f"  comment line: {line}")
    golden_arms = {a.replace("__", "/") for a in arms}
    moved = check_golden(golden_b, golden_a, golden_arms)
    print(f"golden: {len(moved)} arms moved, hash fields only:")
    for arm, fields in sorted(moved.items()):
        print(f"  {arm}: {', '.join(fields)}")
    print("PASS: only F values changed; each changed F went down")


if __name__ == "__main__":
    main()
