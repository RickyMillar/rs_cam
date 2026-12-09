# Token-efficiency review, 2026-12-10

Scope: read-only review. No cargo command ran. This file is the only file
that the review wrote.

Marks: **[M]** measured today. **[E]** estimated from measured values.
**[D]** the official Claude Code documentation says it (fetched 2026-12-10,
`code.claude.com/docs/en/<page>.md`). **[I]** my inference; not verified.

Token counts: the task asks for 4 characters per token. That value is
approximate. The transcripts give a calibration: one subagent start holds
about 113,000 characters and the API reports 46,892 tokens [M]. That is
about 2.4 characters per token. Multiply each "tokens at 4 c/t" value by
about 1.5 to get the real count [E].

## 1. Verdict

Yes, there is a gain. Most of it is not in the instruction files.

- The cost of a session is the context size multiplied by the number of API
  requests. Each request reads the full context again.
- Session `ce846d39` (2026-11-11 to 2026-12-07): the 107 subagents made
  15,861 requests and read 5.51 billion prompt tokens. The lead made 2,728
  requests and read 0.92 billion [M]. The CLI records 2,173 USD for the part
  after 2026-11-14 (3.38 billion cache-read tokens; my transcript sum for the
  same period is 3.36 billion) [M].
- The fixed start (system prompt, tool schemas, skill list, `CLAUDE.md`,
  `MEMORY.md`) is 45,000 to 53,000 tokens for a subagent and 68,000 to 72,000
  for the lead [M]. It is 15 % to 22 % of the subagent prompt tokens and 20 %
  to 36 % of the lead prompt tokens [M].
- About half of the fixed start has no use in this project. Its removal
  saves about 17,000 tokens at 4 c/t (about 25,000 real) in each request [E].
- For each session: 8 % to 12 % of the prompt tokens of a session such as the
  current one [E].
- For each subagent launch: 1.1 M to 1.7 M cache-read tokens at the current
  median of 67 requests, and 2.0 M to 3.0 M at the November median of 120
  [E]. The launch also writes about 25,000 fewer tokens to the cache [E].
- The other 78 % to 85 % is context growth: search output, file reads, design
  documents, nested `CLAUDE.md` files and the output of the agent [M].
  Shorter agents, a lower compaction window and narrower reads decrease it.
- The advisor is a second cost. Each advisor call sends the full transcript
  as uncached input: 213,000 tokens for each call on average in the current
  session [M].
- Repeated brief text, cargo output and `git status` output are small. They
  give no important token saving [M].

## 2. The two configuration roots

- `CLAUDE_CONFIG_DIR=/home/ricky/.claude-personal` in this session [M]. This
  root is active: `settings.json` (628 bytes), `.claude.json` (user and
  project MCP servers), `plugins/`, `skills/synced/`, the auto-memory.
- `~/.claude` is not the active root. Its `settings.json` (21,212 bytes, 398
  allow rules, 8 hook scripts, the `sysml` server), `.mcp.json` (`jlc`),
  `skills/` (5 folders), `agents/` (1), `commands/` (1) and `contexts/` (4)
  do not show in the skill list or the tool list of this session [M].
- One file of `~/.claude` loads: `~/.claude/CLAUDE.md`. The transcript marks
  it as type `Project` [M]. The cause: `/home/ricky` is an ancestor folder of
  the repository, and ancestor `CLAUDE.md` files load at launch [D, memory].
- The three active settings files (`~/.claude-personal/settings.json`,
  `.claude/settings.json`, `.claude/settings.local.json`) have no `hooks`
  key [M]. One enabled plugin, `ralph-loop`, carries a `hooks/hooks.json`
  [M]. No hook enforces a project rule.

## 3. What loads before the first word

Source: the `attachment` and `api-request-shape` records of session
`44204820` (CLI 2.1.340). All sizes are characters [M]. The "tokens" column
is characters divided by 4 (approximate).

| Part | Root or source | Characters | Tokens at 4 c/t | Lead | Subagent |
|---|---|---:|---:|---|---|
| System prompt | CLI | 17,531 lead; 3,158 subagent | 4,383; 790 | yes | yes |
| Tool schemas that load in full | CLI + MCP | 54,492 lead; 34,849 subagent | 13,623; 8,712 | yes | yes |
| of which `claude-artifacts`, 7 tools | MCP server | 18,857 | 4,714 | yes | yes |
| Deferred tool names, 212 names | MCP + CLI | 7,625 to 7,886 | 1,940 | yes | yes |
| Skill list, 51 skills | plugins, account, CLI, `.claude/skills` | 23,425 | 5,856 | yes | yes |
| of which the 4 project skills | `.claude/skills` | 449 | 112 | | |
| of which `anthropic-skills:*`, 13 skills | account (`skills/synced`) | 9,502 | 2,376 | | |
| of which `plugin-dev:*`, 8 skills | `~/.claude-personal` plugin | 3,283 | 821 | | |
| `~/.claude/CLAUDE.md` (38 lines, 1,693 bytes) | `~/.claude`, as ancestor | 1,686 | 422 | yes | yes |
| `CLAUDE.md` of the repository (120 lines, 6,135 bytes) | repository | 6,128 | 1,532 | yes | yes |
| `MEMORY.md` (125 lines, 23,807 bytes) | `~/.claude-personal` | 23,500 | 5,875 | yes | yes |
| Agent type list, 12 types | CLI + plugins + `.claude/agents` | 8,782 | 2,196 | yes | yes |
| of which 3 `plugin-dev:*` agents | plugin | 3,676 | 919 | | |
| MCP server instructions, 10 servers | MCP | 9,910 | 2,478 | yes | yes |
| of which `claude-artifacts` | MCP | 3,392 | 848 | | |
| Git status snapshot | CLI | 2,785 to 3,358 | 770 | yes | yes |
| Sum without the brief | | about 155,000 lead; about 122,000 subagent | 38,800; 30,600 | | |
| First request, from API usage | | | 67,646 to 71,924 lead; 45,449 to 52,749 subagent (real tokens) | | |

Notes on the table:

- The documentation says that a subagent does not get the auto-memory of the
  main conversation [D, sub-agents]. The transcripts contradict that: all 20
  subagents of the current session got `MEMORY.md` (type `AutoMem`, 23,500
  characters) at start [M].
- `MEMORY.md` is 1,193 bytes under the load limit. The limit is "the first
  200 lines or 25KB of `MEMORY.md`, whichever comes first" [D, memory]. About
  five more entries make the file lose its end silently [E].
- 41 of the 74 `project_*` lines of `MEMORY.md` carry a done word (COMPLETE,
  CLOSED, RESOLVED, LANDED, MERGED, FIXED, DONE, CULLED, REMOVED); they are
  8,014 characters [M]. 23 lines carry COMPLETE, CLOSED or RESOLVED [M]. The
  51 `feedback_*` lines are 9,648 characters [M]. One line (the `cp -i
  alias` entry) holds a second entry inside it [M].
- Memory files beside the index: 126 files, 659,139 bytes [M]. 23 state in
  their first 12 lines that the subject is complete, closed or superseded
  [M]. They do not load at start; the documentation lists only `MEMORY.md`
  [D, I]. The five largest are 27 KB to 43 KB each [M]; one read of such a
  file costs more than the full index.
- MCP servers [M]: `rs-cam` (`.mcp.json`, 107 tools + 3 proxy tools when the
  GUI is up; names only), `rs-cam-capped` (project entry in
  `~/.claude-personal/.claude.json`; the same proxy a second time),
  `socraticode` 26, `freecad` 18, `load-disaggregation` 16,
  `claude-in-chrome` 20, `claude-artifacts` 41 (7 in full, 34 names),
  account connectors (Gmail 31, Strava 14, Claude Docs 8, Indeed 4, six
  servers with 2 login tools each), `easel` 1. `nz-akahu` and
  `nz-akahu-partner` fail to connect in each session. Tool search defers all
  of them except the 7 `claude-artifacts` tools. Deferred loading is the
  default [D, mcp].
- `.mcp.json` sets `"directTools": false`. The documentation does not name
  this key; it names `alwaysLoad` [D, mcp].
- `.claude/skills`: 5 skills, 22,579 bytes; `dev` sets
  `disable-model-invocation: true`, so its description does not load [M, D].
  `.claude/agents`: `cam-navigator` and `sim-diagnostics`. No
  `.claude/commands`. `.claude/settings.json` enables one plugin
  (`code-review`). `~/.claude-personal/settings.json` enables six plugins:
  `atomic-agents`, `ralph-loop`, `claude-md-management`, `plugin-dev`,
  `skill-creator`, `frontend-design` [M].

## 4. What loads on demand

Nested `CLAUDE.md` files: 48 files, 2,068 lines, 299,818 bytes [M]. A nested
file loads when the agent reads or edits a file in that folder [D, memory];
the transcripts show it as `nested_memory` records [M].

- 41 of the 48 are folder files under a `src/` folder. 35 of them are 40
  lines or fewer. 6 are longer: `diagnostics` 47, `gcode` 45, `ui` 43,
  `machine` 42, `ops` 41, `app` 41 [M].
- The line rule does not limit the size. 13 files are larger than 8,000
  bytes [M]:

| File | Bytes | Lines | Longest line |
|---|---:|---:|---:|
| `crates/rs_cam_core/src/feeds/CLAUDE.md` | 28,433 | 40 | 3,098 |
| `crates/rs_cam_core/src/adaptive3d/CLAUDE.md` | 17,006 | 40 | 7,355 |
| `crates/rs_cam_core/src/limits/CLAUDE.md` | 16,042 | 40 | 3,192 |
| `crates/rs_cam_core/src/dressup/CLAUDE.md` | 13,941 | 39 | 1,974 |
| `crates/rs_cam_core/src/session/CLAUDE.md` | 13,731 | 34 | 1,670 |
| `crates/rs_cam_core/src/compute/CLAUDE.md` | 13,511 | 40 | 1,734 |
| `crates/rs_cam_viz/src/ui/properties/CLAUDE.md` | 13,245 | 37 | 2,019 |
| `crates/rs_cam_core/src/tool_load/CLAUDE.md` | 13,001 | 37 | 2,703 |
| `crates/rs_cam_mcp/CLAUDE.md` | 9,982 | 115 | 417 |
| `crates/rs_cam_core/src/selection/CLAUDE.md` | 9,941 | 40 | 2,175 |
| `crates/rs_cam_core/src/ops/CLAUDE.md` | 8,429 | 41 | 1,593 |
| `crates/rs_cam_cli/CLAUDE.md` | 8,419 | 91 | 1,231 |
| `crates/rs_cam_viz/src/ui/feeds/CLAUDE.md` | 8,045 | 38 | 1,924 |

- The other 35 files are 945 to 6,787 bytes each [M].
- Load for each subagent: median 27,448 characters, 90th percentile 107,373,
  maximum 109,573 (current session); median 27,929 and maximum 132,590 in the
  November session [M].
- Repetition of parent content is low. `cargo_lane` is in 1 file,
  `expect(lint` in 2, `wildcard_enum_match_arm` in 2,
  `ProjectSession::apply` in 2 [M].
- A nested file does not come back after a compaction until the agent works
  in the folder again [D, memory].

## 5. Findings, ordered by tokens

Reference totals [M]:

| Session | Who | Requests | Prompt tokens | Mean context | Fixed-start share |
|---|---|---:|---:|---:|---:|
| `ce846d39` (11-12 to 12-08) | lead | 2,728 | 915.6 M | 335,623 | 20.2 % |
| `ce846d39` | 107 subagents | 15,861 | 5,514.5 M | 347,674 | 15.2 % |
| `44204820` (current) | lead | 189 | 38.0 M | 201,314 | 35.7 % |
| `44204820` | 20 subagents | 1,586 | 333.4 M | 210,232 | 21.7 % |

Check of the instrument: `.claude.json` records 3,377 M cache-read tokens
and 2,173 USD for the process that started on 2026-11-14 (`lastStartTime`)
[M]. The transcript sum of `ce846d39` after that time is 3,357 M: a
difference of 0.6 % [M]. The transcript sum for the full session is 6,302 M
cache-read tokens [M]. By proportion the full session cost about 4,000 USD
[E]. Cache writes are about 2 % of the subagent prompt tokens [M].

### F1. Context growth in long subagents

- Measured: a subagent makes 120 requests at the median (90th percentile
  300, maximum 449) in the November session and 67 (206, 218) in the current
  one. In November 86 of 107 subagents went over 200,000 tokens and 36 over
  500,000; the maximum was 961,457 and no subagent compacted. In the current
  session the maximum is 366,702 and 4 compactions occurred [M]. The
  default compaction window on a 1M model is 400K [D, model-config].
- Measured growth for each request in the current session: about 4,070
  characters of tool results and about 900 output tokens [M].
- Change: (a) set `autoCompactWindow` in a project agent definition; the
  field exists in the subagent frontmatter [D, sub-agents]. (b) Give one
  stage to one agent. The largest agent of the current session ("Implement
  P2 plan carve") made 204 requests; `P_REPORT.md` has two stages, and I
  did not check that one agent did both [I]. (c) Set `maxTurns` as a stop
  [D, sub-agents].
- Estimated saving: cost is requests multiplied by mean context. If the mean
  context of an implementer falls from 210,000 to 150,000 tokens, the
  subagent prompt tokens fall by about 29 % (about 95 M tokens in a session
  such as the current one) [E]. No trial supports the 150,000 value.
- Risk: a compaction drops detail and nested `CLAUDE.md` files; a new agent
  must read the files again. A window that is too small costs more than it
  saves.
- Effort: M.

### F2. The fixed start: parts with no use in this project

- Measured: see section 3. Parts that this project does not use:
  `claude-artifacts` (18,857 schemas + 3,392 instructions + 1,229 names),
  13 `anthropic-skills` (9,502), `plugin-dev` (3,283 skills + 3,676 agents),
  other plugin and CLI skills with no use here (about 4,000) [E],
  account connectors (about 2,700 names + about 2,950 instructions),
  `freecad`, `load-disaggregation`, `claude-in-chrome`, `easel` (about 1,900
  names + about 2,700 instructions), `MEMORY.md` lines that can go (about
  15,000 [E]; 8,014 of them carry a done word [M]). Sum: about 67,000
  characters [E, from measured parts].
- Change:
  1. Set the unused plugins to `false` under `enabledPlugins` in
     `.claude/settings.local.json` [D, settings-reference].
  2. Hide skills with `skillOverrides` value `"off"`, or set
     `disableBundledSkills` [D, skills, settings-reference].
  3. Set `disableClaudeAiConnectors` (or `ENABLE_CLAUDEAI_MCP_SERVERS=false`)
     for this profile [D, env-vars].
  4. Disable `freecad`, `load-disaggregation`, `nz-akahu`,
     `nz-akahu-partner` and `rs-cam-capped` for this project with `/mcp`
     [D, mcp]. I did not find the source of `claude-artifacts`; `/mcp`
     probably disables it also [I].
  5. Prune `MEMORY.md` (F5).
- Estimated saving: about 17,000 tokens at 4 c/t (about 25,000 real) for each
  request, lead and subagent. Current session: 27 M to 40 M of 333 M subagent
  tokens (8 % to 12 %) and 3 M to 5 M of 38 M lead tokens [E]. November
  session: 270 M to 400 M of 5,514 M (5 % to 7 %) [E]. Each subagent launch
  also writes about 25,000 fewer tokens to the cache [E].
- Risk: low. The operator preference "explain a model as an interactive HTML
  page" can use `claude-artifacts`; keep it if the pages go there and not to
  a file. A disabled skill is not available until it is enabled again.
- Effort: S.

### F3. The advisor reads the full transcript as uncached input

- Measured: `~/.claude-personal/settings.json` sets `advisorModel`. Each
  advisor call is a separate usage record with `cache_read_input_tokens: 0`.
  Current session: 30 calls in subagents, 6.40 M uncached input tokens (mean
  213,000) and 374,487 output tokens; 2 calls in the lead, 367,138 tokens.
  November session: 195 calls in subagents, 59.1 M uncached input tokens;
  23 calls in the lead, 5.1 M [M].
- The documentation says only that a cache read is billed "below the
  standard input rate" [D, prompt-caching]. If a cache read costs one tenth
  of an uncached token [I], the advisor input of the current session equals
  about 64 M cache-read tokens: about 19 % on top of the 327.5 M that the
  subagents read [E].
- Change: tell implementer agents to call the advisor one time, before the
  first edit (the context is small then), and not before the final report.
  The lead reads the full diff and runs the gates in any case (HANDOVER
  section 5). I found no documentation for an agent-level advisor switch [I].
- Estimated saving: about half of the advisor input, 3 M uncached tokens in a
  session such as the current one [E].
- Risk: the late advisor call finds some defects before the lead does.
- Effort: S.

### F4. Search output and whole-file reads in subagents

- Measured share of tool-result characters in subagents:

| Category | November session | Current session |
|---|---:|---:|
| `rg` / `grep` in Bash | 37.1 % (7,199 calls, mean 2,419) | 28.7 % (704, mean 2,625) |
| `cat` / `sed` / `head` / `tail` / `awk` | 24.8 % (2,932, mean 3,967) | 15.5 % (245, mean 4,093) |
| `Read` under `crates/` | 12.7 % (384, mean 15,527) | 28.1 % (120, mean 15,119) |
| `Read` under `planning/` | 6.9 % (187, mean 17,388) | 12.9 % (69, mean 12,025) |
| cargo | 5.1 % (2,526, mean 937) | 2.3 % (230, mean 641) |
| `git status` | 1.6 % | 2.0 % |
| Total characters | 46.9 M | 6.45 M |

- One compound command counts in one category (the first match in the
  order cargo, `git status`, `git diff`, `rg`, `cat`). The shares are
  approximate at the borders.
- `rg`/`grep` and `cat`/`sed` are 44 % to 62 % of the characters. One call is
  already small (2,400 to 4,100 characters). No output filter gives a gain
  there; the number of requests (F1) decides the cost.
- No subagent called a `socraticode` tool in the two sessions (0 calls) [M].
  Root `CLAUDE.md` tells each agent to start with `codebase_search`. Either
  remove that section or make the agents use the index; today the text costs
  tokens and changes nothing.
- Cargo output is small. The agents already send it to a log and read the
  `test result:` line. A hook that filters cargo output saves almost nothing
  [M].
- `planning/` reads: a design document is 47,442 (`P_DESIGN.md`), 59,294
  (`T_R3_DESIGN.md`) or 61,615 bytes (`CEILING_W3_W6_DESIGN.md`), and
  `HANDOVER.md` is 42,409 bytes [M]. One full read is about 12,000 to 15,000
  tokens at 4 c/t, and the agent reads it again in each later request: about
  1.2 M to 1.5 M cache-read tokens for an agent of 100 requests [E].
- Change: (a) the brief gives line ranges, not "read all of it"; the
  HANDOVER template already names sections, keep that. (b) A design file
  puts the decided design and the edit list first and the evidence in a
  second file that only the lead reads. (c) The implementer agent definition
  says: use `Read` with `offset` and `limit` after a search finds the area.
- Estimated saving: `planning/` reads are 41,000 characters for each agent
  (current session), about 5 % to 7 % of the mean context; half of that is 3 %
  of the subagent tokens [E]. Narrower source reads: not estimated.
- Risk: an agent that reads too little makes errors. Keep full reads of the
  files that the agent edits.
- Effort: M.

### F5. `MEMORY.md` is at the load limit and loads into each subagent

- Measured: section 3. 23,500 characters in each of 1,775 requests of the
  current session [M].
- Change: delete the index lines of finished work (the topic file can stay,
  or go under the "no legacy" ruling). Keep the `feedback_*` rules that
  still apply. Move a rule that a hook or the compiler now enforces out of
  the index. Target: 8,000 characters or fewer.
- Estimated saving: about 15,000 characters, 3,750 tokens at 4 c/t (about
  5,600 real) for each request; this is part of the F2 sum [E].
- Risk: a deleted line removes a pointer to history. The planning folder and
  git hold the history.
- Effort: S. The gain is also correctness: no silent cut at 25 KB.

### F6. Nested `CLAUDE.md` files measured in characters

- Measured: section 4. Median load 27,448 characters for each subagent;
  90th percentile 107,373 [M].
- Change: state the rule in characters (for example 4,000 for a folder
  file). Move dated history ("landed", commit ids, campaign names) to
  `planning/`. An alternative for a rule that applies to few files:
  `.claude/rules/*.md` with `paths:` [D, claude-directory].
- Estimated saving: the 13 large files fall from 173,000 to about 52,000
  characters. For a median agent about 10,000 to 15,000 characters (2,500 to
  3,750 tokens at 4 c/t) for each request after the load; about 1 % to 2 % of
  the subagent tokens [E].
- Risk: a trap that leaves the file no longer warns the agent. Keep
  invariants, sentries and traps; remove narrative.
- Effort: M (13 files).

### F7. Untracked files in `git status` and in searches

- Measured: `git status --porcelain` prints 590 lines and 45,406 characters:
  380 untracked and 210 modified. 345 untracked entries are under
  `planning/adaptive_research_2026-10-23/` (16 GB of the 17 GB of
  `planning/`). 198 entries are `__pycache__`, `.pyc`, `.npz` or
  `simulation.json`. With `-uall`: 907 lines, 71,370 characters [M].
  `.gitignore` has no rule for them. No `.ignore` or `.rgignore` file exists
  [M].
- The lead and the agents already limit the command: in November the lead
  ran 107 scoped, 128 piped and 6 full `git status` commands; in the current
  session 35 scoped, 1 piped and 0 full [M]. The token saving of a clean
  status is therefore near zero [M]. The work-around (`grep -v
  adaptive_research`) is prose that each session must know.
- `Grep` honours `.gitignore`; `Glob` does not by default
  (`CLAUDE_CODE_GLOB_NO_IGNORE=false` changes that). `.claudeignore` has no
  effect. The documented exclusion is a `Read(./path/**)` deny rule
  [D, tools-reference, permissions].
- Change: add `__pycache__/`, `*.pyc`, `*.npz`, `*.npy` and the output
  folders of `adaptive_research_2026-10-23` to `.gitignore`. Commit or delete
  the other untracked files.
- Estimated saving: no token value that I can support. The gain: the
  work-around goes, and `Grep` no longer reads the 16 GB folder.
- Risk: an ignored file is invisible to `Grep`. Do not ignore a folder that
  holds evidence that agents search.
- Effort: S.

### F8. Briefs, agent types and hooks: fewer errors, few tokens

- Measured briefs: 104 launches in November, median 6,856 characters, 90th
  percentile 10,175, total 732,986. 19 launches in the current session,
  median 6,671 [M]. The agent then reads about 41,000 characters of
  `planning/` files (current session, mean for each agent) [M]. The brief is
  the small part.
- Measured repeated text: 12 sentences occur in 20 % or more of the current
  briefs; together 1,685 characters for each brief [M]. That is about 420
  tokens at 4 c/t. They repeat HANDOVER section 4, which the brief tells the
  agent to read. Their removal saves almost nothing [M].
- Measured agent types: 107 of 123 launches use `general-purpose`.
  `cam-navigator` and `sim-diagnostics` have 0 launches in both sessions [M].
- Measured rule breaks (command text with here-documents and quoted strings
  removed; each count is an upper bound). November session, subagents:
  89 `pgrep -f`, 8 `pkill`, 3 `cargo_lane.sh build .. --tests`. November
  lead: 17 `pgrep -f`, 3 `pkill -x`. Current session: 1 `pgrep -f` in the
  lead and no other break. I found no cargo command outside
  `scripts/cargo_lane.sh`, no `cargo clean` and no `cargo fmt --all` write
  run [M]. The prose rules hold for cargo; they do not hold each time for
  process commands.
- Change 1, hooks. A `PreToolUse` hook on `Bash` in `.claude/settings.json`
  refuses: cargo outside `scripts/cargo_lane.sh`, `cargo fmt --all` with no
  `--check`, `cargo clean`, `cargo build --tests`, `cargo test` with no
  `-p`, `cargo test -p rs_cam_core` with no `--lib`/`--test` (with an
  operator override), `pkill`, `pgrep -f`, `git stash`/`reset`/`clean`/
  `add -A`/`commit -a`. A hook refuses with exit code 2 or with
  `permissionDecision: "deny"`, and Claude sees the reason. Project hooks
  also run inside subagents. The `if` field takes one permission rule, for
  example `Bash(rm *)` [D, hooks]. The compiler-over-prose preference of the
  operator (memory, 2026-10-14) applies here.
- Change 2, two project agent types in `.claude/agents/`:
  `rs-cam-implementer` (`model: opus`; the machine rules of HANDOVER
  section 4; sentry-first order; the report format; `autoCompactWindow`;
  `maxTurns`) and `rs-cam-designer` (read-only: no `Edit`, no cargo). The
  body of a custom agent replaces the default system prompt; `tools` and
  `disallowedTools` limit the tools, and `disallowedTools: mcp__*` withholds
  all MCP tools [D, sub-agents]. If that also removes the 7 full
  `claude-artifacts` schemas (18,857 characters) from the agent, the agent
  type gives part of F2 with no profile change [I].
- Change 3: delete or repair `cam-navigator` and `sim-diagnostics`; they
  cost 267 characters in each agent list and nobody launches them [M].
- Change 4: remove "then the CLAUDE.md of each folder you edit" from the
  brief template. The folder files load without a read [D, M]. In November
  the agents also read them with `Read`: 43 reads, 374,077 characters [M].
- Estimated saving in tokens: under 1 % [E]. The gain is fewer machine
  crashes and fewer re-runs; I have no measure of the tokens that a crash
  costs.
- Risk: a hook that is too strict blocks the lead. Give the hook an explicit
  override, for example an environment variable in the command.
- Effort: M (hook script with a test list; two agent files).

## 6. Already good; keep it

- Root `CLAUDE.md` is 120 lines and an index; the target is under 200 lines
  [D, memory]. Child files carry the detail and load on demand.
- Nested files repeat almost nothing from their parents [M].
- All MCP servers but one load names only (tool search) [M, D].
- Cargo output goes to log files; agents quote the `test result:` line.
  Cargo is 2 % to 5 % of subagent tool output [M].
- Agents return short final messages (median 3,740 characters) and write the
  detail to `<ITEM>_REPORT.md`; the lead reviews by path [M].
- Briefs name the sections to read and the files the agent owns.
- `dev` uses `disable-model-invocation: true` [M].
- One implementer works at a time and agents do not commit. No group of
  parallel agents spends tokens at the same time.
- Subagents now compact near 400K; the 900,000-token agents of November no
  longer occur [M].

## 7. The three changes to make first

1. Trim the fixed start (F2 with F5): disable the unused plugins, skills,
   account connectors and MCP servers for this project, and prune
   `MEMORY.md` under 8,000 characters. Effort S; about 8 % to 12 % of prompt
   tokens [E]. The change also removes the risk of the 25 KB cut.
2. Add `rs-cam-implementer` and `rs-cam-designer` agent files with a lower
   `autoCompactWindow`, one stage for each agent, and one early advisor call
   (F1, F3, F8). Measure one work item before and after with the script
   method of this review.
3. Add the `PreToolUse` Bash hook for the machine rules, and the
   `.gitignore` lines (F8, F7). Then delete the rule text from the brief
   template.

## 8. Method

- Sizes: `wc`, `git ls-files`, `git status --porcelain`, `du`.
- Token use: the `usage` field of each assistant record in
  `~/.claude-personal/projects/-home-ricky-personal-repos-rs-cam/<session>.jsonl`
  and `<session>/subagents/*.jsonl`, counted for each API iteration.
  Advisor iterations are counted apart.
- Start parts: the `attachment` records (`instructions`, `skill_listing`,
  `deferred_tools_delta`, `agent_listing_delta`, `mcp_instructions_delta`,
  `nested_memory`) and the `api-request-shape` record.
- Rule breaks: regular expressions on the Bash command text. I read three
  samples of each category.
- Scripts: `/tmp/claude-1001/s/707812270604/scratchpad/an.py` and
  `/tmp/claude-1001/s/707812270604/scratchpad/an2.py` (temporary folder; copy
  them if a later measurement must use the same instrument).
- Documentation: a `claude-code-guide` agent fetched the pages on
  2026-12-10. I did not run the `claude-md-improver` skill; it edits files.
- Not measured: the money cost, the tokens that a crash costs, the effect of
  a lower compaction window, the `rs-cam` tool result sizes with the GUI up
  beyond the mean (1,209 to 2,260 characters for each call [M]).
