#!/usr/bin/env python3
"""PreToolUse hook for Bash: refuse the commands that the machine rules forbid.

The rules come from `planning/sim_perf_2026-12-09/HANDOVER.md` section 4 and
from the root `CLAUDE.md`. Two concurrent builds have crashed this machine,
and a full core test build fills the disk.

Override: put `RS_CAM_GUARD=off` in front of the command. Only the operator
or the lead uses it, for one command, with a stated reason.

Test: `python3 .claude/hooks/guard_bash.py --self-test`.
"""
import json
import re
import sys

CARGO_BUILD_VERBS = {"build", "test", "check", "clippy", "run", "bench", "doc", "rustc", "nextest"}
WRAPPERS = {"timeout", "nice", "command", "time", "env", "exec", "nohup", "stdbuf", "ionice"}


def strip_text(cmd: str) -> str:
    """Remove here-document bodies and quoted strings: they are text, not commands."""
    out, lines, i = [], cmd.split("\n"), 0
    while i < len(lines):
        line = lines[i]
        out.append(line)
        m = re.search(r"<<-?\s*['\"]?(\w+)['\"]?", line)
        if m:
            tag = m.group(1)
            i += 1
            while i < len(lines) and lines[i].strip() != tag:
                i += 1
        i += 1
    text = "\n".join(out)
    text = re.sub(r"'[^']*'", "''", text)
    text = re.sub(r'"(?:[^"\\]|\\.)*"', '""', text)
    return text


def simple_commands(text: str):
    for part in re.split(r"&&|\|\||[;|\n&]|\$\(|`|\(|\)", text):
        words = part.split()
        while words:
            w = words[0]
            if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*=.*", w):
                words = words[1:]
            elif w in WRAPPERS:
                words = words[1:]
                while words and (words[0].startswith("-") or re.fullmatch(r"[0-9.]+[smhd]?", words[0])):
                    words = words[1:]
            else:
                break
        if words:
            yield words


def cargo_rule(args, via_lane: bool):
    if not args:
        return None
    verb, rest = args[0], args[1:]
    if verb == "clean":
        return "`cargo clean` is forbidden: use `cargo sweep --time 2` (dry run first)."
    if verb == "fmt" and "--all" in rest and "--check" not in rest:
        return "`cargo fmt --all` in write mode is forbidden: it formats the files of other sessions. Use `rustfmt --edition 2024 <file>`."
    if verb in CARGO_BUILD_VERBS and not via_lane:
        return f"Run `cargo {verb}` through `scripts/cargo_lane.sh {verb} ...`: one build at a time on this machine."
    if verb == "build" and "--tests" in rest:
        return "`cargo build --tests` builds every test binary and fills the disk. Build one target."
    if verb == "test":
        pkgs = [rest[i + 1] for i, a in enumerate(rest[:-1]) if a in ("-p", "--package")]
        pkgs += [a.split("=", 1)[1] for a in rest if a.startswith("--package=")]
        if not pkgs or "--workspace" in rest:
            return "A workspace-wide `cargo test` can loop in this repository. Name one crate with `-p`."
        before = rest[: rest.index("--")] if "--" in rest else rest
        scoped = any(a in ("--lib", "--test", "--bench", "--doc", "--bin", "--example") or a.startswith("--test=") for a in before)
        if "rs_cam_core" in pkgs and not scoped:
            return ("`cargo test -p rs_cam_core` with no `--lib` or `--test` builds about 400 test binaries "
                    "(40 GB). Add `--lib` or `--test <name>`. The full gate needs the operator and `RS_CAM_GUARD=off`.")
    return None


def git_rule(args):
    args = [a for a in args if not a.startswith("-C") and a != "--no-pager"]
    if not args:
        return None
    verb, rest = args[0], args[1:]
    tree_wide = "This is a shared checkout: no tree-wide git write. "
    if verb in ("stash", "clean"):
        return tree_wide + f"`git {verb}` is forbidden."
    if verb == "reset":
        return tree_wide + "`git reset` is forbidden. Restore one path with `git checkout HEAD -- <path>`."
    if verb == "add" and any(a in ("-A", "--all", ".", "-u") for a in rest):
        return tree_wide + "Use `git add -- <paths>`."
    if verb == "commit":
        flags = rest[: rest.index("--")] if "--" in rest else rest
        if any(re.fullmatch(r"-[a-zA-Z]*a[a-zA-Z]*", a) or a == "--all" for a in flags):
            return tree_wide + "Use `git commit -- <paths>`."
    if verb in ("checkout", "restore") and any(a == "." for a in rest):
        return tree_wide + f"`git {verb} .` is forbidden. Name the paths."
    return None


def verdict(cmd: str):
    text = strip_text(cmd)
    if re.search(r"(^|\s)RS_CAM_GUARD=off(\s|$)", text):
        return None
    for words in simple_commands(text):
        head = words[0].rsplit("/", 1)[-1]
        if head in ("pkill", "killall"):
            return f"`{head}` is forbidden: it can stop the job of another session. Stop your own job by its PID."
        if head == "pgrep" and any(re.fullmatch(r"-[a-zA-Z]*f[a-zA-Z]*", a) or a == "--full" for a in words[1:]):
            return "`pgrep -f` matches its own shell. Use `pgrep -x <name>`."
        if head == "cargo":
            args = [a for a in words[1:] if not a.startswith("+")]
            reason = cargo_rule(args, via_lane=False)
        elif head == "cargo_lane.sh":
            reason = cargo_rule(words[1:], via_lane=True)
        elif head == "git":
            reason = git_rule(words[1:])
        else:
            reason = None
        if reason:
            return reason
    return None


SELF_TEST = [
    ("cargo test -p rs_cam_core --lib", True),
    ("cargo build", True),
    ("CARGO_LANE_SLOTS=1 timeout 900 scripts/cargo_lane.sh test -p rs_cam_core -q --lib -j 4", False),
    ("CARGO_LANE_SLOTS=1 timeout 900 scripts/cargo_lane.sh test -p rs_cam_core -q -j 4 --test swept_stamping_s1", False),
    ("CARGO_LANE_SLOTS=1 scripts/cargo_lane.sh test -p rs_cam_core --features heavy-tests --no-fail-fast -- -q", True),
    ("scripts/cargo_lane.sh test -p rs_cam_core -- --test-threads 2", True),
    ("RS_CAM_GUARD=off scripts/cargo_lane.sh test -p rs_cam_core --no-fail-fast", False),
    ("scripts/cargo_lane.sh test -p rs_cam_viz -q --lib -j 2 -- --test-threads 2", False),
    ("scripts/cargo_lane.sh test -p rs_cam_cli -q -j 4", False),
    ("scripts/cargo_lane.sh test -q", True),
    ("scripts/cargo_lane.sh test --workspace -p rs_cam_cli", True),
    ("scripts/cargo_lane.sh build --tests", True),
    ("scripts/cargo_lane.sh clean", True),
    ("cargo clean", True),
    ("cargo sweep --time 2 --dry-run", False),
    ("cargo fmt --all", True),
    ("cargo fmt --all -- --check", False),
    ("scripts/cargo_lane.sh fmt -p rs_cam_core -- --check", False),
    ("scripts/cargo_lane.sh clippy --workspace --all-targets -j 4 -- -D warnings", False),
    ("cd /x && cargo check -p rs_cam_core", True),
    ("pkill rustc", True),
    ("pgrep -af cargo", True),
    ("pgrep -x cargo; pgrep -a rs_cam_gui", False),
    ("git stash", True),
    ("git reset --hard HEAD", True),
    ("git clean -fd", True),
    ("git add -A", True),
    ("git add .", True),
    ("git add -- crates/a.rs planning/b.md", False),
    ("git commit -am x", True),
    ("git commit -q -m 'cargo test and git stash in a message' -- a.rs", False),
    ("git checkout .", True),
    ("git checkout HEAD -- crates/a.rs", False),
    ("git status --short -- crates/", False),
    ("cat > f.md <<'EOF'\ncargo clean\ngit stash\nEOF", False),
    ("echo \"pkill is forbidden\"", False),
    ("rg -n 'cargo test' planning/", False),
]


def main():
    if "--self-test" in sys.argv:
        bad = [(c, want, verdict(c)) for c, want in SELF_TEST if (verdict(c) is not None) != want]
        for c, want, got in bad:
            print(f"FAIL want_deny={want} got={got!r}: {c}")
        print(f"{len(SELF_TEST) - len(bad)} of {len(SELF_TEST)} cases pass")
        sys.exit(1 if bad else 0)
    try:
        cmd = json.load(sys.stdin).get("tool_input", {}).get("command", "")
    except (ValueError, AttributeError):
        sys.exit(0)
    reason = verdict(cmd) if isinstance(cmd, str) else None
    if reason:
        print("rs_cam guard: " + reason, file=sys.stderr)
        sys.exit(2)
    sys.exit(0)


if __name__ == "__main__":
    main()
