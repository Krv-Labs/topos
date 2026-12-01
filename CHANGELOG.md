# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).
PRs add their entries as fragment files in [`changes/`](changes/README.md); the release
PR folds them into a version section, so `[Unreleased]` stays empty. See the Git
History & Release Convention in [`CONTRIBUTING.md`](CONTRIBUTING.md).

## [Unreleased]

## [0.18.0] - 2026-12-01

### Fixed

- Skip `FieldInit` key identifiers in PDG dataflow use walks (#531).
- Sort PDG procedure statements by source position (#532).
- Preserve `VarDecl` and `AssignExpr` statements wrapping control flow in CFG (#533).
- Preserve statements before `break` in switch case clauses in CFG (#534).
- Include Rust block tail expressions in CFG statements (#535).

## [0.17.0] - 2026-11-30

### Added

- `topos-engine` gains a default `ladybug` Cargo feature that gates the
  LadybugDB native client. Build with `--no-default-features` for a pure-Rust
  engine; reading a binary dependency-graph store then returns a clear error,
  while JSON stores keep working.
- `topos-engine` adds `LiteCpg`, a pure-Rust lightweight code property graph
  built from parsed sources: package → module → file → function containment
  (`BoundaryId`, resolved from `Cargo.toml` / `package.json` or the directory
  layout) plus one-hop `Calls` and `UsesType` edges per function. Output is
  deterministic regardless of input order; unsupported or unparsable files are
  recorded as diagnostics instead of failing the build.

### Changed

- The Rust, JavaScript and TypeScript UAST mappers now map most structural
  nodes (blocks, match/switch arms, parameters, types, patterns, literals,
  comments, imports) to UAST kinds instead of `Unknown`, and record an
  `operator` attribute on every binary, unary, compound-assignment and update
  expression. On Topos's own source the `Unknown` share falls from about 54%
  to 13% for Rust and from about 45–49% to 9–11% for JavaScript/TypeScript.
- Rust test-code filtering now also drops `#[test]`, `#[<path>::test]`,
  `#[cfg(all(test, …))]` and `#[cfg(any(test, …))]` items, while keeping
  `#[cfg(not(test))]` items. Top-level `const`/`static` items no longer add to
  a file's module-level control flow.
- JavaScript/TypeScript `do … while` loops now count as loops in cyclomatic
  and function complexity, matching the other loop forms.
- Data dependence in the program dependence graph now understands variable
  declarations, function parameters, destructuring patterns, loop and `catch`
  bindings, compound assignments and `++`/`--` across Rust, JavaScript,
  TypeScript, Python, Go and C++. `pdg.data_deps` and `pdg.density` rise
  accordingly, and SECURE taint flows from a source to a sink through a
  declared variable are now detected in Rust and TypeScript as in Python.
- The Python, Go and C++ UAST mappers now map blocks, case arms, imports,
  parameters, types, literals, lambdas, composite literals and comments to UAST
  kinds instead of `Unknown`, and record the `operator` attribute on their
  binary, comparison, unary and `not` expressions. On Topos's own Python the
  `Unknown` share falls from about 55% to 34%.
- C++ `do … while` loops now count as loops in cyclomatic and function
  complexity, as JavaScript and TypeScript ones do.

## [0.16.0] - 2026-11-24

### Added

- `topos pr-recap --json` records how each split child was tied to its parent:
  `clusters[].children[].attached_by` is `graph` when the dependency graphs
  reported the split and `import_line` when the no-graph fallback found it from
  an import line, so a reviewer can tell how much of a card rests on the
  coupling stores. The schema stays `topos.pr_recap.v3`.
- `gate.unapplied` in `topos.pr_recap.v3` and in the `topos_pr_recap` summary
  lists the edits a change makes to `.topos.toml` that did not judge it.
- `topos pr-recap` names the source files no gate looked at. In
  `topos.pr_recap.v3`, `skipped[].kind` is `path_or_policy` (vendor, fixtures,
  build path, `.toposignore`, generated header), `language_not_scored`
  (`.jsx`, `.c`, `.java` and other code Topos does not score),
  `scoring_cap` (left out by `--max-files`) or `not_source`;
  `skipped[].source` is set for all but the last, `skipped[].lines_changed`
  gives its size, and `scope.files_unreviewed` counts them. The card prints
  `! N source files not reviewed` with the breakdown, the GitHub comment gets
  a **Not reviewed** block listing the largest ten, and the `topos_pr_recap`
  summary carries the count. The exit code does not change.

### Changed

- README, docs landing page, "For Agents" intro, CLI `--help` summary, and
  crate description now describe Topos as a structural verification layer for
  agent-written code rather than an agent harness. "Harness" now refers only
  to the host agents that `topos install` configures.

- `topos pr-recap` and `topos_pr_recap` read the gate policy, the waivers, the
  `[[secure.allow]]` allowlist and the priority from `.topos.toml` at the base
  revision instead of the working tree, so a change can no longer waive or
  switch off the gate for its own regression. Edits the change makes to the
  file are listed on the card, in the GitHub comment, in `--json` and on
  stderr, and take effect once they are on the base branch. A base with no
  `.topos.toml` is judged by the defaults, and only the file at the repository
  root is read. Flags keep their precedence. With no arguments the base is
  `HEAD`, so an uncommitted config edit is not applied until it is committed.

- An empty or whitespace-only file has no `ast.entropy` reading, so the
  entropy gate no longer fails it: an empty `__init__.py` passes SIMPLE in
  `topos evaluate` and every MCP tool (and so counts toward badge pass
  rates), instead of being told to consolidate repetitive code. `topos_inspect_code` reports no entropy ratio
  for it.
- `topos pr-recap`: a test file or literal-data file that fails SIMPLE only
  because `ast.entropy` fell below its band now warns instead of blocking
  under the relaxed and recommended presets (strict still blocks). The
  finding says that entropy measures repeated text, that the file is a test
  or data file, and how to clear it (parametrize repeated cases, or load the
  table from a data file). A test file follows the test-path conventions or
  is mostly inline tests; a data file makes no decision and is mostly literal
  collections. Ordinary code that turns repetitive still blocks, as does a
  test file that loses SIMPLE through function complexity.

- SECURE reads a call's callee from its syntax instead of the text that
  follows it, so `cpg.dangerous_calls` and `cpg.taint_flows` now see
  `(eval)(x)`, `eval?.(x)`, `obj?.eval(x)`, `x!.eval()`, a receiver on the
  previous line, `window . eval(x)`, `a.b().eval(x)`, generic and cast
  callees, Python `os .system(c)` and `(os.system)(c)`, every Rust
  `::`-qualified call (`std::mem::transmute(p)`, `transmute::<A, B>(x)`,
  `Box::from_raw(p)`), and JavaScript/TypeScript `new Function(...)`. Files
  that passed SECURE because of how a call was spelled may now fail it. The
  JavaScript/TypeScript `innerHTML` entry is removed: it is an assignment, not
  a call, so it never matched.

- `topos pr-recap`: new code meets the same limit as changed code. A new file
  that fails SIMPLE or NAVIGABLE now blocks under every preset
  (`new_file_pillar` defaults to `block`, as `pillar_lost` does; it was off,
  info and warn under relaxed, recommended and strict). A new file failing
  COMPOSABLE keeps that old severity, since fan-out comes from a dependency
  graph that still has false edges. A split child that
  fails SIMPLE or NAVIGABLE because of new logic (a function that is new, grew
  as it moved, or cannot be traced to the parent) raises the same finding, so
  moving one function into a new file no longer exempts new code written beside
  it. The finding names the function, its complexity and the limit. A function
  moved unchanged stays a refactor: nothing in a split child, `moved_pillar` in
  any other new file. Set `new_file_pillar` in `[pr_recap.gates]` to keep the
  old severity. Replayed on 23 merged pull requests, the block rate stayed at
  1 of 23.

- `topos pr-recap <N>` and `topos depgraph generate-pr <N>` accept pull
  requests from forks. The head commit is fetched from `origin`'s
  `refs/pull/<N>/head` instead of the command refusing a cross-repository
  pull request. When that fetch fails, the error names the ref and the
  `--base/--head` workaround; when the pull request was force-pushed while
  it was being read, the error says to run the command again.
- In a shallow clone (the `actions/checkout` default) where the fork point
  is missing, both commands now say so and name the fixes: `fetch-depth: 0`
  on `actions/checkout`, or `git fetch --unshallow origin`. Nothing is
  unshallowed automatically.

These errors exit 2 from `pr-recap` and 1 from `depgraph generate-pr`, like
every other error from each command.

### Fixed

- A file that parsed at base and no longer parses at head now raises a
  blocking `pillar_lost` finding, and an added source file that does not
  parse raises a blocking `new_file_slop` finding, split child or not. Both
  used to raise nothing, and the check passed. Skipped files are still not
  judged.
- `topos pr-recap` skips the same files as `topos evaluate -r`, through the
  same path rules: `fixtures`, `testdata` and `__snapshots__` directories and
  the remaining cache directories are now skipped, as are paths in
  `.toposignore` and files with a generated-code header. An intentionally
  broken parser fixture no longer blocks. `.toposignore` and the header are
  read at the base revision, so a change cannot use either to hide its own
  file; `.toposignore` edits the change makes are listed in `gate.unapplied`.
  A generated header skips a file only when it is there at both base and
  head. pr-recap still skips four kinds of generated output that
  `topos evaluate -r` scores: `openwiki/`, a root `builds/`, a `dist/` not
  directly inside `src/`, and `*.bundle.*`.
- A file that leaves a skipped place is judged as a new file: one renamed out
  of a skipped path or from an unsupported type, or a generated file whose
  header the change removes. Its base content was never reviewed, so it no
  longer serves as the baseline that made an existing dangerous call look
  unchanged. Such a file is marked `promoted`, is never excused from the
  new-file gates as a split child, and is ranked by its whole length under
  `--max-files`.
- The findings for a file that does not parse now show their remedy on the
  card and in the GitHub comment, including that a valid file Topos cannot
  parse needs a `.toposignore` entry or a waiver on the base branch.
- The large-recap warning no longer counts files that will be skipped by the
  base `.toposignore` or a generated header.
- `topos badge [PATHS]...` writes a README badge for any repository. It
  scores the paths the way `topos evaluate -r` does and shows each pillar's
  pass rate, the share of measured files that pass it, rounded down to a whole
  percent (`SIMPLE 85% · COMPOSABLE 83% · SECURE 100% · NAVIGABLE 96%`). Output
  is a compact SVG in the style of the earlier lattice badge (`--out`, or
  standard output): the Topos logo, then one chip per pillar (`Si`, `Co`, `Se`,
  `Na`) with a thin meter showing its pass rate, grey and without a meter when
  the pillar was not measured; the exact rates are in its title and alt text.
  Also available: a shields.io endpoint document (`--endpoint`), or JSON
  with per-pillar counts (`--json`). Unparsed files are counted apart and left
  out of every rate; a pillar with no measured files shows `n/a`; when the
  dependency graph covers only some files, COMPOSABLE is rated over the
  covered files with a warning. `topos evaluate` keeps its strict all-files
  medal, which `--json` also reports for reference. The command exits `0`
  whatever the rates.
  Topos's own README badge now comes from `topos badge`, regenerated by the
  self-badge workflow, in place of the old "most files pass" medal script.

- The dependency graph no longer counts edges GitNexus matched by bare name
  when the source proves them false. On load, Topos removes calls into a
  non-exported free function of another Rust crate (`std::fs::write` matched to a
  private `fn write`), Python standard-library imports matched to a
  same-named repository module (`import json` → `pkg/http/json.py`), and
  JavaScript/TypeScript bare package imports matched to a same-named
  repository file (`@codemirror/state` → `src/state.ts`). Edges an alias, a
  relative import, or a repository module of the same name could explain are
  kept. Every consumer sees the filtered graph, so `mdg.fan_out`,
  `mdg.fan_in`, `mdg.coupling`, and COMPOSABLE verdicts can drop for files
  that had false edges, and the pr-recap coupling gates stop reporting
  cycles, fan-in growth, and blast radius through them.
  `topos_depgraph_status` reports `dropped_edges` per rule, and the new
  `topos depgraph status [--json]` prints the counts and lists every removed
  edge.

- `topos evaluate` and the MCP tools no longer crash with a segmentation fault
  on a dependency graph store that an interrupted `gitnexus analyze` left
  half-written. Topos now checks for a leftover `lbug.wal` or an
  `incrementalInProgress` flag in the store's `meta.json` before opening it,
  and treats such a store as unloadable: evaluate regenerates it when GitNexus
  is installed, and otherwise reports COMPOSABLE as not scored with a warning
  that names the store and the fix (`topos depgraph generate --force`, or
  delete the store directory).

- `topos evaluate` no longer panics on a file name containing multi-byte
  characters (for example `src/ünîcödé/fîlé.ts`); the supported-suffix check
  now compares bytes instead of slicing the name mid-character.

- `topos update` no longer misses an outdated install when the machine is
  busy. Asking each `topos` binary for its version gave up after two seconds,
  which a healthy binary can exceed on a loaded CI runner; the install then
  showed an unknown version and `topos update --yes` skipped it. Installs are
  now asked in parallel and each gets five seconds, the same budget as the
  release lookup.

- A file named by two overlapping path arguments spelled differently
  (`topos evaluate src ./src/a.py -r`) is scored once instead of twice.

## [0.15.0] - 2026-10-30

### Added

- `topos_pr_recap` returns a summary by default (`topos.pr_recap.summary.v1`,
  #469): readiness, reason, blocking findings with values and locations, one
  ranked list of files that need attention (each with why, and its top
  hotspot with the measured value), rollups, scoring time, and a description
  per metric shown. Everything left out (findings, files, hotspots, clusters,
  skipped files) is counted, with the parameter that widens it. The file paths in
  its structured fields (`findings[].path`, `attention[].path`,
  `worst_file`, `files[].path`) are absolute, under its `root`; range-wide
  findings have no `path`, `paths_not_found[].path` echoes the request, and
  `reason` and finding `text` keep repo-relative paths. `detail: "full"` returns the same
  `topos.pr_recap.v3` document as `topos pr-recap --json` (repo-relative
  paths, MCP parameter names in its hints). `paths` takes absolute or
  repo-relative paths: in summary mode it adds their full file records as
  `files`; in full mode it replaces `files` with just those records. Paths
  that match no scored file come back as `paths_not_found` with the reason.
  The text block is a short markdown rendering of the summary. A recap that
  runs past the tool timeout, inline or as a task, says which phase it was in
  (queued, preparing, scoring with the file count, or finishing), and the
  summary reports total and scoring time. The timeout is 300 seconds; set
  `TOPOS_PR_RECAP_TIMEOUT` (seconds, `0` or negative to disable), like
  `TOPOS_DEPGRAPH_TIMEOUT`, to change it.
- `topos_evaluate_project` returns a summary by default
  (`topos.evaluate_project.summary.v1`, #471): the rollup, per-language
  rollups, the five worst files with absolute paths, each with why it ranks
  there (its lowest-scoring pillar and score, failed gates, `parse_failure`)
  and what binds it (`binding_constraint`, the same field and the same code as
  `topos_evaluate_file`, `null` when that returns none), counts of failing
  files and giants, files found and scanned, scan time, warnings, and the
  agent contract. `binding_constraint` has the keys of `topos_evaluate_file`'s
  (`threshold` included), plus `bound` and values rounded apart from their
  threshold. Unreadable files are listed by path. In the summary, `verbose`
  and `include_security_findings` are stated as applying to `detail: "full"`
  only. What it leaves out is counted, with the parameters that widen it (`detail: "full"`,
  `limit`/`offset`, a narrower `path`, `topos_evaluate_file`). Errors come back
  in the same shape. `detail: "full"` returns the per-file rows as before,
  with `scan_ms` and `response_tokens_estimate` (the structured content plus
  the text block, characters / 4); the summary reports the same estimate for
  the full response at the requested `limit`/`offset`, and says when `offset`
  is past the last file. Past 1,000 files, the first warning lists the
  top-level directories by scored-file count. Ranking ties are broken by fewest pillars held. The text block
  is a short markdown summary that says what the floor verdict is (the pillars
  every scored file holds, with the unreadable files named), how the
  files are ranked and what a giant is, with every warning. Errors carry no
  verdict or rollup, and `root` is the directory asked for, resolved against
  the file root. The CLI is unchanged.

### Changed

- `topos_evaluate_project` full rows are smaller: advisory floats are rounded
  to three significant figures and `pillars.*` carry only `achieved`. The
  score is `scores[pillar]`; a pillar with no `scores` key was not measured
  and reads `achieved: false`. `worst_files` holds at most five entries (was three),
  each with its reason and binding constraint, and is no longer deprecated.
  `hard_fails` entries flag `parse_failure` too. Every file path in the
  response is absolute (`files[].filepath`, the lists, `worst_files`,
  `worst_file_path`, `guidance`, `aggregate_explanation`, the agent contract),
  so it passes straight into `topos_evaluate_file`; `root` is kept (#471).
- The `topos_evaluate_project` tool description describes the summary default
  and `detail`.
- `topos_pr_recap` and `topos_evaluate_project` share one `detail` enum, which
  also trims the tool definitions.
- `topos pr-recap` now scores every scorable file by default (`--max-files 0`).
  Pass `--max-files N` to score only the N highest-churn files, in which case
  the recap is marked incomplete as before. Past 100 files to score, the
  command warns on stderr and suggests `--max-files` (#465).
- The `topos_pr_recap` MCP tool now also scores every file by default
  (`max_files: 0`), since its default response is a summary instead of every
  scored file (#469).

### Fixed

- The dangerous-API check no longer flags calls like `page.waitForFunction`,
  `isFunction`, or `retrieval` as `Function`/`eval` (#467). A callee now matches
  a registry key only exactly or after a `.` (`x.eval`, `mypkg.pickle.loads`).
  Allow and suppression patterns use the same rule, so a pattern that only
  matched part of an identifier (`process.exec` for `child_process.exec`, or a
  leading-dot `.eval`) no longer applies; write the full name (`eval`,
  `child_process.exec`).
- `topos pr-recap` gate messages no longer round a crossing until before, after,
  and limit look identical (#468): `ast.entropy 0.2→0.2, limit 0.2` now reads
  `0.202→0.199, min 0.2`. Values get the fewest decimals (up to six) that tell
  them apart, so `9→14, limit 10` stays short; a value closer than that reads
  `just under 0.2`. A floor the metric fell below reads `min` in the message;
  the terminal card shows `0.199 < 0.2`.
- `topos_evaluate_project` headline fields no longer contradict each other
  (#474). `worst_files`, `hard_fails`, `aggregate_explanation`, `guidance` and
  the agent contract share one definition of the worst file, the first row of
  `files`: files that fail a gate or do not parse first (most failures, then
  lowest score), then every other file by lowest score. Before, `guidance` and
  the contract took the first failing file in walk order, `hard_fails` the
  most failed gates, and `worst_files` the lowest score. Giants are a watch
  list and no longer outrank other files. `aggregate_explanation` states the
  floor verdict and which dimensions some file does not satisfy instead of
  "Aggregate floor is SLOP" beside a `SECURE_NAVIGABLE` floor, and no longer
  claims every file passes when no generator was measured. A SECURE gate that
  an `allow` entry cleared is no longer counted as a failure in `worst_files`,
  `hard_fails` or `failing_files`. The field docs say
  what `aggregate_floor_verdict`, `hard_fails` and `maintainability_giants`
  mean. Unreadable files count in `failing_files` and `unread_files`.
- `topos_pr_recap` incomplete-range messages name the `max_files` parameter
  instead of the CLI's `--max-files` (the CLI output is unchanged). The
  summary reports the worst file's own status as `worst_file_direction`
  (with that file as `worst_file`, both omitted when no file was compared;
  v3 `direction` can differ when files disagree on an improvement) and
  `project.regression`
  as `rollup_lost_pillar`, so they no longer read as contradicting each
  other, and one `attention` ranking, which always includes the file
  `reason` names, replaces the mismatch between the blocking files and the
  hotspots (#475). Errors in summary mode keep the summary's schema with
  `error` at the top level.
- `topos update` no longer leaves stale spinner lines above its phase results (#463).

## [0.14.0] - 2026-10-23

### Added

- Add a shared, versioned cache inventory plus `topos cache status` and
  `topos cache discover` for cross-repository visibility of managed PR stores
  and `.gitnexus` graph directories. Inventory writes are lazily registered
  from actual PR/graph use, merged monotonically under a file lock, and
  replaced atomically; status remains read-only and reports structural state,
  ownership markers, optional estimated directory sizes, and a stable
  `topos.cache.v1` JSON document. Discovery never adopts legacy stores or
  mutates a repository, and `TOPOS_CACHE_INDEX_DIR` isolates bookkeeping in
  tests and CI (#455).
- Add `topos cache clean` and `topos cache prune` for explicit, lease-protected
  removal of managed PR stores. `clean` targets one pull request or every known
  store and is idempotent; `prune` requires an age threshold with a 24-hour
  minimum grace. Both revalidate ownership markers, worktree registrations, and
  content, support `--dry-run` and `--json`, and report partial failures for
  retry. Generation, evaluation, and inspection that target a managed PR side
  hold the same per-PR lease, so cleanup cannot remove a store mid-run. `clean`
  adopts an unmarked legacy store only after validating its layout, commit
  record, registrations, and contents; `prune` never adopts one. Agent
  snapshots, tracked or non-directory `.gitnexus` content, and GitNexus-owned
  `.gitnexus` graphs are never touched. There is no background cleanup (#456).

### Changed

- Reuse source-local analysis across repeated MCP assessments so an unchanged
  baseline or proposal skips re-parsing, behind a 64 MiB process-local
  byte-bounded LRU keyed by exact source bytes and parser context. Graph
  evidence, path-scanned security findings, allowlists, priorities, and final
  verdicts are still recomputed on every assessment (#458).
- Share one loaded dependency-graph topology across target views instead of
  copying every node and relationship per file, cutting MCP evaluation and
  PR-recap retargeting time and memory on large repositories (#457).

### Fixed

- `topos uninstall` now preserves shared cache bookkeeping under
  `state_dir()/cache-index` and never enters a repository's Git common
  directory, so cache leases and locks survive, while still removing harness
  installation state. Retained bookkeeping is reported instead of silently
  pruned (#456).
- Pass `--skip-skills` alongside `--skip-agents-md` when invoking `gitnexus analyze`
  so GitNexus 1.6.8+ does not inject untracked `.claude/skills/gitnexus/` files into
  user repositories or managed PR worktrees, and treat untracked
  `.claude/skills/gitnexus/` artifacts as disposable during PR worktree checkout and
  cache cleanup. Also register `.gitnexus` cache usage from CLI `evaluate`,
  `inspect`, and `depgraph generate` commands, deduplicate entry diagnostics in
  `topos cache status --global`, and isolate `TOPOS_CACHE_INDEX_DIR` in CLI
  end-to-end tests (#462).

## [0.13.0] - 2026-10-22

### Added

- Add `decisions_before` and `decisions_after` (`Σ cfg.cyclomatic`) to `ProjectRollup` and `decisions` to `AddedRollup` in `topos.pr_recap.v3` (`null` when any file in the rollup lacks a measurement on that side), and clarify in `non_claim`, CLI `--help`, Sphinx docs, and agent skills that `topos pr-recap` is a deterministic structural debt ledger and pre-review coaching aid rather than a semantic correctness check or binary AI-slop classifier (#452). The 16-gate `pr-recap` presets (`relaxed`, `recommended`, `strict`) and structural debt ledger are calibrated on 1,609 pull requests across 10 open-source repositories (`518` reviewer-closed PRs, `276` merged first-time contributor controls, and `815` merged maintainer PRs; `recommended` holds ≤ 5% warn+block FPR on first-time contributors at 4.0% and 1.8% block FPR); see [topos.krv.ai/pr-recap.html](https://topos.krv.ai/pr-recap.html) and [`docs/graphs-for-pr-filtering.md`](https://github.com/Krv-Labs/topos-leaderboard/blob/main/docs/graphs-for-pr-filtering.md) in `topos-leaderboard` ([Krv-Labs/topos-leaderboard#26](https://github.com/Krv-Labs/topos-leaderboard/pull/26)).
- Add `--format markdown` and `--no-marker` to `topos pr-recap` so GitHub-flavored markdown recaps can be embedded inside another bot's comment without the sticky `<!-- topos-pr-recap:v2 -->` marker (#449).
- Add `--advisory` and `--fail-on [block|warn|never]` (`pr_gate.fail_on = "never"` in `topos.toml`) to `topos pr-recap` so CI workflows can render the full gate verdict while exiting `0`, and document `pr-recap` exit codes (`0` passed/advisory, `1` gate failed, `2` input/runtime error) (#448).

### Fixed

- Prevent empty or unmatched `.gitnexus` dependency graphs from fabricating `mdg.* = 0` and a `COMPOSABLE` pass: reject Ladybug stores with zero indexed `File` nodes as load errors, skip the `ModuleDependencyGraph` representation when `target_file` does not match any `File` node in the store, emit an explicit `"COMPOSABLE not scored"` warning when evaluated files do not match the loaded graph, and derive the default `.gitnexus` project root in `topos evaluate` and `topos inspect` from the target path's git root rather than the caller's working directory (#434).

## [0.12.0] - 2026-10-15

### Added

- Add `topos_pr_recap` MCP tool (`PrRecapInput`), share the `topos.pr_recap.v3`
  structural PR / commit-range recap engine between `topos-mcp` and `topos` CLI,
  and document the 18th MCP tool across MCP workflows, Sphinx docs, and agent
  skill references (#443, #447).

### Fixed

- Prevent `topos pr-recap` and `topos compare` from exhausting memory on large or bundled files (#440, #441) by computing AST sequence edit distance in `O(n)` space using two-row Wagner-Fischer DP with interned node kinds, common-affix trimming, and a cell-budgeted Ukkonen diagonal band; deduplicating CFG/PDG/CPG graph construction and clones during classification; skipping nested build/vendor/bundle paths (`dist/`, `node_modules/`, `*.min.*`, `*.bundle.*`, etc.) while preserving `src/dist/`; and updating the `pr-recap` progress bar before scoring each file.

## [0.11.0] - 2026-10-14

### Added

- Pin `rmcp` to `~3.5.1` and add SEP-2663 background task support (`tasks/get`,
  `tasks/update`, `tasks/cancel`) for `topos_generate_depgraph`,
  `topos_evaluate_project`, `topos_assess_changeset`, and
  `topos_calculate_coverage` when clients declare
  `io.modelcontextprotocol/tasks` on MCP `2026-07-28+`. Fast-path argument and
  path validation failures return `resultType: "complete"` immediately without
  allocating a background task.
- Add SEP-2549 explicit caching hints (`ttlMs: 86400000`,
  `cacheScope: "public"`) on static discovery and documentation surfaces
  (`tools/list`, `prompts/list`, `resources/list`, `resources/templates/list`,
  and `topos://docs/*`), and (`ttlMs: 0`, `cacheScope: "private"`) on the
  runtime-specific `topos://build` resource.
- Expose `topos://docs/{topic}` in `resources/templates/list` and document all
  tool input properties across the 17 MCP tools.

### Fixed

- Emit portable `anyOf: [{"type": "string"}, {"type": "null"}]` schemas instead
  of Draft 2020-12 `type: ["string", "null"]` arrays for all nullable MCP tool
  input fields so single-`type` JSON Schema and OpenAPI 3.0 clients (such as
  Gemini function declarations) accept every Topos tool without warnings.
- Signal `isError: true` in `CallToolResult` whenever a tool returns an input
  validation, path resolution, or execution error (`error` populated in
  `structuredContent`), while keeping normal code-quality gate failures at
  `isError: false`.
- Mark incomplete changeset assessments as tool errors and render per-file
  failures, including oversized baselines, alongside successful file results.
- Enforce `TOPOS_MCP_MAX_SOURCE_BYTES` (default 2 MiB) on
  `topos_calculate_coverage` file reads and `git show` baseline blobs in
  `topos_assess_changeset`, normalize non-existent relative `gitnexus_dir`
  overrides with `resolve_existing_prefix` to block parent-traversal escapes,
  clamp `k`/`top_n_functions`/`limit` bounds, validate required `filepath` and
  `priority` arguments in `prompts/get`, and set `openWorldHint: false` on
  filesystem-bounded tools.
- Offload blocking MCP tool handlers to bounded `spawn_blocking` workers
  (`2..=4` concurrency semaphore with operation-owned permits), serialize
  concurrent `.gitnexus` builds per project root, and propagate cooperative
  cancellation and stdio EOF teardown to child process groups.
- Release canceled graph-build waiters before the active build finishes, and
  handle infinite or overflowing dependency-graph timeouts without panicking.

## [0.10.2] - 2026-10-14

### Changed

- Advisory priors now include C++ (topos-leaderboard@5032d5a, 41 of 50 C++
  repositories at three versions): `cfg.cyclomatic`, `cfg.essential`, and
  `cfg.nesting_depth` gain C++ tables again (cyclomatic median 13), and their
  shrinkage `k` moves (cyclomatic 2.57 → 2.76, essential 1.94 → 2.34,
  nesting 2.83 → 3.39). `mdg.fan_in` and `mdg.instability` are unchanged in
  substance. Their rows now count only where the dependency graph built, so
  C++ still reads the pooled `_all` prior for those: GitNexus could not index
  most large C++ repositories in the rerun.

## [0.10.1] - 2026-10-12

### Changed

- Advisory priors regenerated from the Topos v0.10.0 leaderboard rerun with
  GitNexus (topos-leaderboard@7f1f905), from leaderboard rows only: no ad-hoc
  corpora, so `provisional` is now empty and `mdg.fan_in` / `mdg.instability`
  have Go, JavaScript, Python, Rust, and TypeScript tables. C++ rows are not
  in this snapshot yet; C++ files read the pooled `_all` prior until they
  land. Advisory percentiles and scores shift (shrinkage `k`: cyclomatic
  3.88 → 2.57, essential 3.02 → 1.94, nesting 3.84 → 2.83, fan-in
  7.38 → 5.09, instability 9.40 → 13.45); verdicts and medals are unchanged.
- The priors snapshot moved to `topos/engine/src/evaluation/policies/advisory_priors.json`,
  beside the gates in `policies/calibration.rs`, whose provenance notes now
  name each source.

### Fixed

- `docs/calibration/leaderboard-rerun.md`: the smoke-test loop picked each
  cohort file's comment header as the package name.
- Docs site *Measures* page (`docs/source/measures.rst`) described
  pre-0.10 scoring: score floors, per-priority score weights, a fixed
  instability band, and a NAVIGABLE score cap. It now explains gate-anchored
  scores, `gate_scores`, codebase-relative advisories, and where calibration
  lives, and drops two figures that still plotted the three-pillar corpus.
  The MCP metrics doc no longer quotes a stale shrinkage `k` range.

## [0.10.0] - 2026-10-10

### Added

- `advisories` on every evaluation result: per advisory metric, `value`,
  `relative_percentile` (against the scanned codebase, shrunk toward a
  per-language prior), `global_percentile` (against the language prior),
  `local_weight`, `quality`, and `flagged`. `gate_scores` carries each pillar's
  gate-only score and `language` names the prior used.
- Advisory priors are a pinned snapshot in
  `topos/engine/src/evaluation/advisory_priors.json` (one line per language).
  The leaderboard derives the table; this repo only vendors the copy the
  binary embeds.
- `security_advisory` beside `security_findings` (max severity, actionable,
  taint, omitted, CWE family histogram) plus per-finding `mode`, `severity`,
  `confidence`, `cwe`, and `title` from Sighthound; reporting only, never
  scored. `topos_evaluate_file` takes `security_scan=true` to scan a
  SECURE-passing file.

### Changed

- The preference walk now names `next_pillar`: among generators the active
  goal still requires, the one with the greatest gate score below 0.5.
  Guidance, `binding_constraint`, suggestions, and refactor targets follow
  that gate. `next_step` stays the smallest preferred concession. Priority
  is only the head of the ranking (a tie-break); it does not reweight scores.
  Evaluation results (MCP and `topos evaluate --json`) now return
  `gate_scores`. A SECURE pillar that passes only through the allowlist
  scores at the gate (50), never below it, and is never named as the pillar
  to climb.
- Pillar scores are gate-anchored: 50 sits exactly at the gate, so a pillar
  passes if and only if its score is at least 50. Gates combine with `min`;
  advisory metrics move a score only within the half its gates chose. Verdicts
  and medals are unchanged. Scores move, most passing files upward: on the
  leaderboard corpus, passing-but-below-50 files drop from 4,757 to 8 (SIMPLE)
  and from 302 to 0 (COMPOSABLE). See
  `docs/decisions/gate-anchored-scoring.md`.
- Advisory metrics (`cfg.cyclomatic`, `cfg.nesting_depth`, `cfg.essential`,
  `mdg.fan_in`, `mdg.instability`) are read relative to the codebase instead of
  against fixed caps. Project scans (`topos evaluate -r`, `topos_evaluate_project`)
  use the scanned files; single-file calls and PR recap use the language prior.
- Normalized score floors and advisory caps are retired.
- The SECURE allowlist now partitions every finding, not just the first 20
  shown. Previously the display cap ran first, so a file with more than 20
  findings whose only acknowledged (allowlisted) risk sat past position 20
  looked like it had no acknowledged risk and could keep IDEAL. Such a file is
  now grade-capped like any other acknowledged-risk file (IDEAL loses its
  SECURE bit). `acknowledged_risks` is no longer capped; active findings shown
  stay capped at 20. This is the only case in this release where a medal can
  change.
- The leaderboard needs a one-time rerun to refresh the priors (stale
  NAVIGABLE gate, no COMPOSABLE readings for C++, Go, or MCP); see
  `docs/calibration/leaderboard-rerun.md`.

### Fixed

- MCP `no_composable` no longer scores a `.gitnexus` graph that is already
  on disk. `topos_evaluate_file`, `topos_evaluate_project`, and
  `topos_inspect_code` now match `topos evaluate --no-composable` and
  `topos inspect --no-composable`: SIMPLE, SECURE, and NAVIGABLE only.
- `topos_compare_files` parses both files in the language their suffix names,
  matching `topos compare`. It previously always parsed as Python, so Rust,
  Go, JavaScript, TypeScript, and C++ pairs failed to parse. Both
  `topos_compare_files` and `topos compare` now reject an unsupported suffix
  or a mixed-language pair instead of parsing it as Python or returning a
  meaningless distance, and a parse error names the file and language tried.
  `topos compare` also rejects a file that parses only with error recovery,
  as `topos_compare_files` does; it previously printed a similarity for it
  and exited 0.
- Suffix-based language detection is case-insensitive (`Main.RS` is Rust)
  everywhere: CLI, MCP, and the PR gate share one engine helper, and source
  discovery (`topos evaluate -r`, `topos_evaluate_project`, GitNexus
  fingerprinting) and PR recap file selection match suffixes the same way.
- COMPOSABLE no longer scores files at instability 0 or 1 as 0%. The fixed
  `[0.3, 0.7]` band is gone; instability is a two-sided relative advisory,
  skipped when `Ca + Ce < 2`, and main-sequence distance is diagnostic only
  (#351).
- A pillar can no longer pass with a score below 50 (the score/verdict
  contradiction in #349; its GOLD-tier cyclomatic question remains open).

## [0.9.0] - 2026-10-10

### Fixed

- MCP evaluation now marks `pillars.navigable.achieved` to match the scored
  NAVIGABLE dimension and excludes passing NAVIGABLE metrics from failure
  interpretations.
- `topos coverage` and `topos_calculate_coverage` count inline tests (#336):
  Rust `#[cfg(test)]` items and `#[test]` functions, Go `*_test.go` files and
  `Test*`/`Benchmark*`/`Example*`/`Fuzz*` functions, and Python `test_*.py` /
  `*_test.py` files, `test_*` functions, and `Test*` classes move from the
  source side to the test side. `--tests` / `test_files` is optional when
  inline tests exist. Corpora with fewer than 1 test declaration per 100
  source declarations report INCONCLUSIVE instead of a confident PASS/FAIL.
  `topos_calculate_coverage` now parses in the requested `language` (it
  always parsed as Python) and reports a `verdict` against `coverage_threshold`.
  Explicit Rust test files retain cfg-gated modules; test attributes tolerate
  spacing and comments without matching documentation strings. CLI and MCP
  reject corpora with no source declarations after separating inline tests.
  Rust test attributes also tolerate comments inside the attribute tokens.

### Security

- VS Code extension toolchain: pnpm overrides raised past every open Dependabot
  advisory in `extensions/vscode/pnpm-lock.yaml` — `brace-expansion` (1.1.21,
  2.1.7, 5.0.12), `fast-uri` 3.1.8, `undici` 7.30.0, `js-yaml` 4.3.2,
  `markdown-it` 14.3.2, and `qs` 6.16.0. `braces@3.0.3` (GHSA-vfj7-8cjw-p6xm)
  remains: no patched release exists, and it is a dev-toolchain dependency only
  (#396).

## [0.8.0] - 2026-10-09

### Added

- `topos update`: check for a newer release and offer to install it. The card
  names the channel a binary came from (`binary install`, `homebrew`, `cargo`,
  `source checkout`, `python package`) and the exact command that upgrades it,
  then applies the update on confirmation. Homebrew installs run
  `brew upgrade topos`; binary installs use a checksum-verified download.
  Cargo, source, Python, and unknown installs print manual commands.
  `--yes` applies all supported outdated installs without prompting. `--json`
  emits the survey; `--check` reports without offering. When more than one
  `topos` is installed, every one is listed with its path, version and channel,
  and you pick which to update: `$PATH` order decides which binary actually
  runs, which is why upgrading the wrong one appears to do nothing.
- Update notices. A new release is reported once, at most every 24 hours, on
  the command line (one line, on stderr, so `--json` output is untouched) and
  once per MCP session on the tool-result channel, where the agent is told to
  relay it once rather than repeat it. `TOPOS_NO_UPDATE_NOTICES=1`, `CI`, and
  any non-terminal run suppress both. The check is cached under
  `~/.local/state/topos/update-check.json`, honors `XDG_STATE_HOME`, and is
  removed by `topos uninstall`.

### Changed

- `topos update` never replaces a package manager's files with a downloaded
  tarball. A Homebrew install is upgraded by running `brew upgrade topos`, and
  a binary install by downloading the release directly and verifying its
  checksum before replacing anything. Downloading over a Homebrew cellar file
  produces a binary `brew` knows nothing about, which the next `brew upgrade`
  silently reverts.
- `install.json` and `install.sh`'s provenance file now resolve to the same
  directory. The shell honored `XDG_STATE_HOME` while the Rust ledger
  hardcoded `~/.local/state`, so a user who set the variable got two
  directories and `topos uninstall` pruned only one.
- MCP tool parameters now say to prefer an absolute path. A relative one is
  resolved against a directory the host chose, and when the wrong directory
  happens to contain the same relative path the read succeeds into the wrong
  repository — not decidable from inside the server, so it is stated instead.
  `TOPOS_MCP_FILE_ROOT` remains an optional maximum boundary; `topos install`
  still does not write it, because one hardcoded path is wrong for anyone who
  works across repositories.

### Fixed

- Subprocess deadlines terminate the Unix process group, including descendants
  that ignore termination or outlive their parent, without blocking on capture pipes.
- Python regex compilation via `re.compile` and `regex.compile` no longer
  counts as dynamic code execution.
- Repeated path filtering caches Git ignore checks during a scan.
- MCP inspection shares one parsed source across classification, security
  diagnostics, and metric locations; passing evaluation gates skip extra parsing.
- Version probes have a deadline, virtualenv launchers are never replaced by
  downloads, and concurrent downloads use independent staging files.
- Redirected CLI commands skip passive network checks and state writes.
- MCP tools accept relative paths again. `resolve_project_path` refused every
  relative `filepath` unless `TOPOS_MCP_FILE_ROOT` was set, and `topos install`
  never writes it — it emits `command` and `args` and nothing else — so
  "an absolute file or directory path is required" was the *default* for every
  unconfigured host, and `topos_begin_refactor` / `topos_assess_changeset` were
  unusable without hand-editing a config. A relative path now resolves against
  `TOPOS_MCP_FILE_ROOT`, else the project the server was started in, else fails
  naming the directory it walked up from. This is stricter than what it
  replaces: an absolute path previously only had to have a project marker
  somewhere above it, while a relative one is now resolved against a known root
  and held inside it.
- `topos://build` reports **where** its file root came from, so a server pinned
  to the wrong repository — an MCP server's cwd is chosen by the host, not by
  you — is visible instead of silent. When a relative path was resolved against
  the startup project, `topos_evaluate_file` and `topos_inspect_code` say which absolute file
  was read, in both the markdown and `structuredContent.warnings`; an absolute
  path or a configured `TOPOS_MCP_FILE_ROOT` stays silent. The remaining case —
  a host that starts the server in a different repository — is disclosed, not
  prevented. Client roots would decide it, but MCP deprecated them (SEP-2577),
  so Topos deliberately does not build on them.

## [0.7.0] - 2026-09-30

### Added

- **Assess says whether coupling may be stale after an edit** ([#377](https://github.com/Krv-Labs/topos/issues/377)) — when a dependency graph is loaded, the assess result compares the baseline's import lines with the working file's (including Go `import ( … )` blocks, `require(…)`, dynamic `import(…)`, `export … from`, and Rust `pub(crate) use` / `mod`). Unchanged imports add the `coupling_still_current` risk flag and say no rebuild is needed; changed imports add `coupling_may_be_stale` and name `topos_generate_depgraph` as optional. The flag is advice only: it never sets `next_tool` or `blocked_by`, is not repeated for a re-check of the same edit, and is omitted when no graph is loaded. The assessment markdown shows it as a **Note** line.

- **`topos install opencode`** ([#370](https://github.com/Krv-Labs/topos/pull/370)) — tenth supported harness, registering `mcp.topos` with `"type": "local"` and `command: ["<path>", "mcp"]` in `~/.config/opencode/opencode.json` (or `.jsonc`). OpenCode parses JSONC and uses an array command with no separate `args` key; install handles probe precedence (`opencode.jsonc` > `opencode.json` > `config.json`), strips trailing commas, refuses writes into commented configs with paste-ready advice, and heals path drift idempotently.

- **`topos pr-recap`** ([#379](https://github.com/Krv-Labs/topos/pull/379), [#380](https://github.com/Krv-Labs/topos/pull/380)) — a new command that reviews a pull request (`topos pr-recap 362`), a `--base`/`--head` range, or uncommitted changes, and gives a verdict: **READY**, **NEEDS ATTENTION**, or **BLOCKED**. It exits 0 when the check passes, 1 when a finding reaches the `fail_on` level, and 2 on error. Each finding names the file and function, says what changed, and suggests a fix. Sixteen gates cover:
  - pillar regressions: `pillar_lost`, `pillar_inherited`, `score_drop`;
  - new files: `new_file_insecure`, `new_file_slop`, `new_file_pillar`;
  - refactors that split files: `split_secure_rise`, `split_moved_growth`, `split_bloat`;
  - score changes with no real structural change: `cosmetic`, `suspicious`;
  - files that could not be scored: `incomplete`;
  - coupling: `import_cycle`, `fan_in_growth`, `blast_radius`.

  Code that only moved between files is traced and reported as `moved_pillar`, so it doesn't count as a loss. The coupling gates use the two GitNexus graphs, which are cached per PR in the git common dir. On a terminal the command asks before building them; in CI it builds them by default. Output is a card by default, or `--format github` for a PR comment, `--verbose`, or `--json` (schema `topos.pr_recap.v3`). Other flags: `--info`, `--strict`, `--preset`, `--yes`, `--no-input`, `--no-coupling`, `--max-files`.

- **`[pr_recap]` settings in `.topos.toml`** ([#380](https://github.com/Krv-Labs/topos/pull/380)) — choose a preset (`relaxed`, `recommended` (the default), or `strict`) or set gates individually to `off` / `info` / `warn` / `block`. Also configurable: `fail_on`, `max_hotspots`, `score_drop` and `fan_in_growth` thresholds, and per-language `import_cycle` severity. `[[pr_recap.waive]]` waives a finding by gate and path glob; each waiver requires a reason and can have an expiry date. Waived findings stay visible but don't affect the verdict. Switch presets with `topos config set --pr-preset`; the `topos config` wizard also offers a PR-gate step.

### Changed

- **MCP keeps one dependency graph per process** ([#375](https://github.com/Krv-Labs/topos/issues/375)) — a second `topos_evaluate_file` no longer rereads the Ladybug store: 15.8 s → 83 ms for a second file on this repo, 15 ms for the same file again. The store is opened once per `(dir, branch, store mtime)` and retargeted per file; `depgraph_status` goes through the same store, so a half-written or wrong-schema store still reports `load_error` / `schema_mismatch`. The graph-freshness answer is cached until the fingerprint, HEAD, or the uncommitted working tree (`git status` plus dirty-file mtimes) changes.

- **The MCP agent contract stops when a file already passes** ([#376](https://github.com/Krv-Labs/topos/issues/376)) — `next_tool` is omitted, with a "stop" action, when every measured pillar passes (IDEAL no longer routes to `topos_evaluate_project`) and when an assess of an unchanged passing file returns `LATERAL_MOVE`. A pillar that was measured and failed still gets a next step; an unmeasured COMPOSABLE (no graph) does not count as failed. Guidance names only the pillars still failing instead of "add COMPOSABLE / SECURE / NAVIGABLE", and the four loop tools' descriptions say when not to call them.

### Fixed

- **Harness detection precision across all platforms** ([#370](https://github.com/Krv-Labs/topos/pull/370)) — `spec.detect` now checks whether each CLI executable or desktop application is actually installed on the machine (searching `$PATH`, standard user bin paths, and desktop application bundles across macOS Apple Silicon/Intel, Windows, and Linux) instead of checking bare dot-directories in `$HOME`. This eliminates false positives where skill managers (OpenClaw, Hermes) or leftover cache folders created `~/.pi`, `~/.cursor`, or `~/.gemini` without the corresponding harness binary ever being installed.

- **Arrow-function components are named from their binding** ([#379](https://github.com/Krv-Labs/topos/pull/379)) — `const Foo = () => …` shows up as `Foo` in `topos inspect` instead of `<anonymous>@line`.

## [0.6.0] - 2026-09-16

### Added

- **Agent Plugins package** ([#310](https://github.com/Krv-Labs/topos/issues/310)) — portable `agent-plugin/` tree (`plugin.json`, `mcp.json`, synced skill) for [Agent Plugins](https://agent-plugins.org/) 1.0 clients, with `scripts/check_agent_plugin.py`.

- **`topos install pi`** ([#345](https://github.com/Krv-Labs/topos/issues/345)) — ninth supported harness, registering `mcpServers.topos` in `~/.pi/agent/mcp.json` and detected by `~/.pi`. pi has no MCP client of its own, so the entry is read by the [`pi-mcp-adapter`](https://github.com/nicobailon/pi-mcp-adapter) extension; install output and `topos status` both carry a note saying so, because a `✓` on an entry no client reads is a silent failure. See [`docs/decisions/cli-harness-install.md`](docs/decisions/cli-harness-install.md) § Harness matrix.

- **pi also gets the skill route, which works without any extension** ([#345](https://github.com/Krv-Labs/topos/issues/345)) — because an MCP entry alone configures nothing on pi, `topos install pi` additionally references an already-installed topos skill directory from `settings.json`'s `skills` array. It is the one harness with two artifacts, and topos still never writes skill content: it appends one directory path, and skills stay ClawHub / Hermes / openclaw's. Three outcomes — the skill is already on pi's default scan path (nothing written, reported as `discovered`), it lives in `~/.agents/skills` or `~/.claude/skills` (referenced), or it isn't installed (nothing written, with the `openclaw skills install` command). `topos status --json` reports this as a `skillRef` object on the pi row, never folded into the harness verdict, and `topos uninstall pi` removes the path and drops an emptied `skills` key.

### Fixed

- **`topos evaluate --json` and every MCP structured payload are byte-deterministic** ([#332](https://github.com/Krv-Labs/topos/issues/332)) — map keys now come out in sorted order instead of `RandomState` order, so two runs over unchanged code produce identical bytes. The CLI builds `serde_json` with `preserve_order` and links the MCP crate, so every `HashMap` reaching the wire serialized in a different order on every process, defeating diffs and caches downstream. Every serialized map — `scores`, `dimensions`, `pillars`, `raw_metrics`, `interpretation`, `metric_locations`, `score_deltas`, `metric_deltas`, and the project rollups — is a `BTreeMap`. No shape change: JSON objects carry no ordering contract and the emitted JSON Schema is identical.
- **Discovery and path filtering robustness** ([#352](https://github.com/Krv-Labs/topos/issues/352), [#334](https://github.com/Krv-Labs/topos/issues/334), [#335](https://github.com/Krv-Labs/topos/issues/335), [#358](https://github.com/Krv-Labs/topos/pull/358)) — evaluating directories with 0 supported source files exits cleanly with an info notice (while respecting `--failures`), ambiguous root-only skip directory names (`coverage`, `build`, `out`, `dist`, `env`) are scoped to the repository/scan top level so nested submodules are scanned, built-in ignore defaults skip minified files (`*.min.*`), fixtures, vendor paths, testdata, `__snapshots__`, and `@generated`/`auto-generated` header variants, `.toposignore` is loaded from both scan and git roots, and fingerprinting and MCP freshness share the unified path skip checker.
- **TypeScript generic type imports and dynamic subscript accesses** ([#347](https://github.com/Krv-Labs/topos/issues/347), [#348](https://github.com/Krv-Labs/topos/issues/348)) — inline dynamic type imports in TypeScript generic arguments (`load<typeof import("...")>()`, `load<import("...")>()`) are sanitized during AST dispatch so tree-sitter parses the call expression cleanly without misidentifying `<` as a binary comparison operator and failing parse validation. In addition, `subscript_expression` is mapped to `MemberExpr` in the JavaScript/TypeScript UAST mapper, preventing defensive bracket lookups (`obj[key]`) from dropping to `Unknown` or being misclassified as dangerous execution call sinks.

### Changed

- **Passing pillars with a near-zero score render `! WARN`, not `✓ PASS`** ([#350](https://github.com/Krv-Labs/topos/issues/350)) — `✓ PASS 0%` read as a contradiction. In the multi-file card the status keys off the weakest file, since that row prints both AVG and MIN and either one at near-zero next to a `✓` is the same contradiction. Policy is untouched: gates alone decide pass/fail, the threshold feeds no verdict or exit code, and `--json` is unchanged.

### Breaking

- **Graphify integration removed** (~1,680 production lines). Every signal it provided was already available from the GitNexus/MDG graph Topos loads for COMPOSABLE, usually at better fidelity — full `startLine`/`endLine` spans instead of point anchors, a first-class `Community` node label with `MEMBER_OF` edges instead of a bare Louvain field, and a continuous `confidence: f64` + `reason` instead of a three-value enum. It had no production consumer, no CI coverage, and no agent-facing recommendation, and it wrapped a pre-1.0 external tool with a documented history of schema breaks. See [`docs/decisions/refactor-suite.md`](docs/decisions/refactor-suite.md) § Removed target and issue [#325](https://github.com/Krv-Labs/topos/issues/325).

  Removed public surface — **clients calling any of these will break**:

  - **MCP tool `topos_generate_graphify_graph`** is gone. There is no replacement; nothing else generated that graph.
  - **`topos_refactor(target="graphify")`** is gone, along with the `graphify_dir` parameter on `RefactorInput` and the `graphify_orphan` / `graphify_fragile_edge` hotspot kinds. `topos_refactor` now accepts `cycles`, `dependencies`, and `process` only; a `graphify` target is rejected as an invalid enum value.
  - **CLI `topos graphify generate` and `topos graphify orphans`** are gone. `topos graphify` now errors as an unknown subcommand.
  - The `TOPOS_GRAPHIFY_TIMEOUT` and `GRAPHIFY_OUT` environment variables are no longer read.

- **MCP tool count drops from 18 to 17**, and the tool-definition **context budget shrinks accordingly**: the wire surface every agent session pays for on every request went from 39,584 to 38,668 characters (~9,896 → ~9,667 approximate tokens). The ratchet in `topos/mcp/src/context_budget.rs` was moved **down** from 40,500 to 39,500. Resource count (7) and prompt count (1) are unchanged.

### Changed

- **MCP SDK upgraded to `rmcp` 3.x.** ([#264](https://github.com/Krv-Labs/topos/issues/264), [#324](https://github.com/Krv-Labs/topos/pull/324), [#337](https://github.com/Krv-Labs/topos/pull/337)) The server now advertises and serves the MCP `2026-07-28` revision: a client may open the session with `server/discover` as its first frame instead of `initialize`, and gets back supported protocol versions, capabilities, and instructions. The legacy `initialize` handshake is unchanged, as are all 18 tools, 7 resources, and 1 prompt — same names, same schemas, same results. Every revision the SDK knows (`2024-11-05` through `2026-07-28`) still negotiates as itself: rmcp 3.1.0 made the server's supported-version list bound `initialize` negotiation rather than only feed `server/discover`, so that list is now pinned explicitly in the handler to keep an SDK upgrade from moving which revisions Topos will speak.
- **The security overlay decides before it parses** ([#322](https://github.com/Krv-Labs/topos/issues/322), [#331](https://github.com/Krv-Labs/topos/pull/331)) — `overlay_for_file` / `overlay_for_source` built a `ProgramMorphism` before checking the two conditions that make an overlay possible at all (parseable, and SECURE actually failing). Every SECURE-passing file therefore paid a full tree-sitter parse whose only consumer was an early `return None`, and `overlay_for_file` re-read from disk a file `classify_file` had just read. The guards now run first. Most visible in the project loop, which calls `overlay_for_file` once per file: on a clean codebase that was one wasted read + parse per file. `topos_inspect_code` on a SECURE-clean 1820-line Rust file drops from 118.5 ms to 99.8 ms (~16%). Verdicts, findings, and acknowledged risks are unchanged — verified by diffing `topos evaluate --json` across both binaries on corpora exercising both the firing and passing paths.

## [0.5.1] - 2026-08-08

### Fixed

- **`cfg.cyclomatic` remediation no longer advises an action that worsens the metric it cites** ([#286](https://github.com/Krv-Labs/topos/issues/286), [#318](https://github.com/Krv-Labs/topos/pull/318)) — `cfg.cyclomatic` is a whole-file sum, so extracting a helper preserves the decisions and adds a function, moving the number up. The guidance now names the actual levers for a whole-file sum (collapse redundant decisions, or split the file) and surfaces the trade-off against `ast.max_function_complexity` rather than implying the two align.

### Changed

- **Ranking-list sorts evaluate each row's gates once** ([#305](https://github.com/Krv-Labs/topos/issues/305), [#320](https://github.com/Krv-Labs/topos/pull/320)) — project ranking comparators called `gate_metrics_for` per comparison, cloning each row's full `raw_metrics` map and reclassifying, for O(n log n) gate evaluations. Rows are now decorated with precomputed keys once, sorted, and projected back. Ordering and list membership are unchanged (verified by comparing `topos_evaluate_project` payloads across both binaries).
- **Metric-location generation parses once per request** ([#306](https://github.com/Krv-Labs/topos/issues/306), [#319](https://github.com/Krv-Labs/topos/pull/319)) — SIMPLE and NAVIGABLE location collectors each built their own `ProgramMorphism` for the same single-file request. One morphism is now built and shared. Response shape and span ordering unchanged.
- **CFG builder tracks continue targets directly** ([#307](https://github.com/Krv-Labs/topos/issues/307), [#317](https://github.com/Krv-Labs/topos/pull/317)) — after switch `break` handling moved to `break_stack`, `LoopContext` held a single field. Replaced with `continue_stack: Vec<usize>`. No edge-contract change.

## [0.5.0] - 2026-08-07

### Added

- **MCP Registry publishing** now runs after a successful PyPI release using GitHub OIDC; the publisher binary is version-pinned and checksum-verified before receiving publication credentials.
- **Gate-first project ranking lists** add `hard_fails`, `leaf_composable_zeros`, and `maintainability_giants`; `worst_files` remains deprecated for one release. Agent guidance starts from the first actual gate failure rather than a score-only ordering.
- **Full LadybugDB ingestion** discovers every node-label table, loads real node properties, and preserves `confidence` and `reason` on `CodeRelation` edges.
- **NAVIGABLE — a fourth evaluation pillar for agentic cognitive load.** Measures how expensive a file is for an LLM agent to read, reason over, and safely change, via **Semantic Compositional Divergence**: `Σ depth(u)·ln(1 + fanout(u))` over the scope-forming nodes inside each function, gated on the per-function maximum (`nav.max_function_divergence`). Computed from the same UAST as SIMPLE, so it needs no external tooling and is always available across all six supported languages.

  NAVIGABLE is deliberately orthogonal to SIMPLE: SIMPLE counts *branches*, NAVIGABLE measures *nesting*. A flat function scores `0.0` no matter how many branches it has, while the same branches nested four deep score badly. Nesting is what keeps predicting LLM task failure once code length is controlled for. Ternaries and short-circuit boolean operators are excluded — expression-level branching opens no block, and counting it would re-measure SIMPLE.

  A failing gate resolves to the offending functions worst-first with real line spans, so it becomes an actionable `refactor_target` (`extract_helper`) rather than an un-fixable verdict.

- **🏆 PLATINUM medal tier** — awarded when all four pillars pass.

- **`navigable` accepted everywhere a pillar is named** — `--priority navigable`, `.topos.toml` rankings, the `topos config` interactive selector, and MCP `preferences.ranking`.

### Fixed

- **CFG metric correctness** restores nesting depth at branch joins, excludes module preambles such as Go `package` clauses from implicit callables, and aligns equivalent fixtures across supported languages. `cfg.nesting_depth` remains diagnostic and `cfg.cyclomatic` remains advisory.
- **CFG switch and try/catch/finally semantics** route switch `break` to the match join, model handlers as exception targets, and ensure normal, return, and throw paths traverse nested `finally` blocks correctly.
- **C++ declaration and GitNexus fingerprint parity** maps header prototypes and pure-virtual declarations as functions and writes fingerprints beside the resolved branch-scoped graph store.
- **CLI four-pillar ranking compatibility** uses `RANKING_LEN` throughout the info browser so NAVIGABLE rankings compile and display consistently.
- **File-level COMPOSABLE now gates only outward dependency burden:** `mdg.fan_out <= 10`. Fan-in measures responsibility/change-impact radius, so a popular interface or shared utility no longer fails merely for having many callers. All dependency readings remain in `inspect`; instability, main-sequence distance, and fan-in also remain scored advisories that drive refactor guidance. The cap was calibrated on 2,979 production files across Python, Rust, TypeScript, and MCP cohorts (4.3% failures with equal ecosystem weight); the literature supports file/program-unit coupling as a risk signal, not a universal numeric cutoff. See [`docs/decisions/file-level-composable.md`](docs/decisions/file-level-composable.md).
- **COMPOSABLE distance mode reads the right graph.** `coupling_gate_input` decides whether an instability reading is real from module-level `mdg.coupling` (`Ca + Ce`), not from symbol-level `mdg.fan_in`/`mdg.fan_out`. A pure trait/interface module makes no calls, so its fan is legitimately zero while it carries real `IMPORTS` edges — `topos/engine/src/graphs/base.rs` sat exactly on the main sequence (`A = 1.0`, `I = 0.0`, `D = 0.0`) and still scored COMPOSABLE at 0.0.
- **`ProjectEvaluationResult.leaf_composable_zeros` is deprecated** — always empty, kept one release for wire compatibility. The structural-leaf carve-out existed to keep instability failures out of `hard_fails`; with instability advisory there is no hard fail to suppress.
- **Martin instability is no longer a file-level gate.** `I = Ce / (Ca + Ce)` has resolution `1 / (Ca + Ce)`; with a single coupling edge the balanced band `[0.3, 0.7]` is unreachable by construction. The reading remains visible and scored for architectural diagnosis, while any future package-stability verdict will use package-scoped measurements rather than projecting a package model onto files.

### Changed

- **Agent contracts share one prelude** for composability, parse, grade-cap, and security signals across evaluate, assess, project, and depgraph paths. The project contract keeps verification gates even when no `worst_files` rows exist.
- **`Ω` extended from 8 to 16 elements.** `G_qual` gains a fourth generator, so the subobject classifier is now a 4-cube. Medal tiers band on the count of satisfied pillars: 4 → PLATINUM, 3 → GOLD, 2 → SILVER, 1 → BRONZE, 0 → SLOP. `Omega`'s lattice operations were already generic over the cover relation and needed no change.
- **Preference weights are now `8 / 4 / 2 / 1`** down the ranking, preserving the strict lexicographic order.
- **Default ranking is now `SIMPLE ≻ NAVIGABLE ≻ SECURE ≻ COMPOSABLE`.** The two pillars an agent can always compute and always fix inside one file rank highest — both are UAST-derived and need no external tooling. `SECURE` follows (local, but zero-tolerance, so a blocker rather than a gradient). `COMPOSABLE` ranks **last** because it requires an external GitNexus graph, degrades to unavailable without one, and measures the file's interactions with the wider dependency graph — so it is the right thing for a relaxation walk to concede first when `coupling_available` is `false`. Consequences: the default `fallback_target` is `SIMPLE_NAVIGABLE` (was `SIMPLE_COMPOSABLE`), one step below `IDEAL` is `SIMPLE_SECURE_NAVIGABLE`, and `next_step` from `SLOP` is `COMPOSABLE`. The published order table in `topos://docs/preferences` changed with it.
- **`Priority::default()` is now `Simple`, not `Secure`** — it previously disagreed with MCP's `resolve_priority(None)`, which already returned `Simple`, and now matches the head of the default ranking. All three defaults agree.
- **`--priority <pillar>` with nothing configured now bases the ranking on the default preferences** rather than `Generator::ALL` declaration order. `Generator::ALL` remains display/column order, which is not a preference statement.
- Deleted the unused `WeightProfile` rather than growing it a fourth field.

### Breaking

- **Parse-blocker code normalized to `parse_failures`.** Single-file `agent_contract.blocked_by` and `risk_flags` previously emitted singular `parse_failure`; field names are unchanged.
- **Project evaluation adds three ranking-list fields** (`hard_fails`, `leaf_composable_zeros`, and `maintainability_giants`) and deprecates `worst_files` for one release.
- **`IDEAL` now requires all four pillars.** The verdict formerly named `IDEAL` — the top of the three-generator algebra — is now `SIMPLE_COMPOSABLE_SECURE`, and it bands as GOLD rather than the top tier. **CI pinned to `IDEAL` will start failing** on files that pass the original three pillars but fail NAVIGABLE.
- **Medal tiers re-grade in both directions**, since the banding is now over four pillars.
- **`LatticeElement` gains 8 variants** on the MCP wire — a JSON-schema change for clients.
- **A `priority` / `preferences` ranking must list all four pillars.** A three-element ranking in `.topos.toml` is no longer a permutation of `G_qual`; it is dropped and the default order applies, matching the best-effort contract every other malformed key already gets.
- The MCP tool-definition context budget grew from 33,736 to 39,584 chars, from the larger `LatticeElement` and `GeneratorInput` enums appearing in every schema that accepts a verdict or ranking.

### Notes

> **NAVIGABLE thresholds calibrated** on a balanced 6,390-file leaderboard corpus (2026-08-07): `max_function_divergence = 10.0` (p95 `10.37`; ~5.2% gate failure rate) and `divergence_cap = 12.0` (spans p99 across Rust `10.40`, Go `13.64`, and Python `12.31` so scores decay linearly without early flooring). Topos's 176 Rust sources remain a reference ECDF (`p95` `5.65`, p99 `8.62`, max `12.19`).

Docs figures under `docs/source/_static/figures/topos-lattice*.svg` have been redrawn for the full sixteen-element 4-cube (PLATINUM down to SLOP). The benchmark figures (`topos-medal-mix*`, `topos-typical-profiles*`, `topos-library-profiles*`, `topos-bronze-ready*`) still plot the three-pillar corpus run and will be regenerated when the benchmark is re-run under NAVIGABLE.

## [0.4.4] - 2026-08-04

### Added

- **`topos install` / `topos uninstall` / `topos status` for agent harnesses** ([#256](https://github.com/Krv-Labs/topos/issues/256), [#271](https://github.com/Krv-Labs/topos/pull/271), [#278](https://github.com/Krv-Labs/topos/pull/278)) — registers a resolvable MCP server entry across supported harnesses with preview, confirmation, dry-run, backup, and leave-no-trace uninstall behavior. See [`docs/decisions/cli-harness-install.md`](docs/decisions/cli-harness-install.md).
- **`--gitnexus-dir` / `gitnexus_dir` as COMPOSABLE project root** ([#258](https://github.com/Krv-Labs/topos/issues/258), [#270](https://github.com/Krv-Labs/topos/pull/270)) — derives freshness and generation from the graph store's parent so nested or absolute overrides analyze the intended project.

### Fixed

- **Evaluate summary floor and COMPOSABLE notices** — keeps setup output out of JSON, presents recoverable graph misses consistently, and reports a clean SLOP floor.
- **`topos evaluate` language inference for named files** ([#289](https://github.com/Krv-Labs/topos/issues/289)) — infers every supported suffix unless `--language` is explicitly supplied as a filter.
- **`cfg.nesting_depth` loop handling** ([#288](https://github.com/Krv-Labs/topos/issues/288)) — computes static depth on the forward CFG without loop back-edge inflation.
- **First-run COMPOSABLE generation with `--gitnexus-dir`** ([#287](https://github.com/Krv-Labs/topos/issues/287)) — treats an in-root store that does not exist yet as missing and eligible for generation.
- **Graphify edge loading and bounded reads** ([#214](https://github.com/Krv-Labs/topos/issues/214), [#268](https://github.com/Krv-Labs/topos/pull/268)) — supports `links` or `edges` and rejects oversized graph files before parsing.
- **Root containment for symlinks and `..`** ([#215](https://github.com/Krv-Labs/topos/issues/215), [#269](https://github.com/Krv-Labs/topos/pull/269)) — canonicalizes existing path prefixes before accepting missing leaves.
- **MCP registry metadata no longer ships a broken PyPI index URL** ([#276](https://github.com/Krv-Labs/topos/pull/276), [#277](https://github.com/Krv-Labs/topos/pull/277)) — drops duplicate index arguments and adds a CI invariant.
- **Rust locals named `raw` parse again** ([#285](https://github.com/Krv-Labs/topos/issues/285)) by upgrading `tree-sitter-rust`.

### Changed

- **Document JS/TS `switch_statement` → `MatchStmt` as intentional** ([#213](https://github.com/Krv-Labs/topos/issues/213), [#266](https://github.com/Krv-Labs/topos/pull/266)).
- **Release tags must match Cargo and wheel versions** ([#217](https://github.com/Krv-Labs/topos/issues/217), [#267](https://github.com/Krv-Labs/topos/pull/267)).

### Breaking

- **Harness install targets MCP registration only** ([#278](https://github.com/Krv-Labs/topos/pull/278)); combined skill installation is replaced by separate Cursor and VS Code MCP targets.

## [0.4.3] - 2026-07-28

### Added

- **First-class CLI terminal UX restored** ([#251](https://github.com/Krv-Labs/topos/pull/251)) — `topos evaluate` prints one stable pillar summary instead of streaming every file; TTY progress stays on stderr. `--info` adds a bounded weak-file drill-down; `--failures <pillar>` lists failing paths. New `topos config` interactively sets evaluation priority and writes `.topos.toml`.
- **Unified `--priority` flag** ([#255](https://github.com/Krv-Labs/topos/pull/255)) — `topos evaluate` and `topos config set` accept either a single pillar or a full comma-separated ranking; on-disk schema collapses to one `priority` key (legacy `preferences` still loads for one release).

### Changed

- **`topos inspect` and supporting CLI commands** — actionable single-file detail, medal tier in the evaluate footer, clearer composable-unavailable and diagnostic-score guidance; Rust CLI docs refreshed and Python-era references removed.

## [0.4.2] - 2026-07-26

### Fixed

- **Rebuild release artifacts without spurious OpenSSL linkage** — v0.4.1 macOS CLI and PyPI wheels linked Homebrew `openssl@3` paths and aborted under library validation; source fixes landed in PR [#246](https://github.com/Krv-Labs/topos/pull/246) but users still received the broken v0.4.1 binaries until this release.

### Changed

- **Drop stale OpenSSL from PyPI wheel and Glama Docker builds** — remove unused `openssl@3` / `libssl-dev` install steps from the maturin wheel job; CI already rejects macOS wheels with non-system dylib linkage.

## [0.4.1] - 2026-07-25

### Fixed

- **Project-row SECURE score now matches its pillar score under an active security overlay** — `evaluate_project`'s per-file `scores.secure` and `pillars.secure.score` could disagree when an allowlisted/acknowledged risk was in effect, because the overlay-adjusted classification used for `pillars` hard-coded the score to 1.0/0.0 instead of keeping it raw. `pillars.secure.achieved` and `lattice_element` still reflect the overlay-adjusted verdict; only the score is now always raw, matching the existing single-file `evaluate` behavior. (Closes [#232](https://github.com/Krv-Labs/topos/issues/232))

## [0.4.0] - 2026-07-25

Baseline: **`topos-mcp==0.3.12`** (last Python release on PyPI). v0.4.0 is a Rust rewrite aimed at drop-in parity for scoring semantics and agent workflows on the same inputs, with documented exceptions called out below. Items not listed under **Intentional changes** are intended to match 0.3.12 behavior; where the Rust port regressed during migration, **Fixed** entries restore Python semantics.

### Parity with `topos-mcp==0.3.12`

- **Three-pillar scoring** — same gate thresholds, lattice medals, preference walk, and assess/evaluate/compare/coverage/depgraph/refactor tool semantics when given the same file, flags, and `.gitnexus` state. All 18 MCP tools, 6 `topos://docs/*` resources, and the `topos_refactor_until_ideal` prompt are preserved (argument shape is flat top-level JSON, not a FastMCP `params` wrapper).
- **CLI surface** — `topos evaluate`, `inspect`, `compare`, structural test coverage, `depgraph generate`, and advisory `refactor`/`graphify` subcommands. Pass **`--no-composable`** (CLI) or **`no_composable: true`** (MCP) to reproduce 0.3.12's opt-in COMPOSABLE behavior (no auto-generation, read existing `.gitnexus` only).
- **SECURE allowlisting** — #168/#174 consistency ported to Rust: taint findings resolve via `sink_info.sink_type`; allowlist matching is per-finding; one-off `--allow` acknowledges risk without stripping the grade cap.
- **SIMPLE complexity** — decision-form counting restored (#142): short-circuit booleans, ternaries, comprehensions, `with`/`assert`, per-handler `except`/`catch`. Gate threshold unchanged (`<= 10.0`).
- **Rollups and gates** — multi-file verdict is the lattice meet (∧) of per-file Ω verdicts; files missing a dimension representation (e.g. no MDG) no longer drag the project rollup down; refactor suggestions use the same gate inputs as the scorer; gates fail closed on `NaN`; `taint_flow_paths` is deterministic.
- **CLI inspect JSON** — parseable on first run in a fresh repo; text mode exits `1` on parse failure; `--json` scores are 0–100 (Python scale). `TOPOS_DEPGRAPH_TIMEOUT` / `TOPOS_GRAPHIFY_TIMEOUT` disable the deadline instead of panicking on non-finite values.

### Intentional changes from `topos-mcp==0.3.12`

- **SECURE gate stays CPG-native; Sighthound is advisory-only** — 0.3.12 let a `sighthound` binary on `$PATH` *replace* `cpg.dangerous_calls`/`cpg.taint_flows` for the gate when present. v0.4.0 always gates on native CPG probes; embedded Sighthound only enriches `security_findings`. See [`docs/decisions/refactor-suite.md`](docs/decisions/refactor-suite.md) and the SECURE section of `README.md`. Force CPG-only detail with `TOPOS_DISABLE_SIGHTHOUND=1`.
- **`match`/`switch` counted per case arm** (#151/#153) — 0.3.12 counted a whole `match`/`switch` as one decision; v0.4.0 counts one branch per arm (stricter SIMPLE gate, aligns `ast.max_function_complexity` with `cfg.cyclomatic`).
- **COMPOSABLE scored by default** — CLI and MCP detect GitNexus, generate/refresh `.gitnexus` when missing or stale, then score COMPOSABLE in the same call. 0.3.12 required a separate depgraph step (CLI never attached an MDG; MCP read an existing graph only). See [`docs/decisions/composable-by-default.md`](docs/decisions/composable-by-default.md). Opt out: `--no-composable` / `no_composable: true`.
- **Sighthound embedded in-process** — no `$PATH` discovery; compiled into `topos-mcp` for Python/JS/TS/Go rulesets (Rust/C++ still use CPG probes). Deployment change; SECURE gate behavior is covered above.
- **MCP wire shape (breaking for structured-content consumers)** — `structured_content` defaults compact: `raw_metrics` behind `verbose: true`; null/empty fields omitted unconditionally; `topos_assess_*` always compact; `refactor_targets` defaults to `3` (was `0`); `worst_files` is `{filepath, lattice_element}` not full row clones; new `binding_constraint` field; gating targets rank ahead of advisory `cfg.cyclomatic` when no pillar preference is given. Restore partial payload with `verbose: true`; disable targets with `refactor_targets: 0`.

### Added

- **Server build identity, and self-reported stale-process detection.** Determining which of several registered Topos servers a host was actually running — and whether it held the binary you just built — previously meant `stat`, `pgrep`, `ps`, and `strings` on the executable. The server now answers it:
  - `serverInfo.version` carries semver build metadata (`0.4.0+build.<epoch>`), so two builds of the same branch are distinguishable. It rides on the existing field: no new surface and no agent-context cost, and it renders in the host's server list where a local build is told apart from a registry-installed one.
  - A new `topos://build` resource reports version and build time, executable path, resolved file root, pid, and staleness. It is a resource rather than a tool deliberately — resources are read on demand, so it costs nothing in the always-listed tool surface.
  - **Every tool response is prefixed with a stale-server warning when, and only when, the binary on disk has been rebuilt since the process started.** A rebuild does not replace a running server, since the MCP host owns the process; this makes that visible instead of leaving two timestamps to compare. Healthy responses are unchanged, so the compact payload is unaffected. It cannot be advertised in `instructions` instead: those are built at `initialize`, when a just-started process is never stale.
  - `topos-mcp --version` (and `--help`) now work. Previously the binary answered a version query by waiting for an `initialize` frame that never arrived and then reporting a closed connection, which reads like a broken install.

  The build timestamp is the executable's own mtime read at runtime, not a value embedded by a `build.rs`: a build script stamping a timestamp must rerun on every build to stay accurate, forcing a relink each time, and a cached value can report a build that never happened. No new dependency and no build script were added.
- **Sighthound SAST engine embedded directly**: the [Corgea/Sighthound](https://github.com/Corgea/Sighthound) pattern-matching + taint-flow scanner is now a compiled-in library dependency of `topos-mcp` (not an external CLI discovered on `$PATH`). SECURE findings for Python/JavaScript/TypeScript/Go come from Sighthound's embedded rulesets in-process; Rust/C++ fall back to the local CPG probes. Set `TOPOS_DISABLE_SIGHTHOUND=1` to force the CPG-probe path.
- **`topos mcp` subcommand**: the `topos` CLI binary now launches the in-process Rust MCP server, so the single `topos` binary is both the CLI and the MCP server (the VS Code extension invokes `topos mcp`). The standalone `topos-mcp` binary remains the PyPI-wheel entry point.
- **`topos depgraph generate` CLI subcommand restored.** Thin wrapper over the same `generate_depgraph` / `depgraph_status` paths the MCP `topos_generate_depgraph` tool uses (closes [#206](https://github.com/Krv-Labs/topos/issues/206)).
- **Graphify knowledge-graph integration (issue #150, Phase 1)**: a subprocess adapter, a from-scratch `graph.json` parser, and an orphan/fragile-edge detection probe, wired into `topos_refactor(target="graphify")`, a new `topos_generate_graphify_graph` MCP tool, and a new `topos graphify generate|orphans` CLI subcommand. Purely advisory — never feeds SIMPLE/COMPOSABLE/SECURE.
- **OpenClaw / Hermes agent skill:** Canonical skill at `skills/topos/SKILL.md`, ClawHub publish workflow, and `scripts/check_skill.py` version sync. ([#185](https://github.com/Krv-Labs/topos/pull/185))
- **`EvaluationResult.binding_constraint`.** The single gating metric costing a pillar its `achieved`: pillar, metric, value, threshold, and span. It is the top-ranked `"fix"` refactor target projected down to those fields, so it cannot disagree with `refactor_targets`, and it is omitted when only advisory metrics are out of band — which is what makes the common `achieved: true` / `score: 0.0` combination readable.

### Changed

- **MCP server rewritten in Rust (`topos-mcp` crate)**: the entire `topos/mcp/**` Python package is reimplemented as a Rust `rmcp` stdio server — every tool calls directly into `topos-core`. The `topos-mcp` PyPI package is now a thin maturin `bin` wheel with zero Python runtime dependencies.
- **All computation centralized in `topos-core`**: persistent-homology cycle basis, Forman-Ricci curvature engines, process graph, and MDG/process curvature probes moved out of `topos-pyo3` into `topos-core` (`functors::curvature`, `functors::probes::{cfg::homology,mdg::curvature,process::curvature}`, `graphs::process`). The `topos-pyo3` crate is removed.
- **Characteristic morphism χ_S moved to `core/`**: `characteristic_morphism.rs` now sits alongside `omega`, `morphism`, `object`, and `category` in `topos-core/src/core/`, not under `evaluation/`.
- **Tree-sitter is the sole AST engine**: no alternative parser backends are carried forward.
- **COMPOSABLE is scored by default, everywhere** — see **Intentional changes** above. Shared resolver: `topos_mcp::evaluation::ensure_gitnexus_dir`. MCP evaluate tools move to `read_only_hint: false` / `open_world_hint: true`; `topos_evaluate_file` is `async` with blocking offload. Flags: CLI `--no-composable` / `--gitnexus-dir <dir>`; MCP `no_composable` on evaluate tools.
- **Per-function complexity entries no longer skip `pub fn`s (wire-visible).** Rust migration bug: gate metric and `metric_locations`/`refactor_targets`/`binding_constraint`/`topos_inspect_code` entries disagreed when name resolution failed on `pub fn`s. Entries now cover those functions; gate metric unchanged but Rust files gain targets they never surfaced before.
- **`topos_inspect_code` now scores COMPOSABLE (closes #216).** Resolves the graph through the same helpers as `topos_evaluate_file`; takes `gitnexus_dir` and `no_composable`. The `code`-string form unchanged (no file → no module → SIMPLE/SECURE only).
- **`refactor_targets[0]` is the top gating target when no pillar preference is given.** Gating tier leads over advisory `cfg.cyclomatic` (#193); agent docs relabel `cfg.cyclomatic` as advisory. With `preferences.ranking` supplied, stated pillar order still wins.
- **`topos_generate_depgraph` caps GitNexus child output** at 200 bytes with an elision marker on `message`, `error`, and markdown. CLI still prints GitNexus output in full on stderr.
- **MCP evaluation responses default to a compact shape** — see **Intentional changes** above for the full wire contract and restore paths.

### Removed

- **The legacy Python implementation is deleted**: `topos/` (MCP, functors, graphs, core, evaluation, CLI, utils) and the Python `tests/` suite; PyInstaller onefile build (`scripts/build-binary.sh`, `scripts/lazy_exports.py`, `packaging/macos-entitlements.plist`); Sphinx `docs/source/api/` autodoc pages. CI and release are Rust-only (cargo test/clippy/fmt + stdio smoke test; binaries via `cargo build`, PyPI `bin` wheels via maturin). See `docs/source/architecture.rst`.

### Fixed

- **Deeply nested source no longer overflows the stack.** UAST clone/drop/equality, CFG construction, callable discovery, and PDG dataflow are iterative; CFG builder is an explicit task machine; CPG node collection is O(n). Golden edge-shape contracts for all six languages lock pre-rewrite CFG output (closes [#226](https://github.com/Krv-Labs/topos/issues/226)–[#229](https://github.com/Krv-Labs/topos/issues/229)).
- **`topos inspect --json` emits parseable JSON on the first run in a repository.** COMPOSABLE-by-default subprocess output no longer lands inside the JSON document; captured when `--json` is set.
- **The MCP agent docs and `topos_refactor_until_ideal` prompt taught a call shape the server rejects.** Flat top-level args (no FastMCP `params` wrapper); regression tests pin docs to the registered router.
- **`ast.max_function_complexity` restores 0.3.12 decision-form counting via UAST** (closes [#142](https://github.com/Krv-Labs/topos/issues/142)): forms the Rust port initially dropped — see **Parity with 0.3.12**.
- **`cfg.cyclomatic` / `ast.max_function_complexity` now count `match`/`switch` per case arm** (completes #151/#153) — **intentional break** from 0.3.12; see **Intentional changes** above. Also fixes discriminant-less Go `switch` over-count.
- **Multi-file rollup is now the true lattice meet** — restores consistency 0.3.12 should have had: `combine_dimensions` now takes ∧ of per-file Ω verdicts, not `min(score) ≥ score_floor`.
- **Project rollup no longer penalized by files that never evaluated a dimension** — missing pillar key (e.g. no MDG → no `composable`) leaves that pillar out of the meet.
- **Refactor suggestions can no longer fire on a gate the scorer passed** — both paths use shared `coupling_gate_input`.
- **Gates fail closed on `NaN`.**
- **`taint_flow_paths` is deterministic** — ties break by `(width, start_byte, id)`.
- **One-off `--allow` acknowledges risk instead of stripping it** — grade cap fires correctly on acknowledged SIMPLE+COMPOSABLE files.
- **`TOPOS_DEPGRAPH_TIMEOUT` / `TOPOS_GRAPHIFY_TIMEOUT` no longer panic** on non-finite or out-of-range values.
- **Version is 0.4.0** across `Cargo.toml`, `.mcp/server.json`, and the VS Code extension.

## [0.3.12] - 2026-07-20

### Added

- **Sighthound/Corgea SECURE Outsourcing:** Deprecates Python-based pattern matching and BFS taint-path tracing on the Code Property Graph (CPG) by outsourcing security analysis directly to Corgea/Sighthound when available on system `PATH`. When `sighthound` is present, Topos invokes it to parse JSON-formatted findings and maps them into standard `cpg.dangerous_calls` and `cpg.taint_flows`. If `sighthound` is absent, Topos gracefully falls back to local CPG danger and taint probes. (Closes [#130](https://github.com/Krv-Labs/topos/issues/130))
- **OpenWiki engineering wiki:** Regenerated repository documentation under `openwiki/` (architecture, workflows, domain concepts, operations, integrations) with CI refresh on merges to `main`. ([#169](https://github.com/Krv-Labs/topos/pull/169))

### Changed

- **VS Code extension package manager:** Migrated `extensions/vscode` from npm to pnpm (`packageManager: pnpm@11.8.0`), updated CI/release workflows to `pnpm/action-setup` with frozen lockfile, and publish with `vsce --no-dependencies`. GitNexus install hints now prefer `pnpm add -g` with npm fallback. ([#175](https://github.com/Krv-Labs/topos/pull/175), closes [#71](https://github.com/Krv-Labs/topos/issues/71))

### Fixed

- **Consistent allowlisting for Sighthound SECURE metrics:** Standardized `cpg.security_metrics` to filter Sighthound findings and local CPG probes through the same active engine, resolving discrepancies where Sighthound-only findings stayed active while `secure_adjusted` passed. Sighthound taint findings now correctly resolve to the actionable sink operation (`sink_type`) instead of the containing function name, ensuring consistent suffix-aware allowlist mapping. (Closes [#168](https://github.com/Krv-Labs/topos/issues/168), [#174](https://github.com/Krv-Labs/topos/pull/174))
- **VS Code extension failed binary downloads:** Deferred creation of the download destination stream until the HTTP response is confirmed as 200, preventing redirects and non-200 responses from leaving an empty file on disk. (Closes [#173](https://github.com/Krv-Labs/topos/issues/173), [#172](https://github.com/Krv-Labs/topos/pull/172))

## [0.3.11] - 2026-07-13

### Changed

- **COMPOSABLE no longer gates raw instability alone for languages with Abstractness support**: the `mdg.instability` gate (fixed `[0.3, 0.7]` band) flagged well-structured layered modules as failing — stable leaves (constants, error types, I≈0) and unstable orchestrators (`main.rs`/bootstrap wiring, I≈1) both got penalized even when architecturally intentional, because a raw-instability band ignores Robert Martin's own second axis. `Φ_COMPOSABLE` now pairs instability with a new `mdg.abstractness` metric (fraction of a module's type declarations that are abstract — trait/interface/protocol vs. concrete struct/class/enum) and gates on Distance from the Main Sequence (`mdg.main_sequence_distance = |A + I - 1|`, threshold `≤ 0.5`) instead, whenever abstractness is available. A concrete, unstable orchestrator now sits on the main sequence (D≈0) and is not penalized. Added a symmetric role-based exemption (`is_stable_leaf_module`: a declarations-only module with no branching control flow) for the "stable concrete leaf" case, which distance alone doesn't resolve — mirroring Martin's own accepted "Zone of Pain" exception. Scoped to Python, Rust, Go, TypeScript, and C++ files with countable type declarations; JavaScript (which has no abstract-type concept in the language) keeps the original instability-band gate unchanged. `main_sequence_distance_max` (0.5) and `stable_leaf_instability_max` (0.05) are first-pass provisional thresholds, not yet run through the PyPI corpus ECDF calibration the other COMPOSABLE constants received. Closes [#124](https://github.com/Krv-Labs/topos/issues/124).
- **`is_stable_leaf_module` no longer exempts modules with executable code**: the predicate only checked for absent branching control flow, so a declarations-only-*looking* module that still contained top-level calls or function/method definitions could wrongly claim the "Zone of Pain" distance exemption. `CallExpr`, `FunctionDecl`, and `MethodDecl` now also disqualify the leaf exemption.

### Fixed

- **C++ UAST mapper declaration node names now match the `tree-sitter-cpp` grammar**: `_DECLARATION_TYPES` was copy-pasted from the Python/Rust mappers and referenced node kinds that don't exist in C++'s grammar, so every C++ class/struct/enum/union mapped to `Unknown` with no `TypeDecl`/`typeKind` to hang Abstractness off of. C++ now has a working `extract_type_attributes` (pure-virtual-method to `abstractClass`) and is included in `_ABSTRACTNESS_SUPPORTED_LANGUAGES`, which is what unlocks C++ in the Distance-from-Main-Sequence gate above. Closes [#158](https://github.com/Krv-Labs/topos/issues/158).
- **COMPOSABLE scored 0% for isolated files once Abstractness was available**: `calculate_coupling`'s "no signal" fallback (`mdg.instability = 0.5` when a file has zero measured fan-in/fan-out) sat in the optimal band under the old raw-instability gate (quality 1.0), but the same fallback value combined with the common `mdg.abstractness = 0.0` case (no type declarations) put `mdg.main_sequence_distance` exactly at its calibrated ceiling -- passing the gate at the boundary but scoring 0% on the quality curve, and showing `FAIL` in the CLI table despite the file still counting toward an `IDEAL` badge. `Phi_COMPOSABLE` now only switches to distance mode when fan-in/fan-out indicate a real measured signal; files with no coupling data keep gating on raw instability, matching pre-#124 behavior.

## [0.3.10] - 2026-07-11

### Added

- **MCP refactor targets in `topos_evaluate_file`**: `refactor_targets: int = 0` (0 = off, N = cap) returns up to N ranked edit targets — concrete spans with the failing metric, current value vs. threshold, and `recommended_operations` tokens — without a new MCP tool. The agent contract routes targets natively (`next_tool = topos_assess_worktree_change` plus an `edit target …` action) and, when targets were not requested and the verdict is below IDEAL, advertises the option in `next_actions`.
- **Canonical gate specs** (`topos/evaluation/policies/gates.py`): one structured table (pillar, band, granularity, exemption predicates, operation tokens, interpretation prose) now drives the scorers' gate decisions, the suggestion engine, interpretation strings, and refactor targets. Verdict-preserving by construction (characterization grid in `tests/evaluation/test_gate_parity.py`); the entrypoint-module carve-outs are expressed once, so suggestions and targets no longer fire on gates the scorer passes.
- **Consolidated security guidance** (`topos/evaluation/security_guidance.py`): a single dangerous-API → (prose, operations) table, suffix-matched with the danger probe's own matcher, shared by suggestions and refactor targets. A registry-coverage test guarantees every `DANGEROUS_APIS` entry resolves to specific guidance.
- **Ensure-style `topos_generate_depgraph(force=False)`**: no-ops when the graph is current, regenerates when missing/stale/unloadable, and blocks on schema mismatch; `force=true` always regenerates. Results carry `generated` and `state_before`.
- **Unified refactoring suite (Methods Upgrade milestone)**: three new advisory `topos refactor` CLI subcommands and one new MCP tool, `topos_refactor(target="cycles"|"dependencies"|"process", ...)`, none of which affect SIMPLE/COMPOSABLE/SECURE scoring — distinct from this release's `RefactorTarget`/`refactor_targets` (gate-failure edit targets surfaced *inside* `topos_evaluate_file`); these are standalone tools applying new structural-analysis engines. The MCP surface is one tool rather than three specifically to stay under the tool-definition wire-size ratchet (`tests/mcp/test_context_budget.py`); see `openwiki/workflows/agent-and-cli.md` (Advisory refactoring) and `topos_get_doc(topic="workflows")` for the design orientation (three separate tools would each carry a self-contained `outputSchema`, tripling the embedded hotspot schema on the wire). `target=cycles` extracts a fundamental cycle basis on the CFG (new `src/ph.rs` functor) and maps each cycle generator to the source line range it covers, so cyclomatic complexity's count points at actual loops/branches instead of just a number. `target=dependencies` applies balanced Forman curvature (Topping et al., ICLR 2022) to the MDG to name concrete dependency edges worth strengthening. `target=process` applies directed Forman-Ricci curvature (Samal et al.) to GitNexus process graphs (new `topos/graphs/process/`) to find execution "choke points" where many independent call paths funnel through one transition. Both curvature variants share a new `src/frc.rs` Rust engine. (closes [#83](https://github.com/Krv-Labs/topos/issues/83), [#84](https://github.com/Krv-Labs/topos/issues/84), [#86](https://github.com/Krv-Labs/topos/issues/86))
- **Go language support**: Added parsing, mapping, and evaluation support for Go across all three quality dimensions (SIMPLE, SECURE, COMPOSABLE). Introduces `tree-sitter-go` parsing, `GoParser`, a dedicated Go UAST mapper (`mapper_go.py`), and central provider registry dispatching. Registers Go entries in the CPG dangerous-API (`exec.Command`, `syscall.Exec`, etc.) and taint-source (`os.Getenv`, `os.Args`, etc.) registries, and integrates cross-package boundary `IMPORTS` and `CALLS` edge mapping via GitNexus. ([#123](https://github.com/Krv-Labs/topos/pull/123), closes [#72](https://github.com/Krv-Labs/topos/issues/72), [#73](https://github.com/Krv-Labs/topos/issues/73), [#74](https://github.com/Krv-Labs/topos/issues/74))

### Changed

- **Depgraph freshness now sees the working tree** (fingerprint v2): generation records `{head_sha, generated_at}`, and staleness also triggers when any discovered source file was modified after generation — so the evaluate → edit-in-place → assess loop no longer scores COMPOSABLE against a pre-edit graph, and the ensure default regenerates instead of no-opping. v1 fingerprints keep the old SHA-only behavior; non-git dirs now get a sha-less marker so mtime freshness works there too.
- **`SCHEMA_MISMATCH` guidance no longer routes to plain regeneration**: the store was written by a newer GitNexus than the embedded ladybug reads, so regenerating cannot fix it. `topos_depgraph_status` now sets `next_tool = None` with upgrade-Topos / downgrade-GitNexus guidance, matching the generate tool's block message.
- **Suggestion/remediation matching**: longest-key suffix matching fixes `subprocess.Popen` resolving to `os.popen` advice; deserialization (`pickle.loads`, `yaml.load`, `marshal.loads`) and JS timer APIs gain specific operation tokens.
- `RefactorTarget.verify_with` removed — verification guidance lives once on `agent_contract.verification_gates`; per-target `constraints` slimmed to kind-specific lines.
- Agent-contract invariant documented and enforced: `next_tool`/`next_actions` never contradict `blocked_by`; when a target coexists with a setup blocker, `next_actions` carries both the edit step and the setup remedy (regression-tested in `tests/mcp/test_contract_invariant.py`).
- **`include_security_findings` is now a payload gate, never a routing gate**: the security overlay always carries the true active findings, and redaction happens only where results are shaped (`to_evaluation_result`, project file entries). Hiding findings no longer suppresses security refactor targets, secure suggestions, or the `active_security_findings` risk flag — assess and project contracts derive that flag from the allowlist-adjusted verdict (`secure_adjusted is False`) instead of the redactable payload list.

### Fixed

- **Depgraph mtime-drift calibration could trust a corrupted fingerprint**: `_newer_source_file`'s clock-skew calibration derived a threshold from a single `(finished_at, fingerprint_mtime)` sample with no sanity check; a negative or implausibly large `finished_at - generated_at` duration (backward/forward clock jump, or a corrupted fingerprint field) could extrapolate a bogus threshold that silently missed a real in-place edit. The duration is now clamped to `[0, 3600]` seconds, falling back to the flat skew tolerance when out of range, and debug-level logging now tags which freshness method (`content_hash` / `sha_anchor` / `mtime_calibrated` / `sha_only_no_signal` / `legacy_dir_mtime`) decided each verdict. ([#120](https://github.com/Krv-Labs/topos/pull/120))

- **CFG parser `if` branch locating**: Fixed a bug where `_if_branches` used a fixed position to locate the `then` block, causing it to break on Go's `if x := f(); cond {}` init-clause statement, and independently, on any Python, C++, or Rust `if` condition containing a same-line trailing comment. The `then` block is now correctly located by node kind. ([#123](https://github.com/Krv-Labs/topos/pull/123))
- **CFG parser loop body locating**: Fixed a bug where `_loop_body` unconditionally sliced off the first child as a loop condition/iterator, which silently dropped the entire body of Go's condition-less `for {}` loop. The loop body is now correctly located by node kind. ([#123](https://github.com/Krv-Labs/topos/pull/123))
- **CLI language detection for non-Python files**: Fixed a bug where `topos inspect` and `topos evaluate` CPG building and entropy calculations defaulted non-Python files to Python parsing due to a default parameter in `ProgramMorphism.from_file`. Correctly threads `detect_language(path)` through the affected CLI paths. ([#123](https://github.com/Krv-Labs/topos/pull/123))
- **Rust `#[cfg(test)]` modules leaked into the UAST**: the filter checked a node's own children for a `cfg(test)` attribute, but tree-sitter-rust places that attribute as a *preceding sibling* of the item it annotates — the check could match the wrong node entirely, including the file root itself, which then dropped the whole file (not just the test module) from the AST. Attribute-to-sibling correlation now scopes the filter to the correct item. ([#126](https://github.com/Krv-Labs/topos/pull/126))
- **Go entries missing from consolidated security guidance**: merging Go language support (#123) into this branch added `exec.Command`, `exec.CommandContext`, `os.StartProcess`, `syscall.Exec`, and `syscall.ForkExec` to the CPG dangerous-API registry, but the new canonical `security_guidance.py` table (above) predates that merge and had no matching entries — those callees fell through to generic default guidance instead of Go-specific advice. The registry-coverage test caught the gap as designed; added the five missing entries.
- **`evaluate --gitnexus-dir` crashed on a LadybugDB store with pending shadow pages**: Topos always opens `.gitnexus/lbug` read-only, but Ladybug refuses to replay pending shadow pages (left behind by an incremental `gitnexus analyze` without a full wipe) unless opened read-write, raising an unhandled `RuntimeError`. `_from_ladybugdb` now retries with a read-write handle when the read-only open fails specifically because of shadow-page replay. Also broadened `_handle_dep_graph_error`'s catch-all so any other unrecognized Ladybug `RuntimeError` (e.g. a corrupted WAL) degrades COMPOSABLE gracefully instead of crashing the CLI/MCP invocation — the previous check only tolerated "different version" / "storage version" messages. ([#136](https://github.com/Krv-Labs/topos/issues/136))

## [0.3.9] - 2026-07-06

### Changed

- **CLI startup latency**: `--version` and root `--help` exit before Click and heavy imports load; subcommands register lazily and `import topos` exposes only `__version__` eagerly. Standalone binary warm `--version` drops from ~854ms to ~586ms on macOS arm64. ([#109](https://github.com/Krv-Labs/topos/pull/109), closes [#108](https://github.com/Krv-Labs/topos/issues/108))
- **Single release binary**: retired the ECT semantic-coverage variant and slim-vs-ect packaging split; one `topos-{platform}` binary (~39 MB, down from ~72 MB). Semantic (ECT) coverage was removed from CLI, MCP, and policies. ([#109](https://github.com/Krv-Labs/topos/pull/109), [#116](https://github.com/Krv-Labs/topos/pull/116))
- **Release CI dogfoods binaries**: packaging smoke tests run against the built PyInstaller artifact so a broken frozen binary fails CI instead of shipping. (closes [#110](https://github.com/Krv-Labs/topos/issues/110), via [#109](https://github.com/Krv-Labs/topos/pull/109))

### Fixed

- **MCP invalid `gitnexus_dir` routing**: centralized COMPOSABLE setup contract routing for invalid, missing, and stale GitNexus states; `invalid_gitnexus_dir` now propagates across evaluate, assess, worktree, and changeset tool contracts instead of suggesting `topos_generate_depgraph` for a bad override path. ([#112](https://github.com/Krv-Labs/topos/pull/112), closes [#98](https://github.com/Krv-Labs/topos/issues/98))

## [0.3.8] - 2026-07-04

### Fixed

- **`cfg.longest_path` hung on functions with many sequential if/else branches**: `ControlFlowGraph::longest_acyclic_path` used backtracking-DFS path enumeration, which is O(2^k) for `k` sequential branches — real-world files (`typing_extensions`, `pycparser`'s `ply/yacc.py`) hung indefinitely. Replaced with a topological-sort + DP longest-path (O(V+E)). `CONTINUE` edges are now stripped alongside `LOOPBACK` before building the graph (a `continue`'s back-edge to its loop header also breaks the DAG invariant), and the implementation panics loudly if that invariant is ever violated instead of silently falling back to the algorithm that caused the hang. (closes [#113](https://github.com/Krv-Labs/topos/issues/113), [#114](https://github.com/Krv-Labs/topos/pull/114))

## [0.3.7] - 2026-07-02

### Fixed

- **Standalone binary crashed on every command** with `FileNotFoundError: .../\_MEIxxxx/Cargo.toml`. Version lookup fell back to reading `Cargo.toml`, which isn't bundled in the PyInstaller binary. `_version.py` now also searches `sys._MEIPASS` and never raises (falls back to `0.0.0+unknown`), and the release build bundles `Cargo.toml`. ([#105](https://github.com/Krv-Labs/topos/pull/105))
- **MCP `topos_depgraph_status`**: `risk_flags` now carries the state-specific code (`stale` / `load_error` / `schema_mismatch` / `invalid_dir`) alongside `composable_unavailable`, so clients branching on `risk_flags` alone can tell non-`PRESENT` states apart. ([#99](https://github.com/Krv-Labs/topos/pull/99))

## [0.3.6] - 2026-07-01

### Added

- **Glama release**: containerized MCP server build (`Dockerfile`, `.dockerignore`) and a `glama.json` maintainer manifest so the stdio server can be built, security-scanned, and published on Glama. MCP tool definitions were sharpened for the Tool Definition Quality Score (TDQS), and `topos_evaluate_project` now autodetects every supported language (Python, Rust, JavaScript, TypeScript, C++) in one walk with per-language rollups.
- **MCP `topos_assess_changeset`**: multi-file / module-split assessment with per-file before/after verdicts, a project rollup, and complexity-relocation / project-regression flags (read-only). (closes [#68](https://github.com/Krv-Labs/topos/issues/68))
- **MCP dependency-graph tools**: `topos_depgraph_status` (read-only `.gitnexus` state, including mtime-based staleness) and `topos_generate_depgraph` (approval-gated generation). The agent contract now blocks on missing/stale GitNexus stores and points `next_tool` at the depgraph tool; the CLI shares the same generation helper. (closes [#70](https://github.com/Krv-Labs/topos/issues/70))
- **Metric source locations**: failing `ast.max_function_complexity` / `cfg.cyclomatic` gates now map to concrete source spans, and `FunctionEntry` carries `qualified_name`, `kind`, line span, `metric_source`, and nesting info so `topos_inspect_code` and `topos_evaluate_file` report consistent locations. (closes [#67](https://github.com/Krv-Labs/topos/issues/67))
- Cross-language **entrypoint-module** handling: import/export-only modules (`__init__.py`, `mod.rs`/`lib.rs`, `index.ts`/`index.tsx`, `index.js`/`index.mjs`/`index.cjs`, C++ headers) are recognized via the new `topos/evaluation/file_roles.py` and receive relaxed SIMPLE (low-entropy) and COMPOSABLE (high-instability with zero fan-in) gates, so trivial re-export hubs are not penalized. `file_roles` is a general home for file-role predicates (generated/vendored/test files can follow). ([#87](https://github.com/Krv-Labs/topos/pull/87), closes [#77](https://github.com/Krv-Labs/topos/issues/77))
- **`topos update`** system command: channel-aware upgrades for binary installs (re-runs `install.sh` with checksum verification), PyPI installs (`uv pip` / `pip install -U topos-mcp`), and source checkouts (prints `git pull && uv pip install -e .`). Supports `--check` (exit 0 if current, 1 if outdated) and `--version` to pin a binary release. (closes [#78](https://github.com/Krv-Labs/topos/issues/78))
- Passive update notices on interactive CLI use (at most once per 24h; skipped for `topos mcp`, CI, non-TTY, and when `TOPOS_NO_UPDATE_NOTICES=1` is set).
- MCP edit-in-place assessment workflow for agents: snapshot and worktree-based assessment without pasting full source into tool calls. ([#76](https://github.com/Krv-Labs/topos/pull/76))
- Documentation quickstart guide, Sphinx autodoc API reference (`docs/source/api/`), and branded docs assets (Geist fonts, lattice/medal figures, Krv logos). ([#75](https://github.com/Krv-Labs/topos/pull/75))
- Preferences guide (`docs/source/preferences.rst`) and expanded agent workflow documentation.

### Changed

- Bumped the `fastmcp` floor from `>=3.0.0` to `>=3.4.2`. The 3.3.0 release has a circular import between `fastmcp.tools` and `fastmcp.server` that surfaces as a misleading `ImportError: FastMCP server support is not installed` whenever a tool module is imported before the server (e.g. during MCP test collection). The running MCP server was unaffected — it instantiates `FastMCP` (loading `fastmcp.server`) before any tool module — but the unpinned floor allowed the broken release into test/CI environments. 3.4.2 resolves the import order.
- **`install.sh`**: `TOPOS_UPDATE=1` fast path for in-place binary upgrades (skips banner, GitNexus prompt, and PATH setup while preserving download/checksum verification).
- MCP assess/evaluate tools refactored into `topos/mcp/tools/assess/` and `topos/mcp/tools/evaluate/` subpackages (`core`, `render`, `snapshot`, `worktree`, `project`) to improve structure and metric scores on the Topos codebase itself. ([#76](https://github.com/Krv-Labs/topos/pull/76))
- Updated MCP agent contract, workflow, and refactor prompt guidance for edit-in-place and preference-walk usage. ([#76](https://github.com/Krv-Labs/topos/pull/76))
- Documentation index, installation, agents, and README aligned with current CLI/MCP behavior; copy-paste code blocks cleaned up. ([#75](https://github.com/Krv-Labs/topos/pull/75))

### Fixed

- **Install detection priority** (closes [#82](https://github.com/Krv-Labs/topos/issues/82)): `detect_install_info()` now checks live Python metadata first; binary provenance is a fallback only when no Python package is found. Fixes `topos update` running the binary upgrade path for editable/pip installs that have a stale provenance record.
- `detect_install_method()` now resolves the **`topos-mcp`** PyPI distribution (was `topos`) and detects editable/source installs via `direct_url.json`.
- Duplicate binary path in install layout notice output (PATH-default binary was listed twice when it also appeared in `other_bins`).

### Added

- **Install layout notices**: detects conflicting `topos` executables on PATH and warns on stderr (throttled to once per 24h; always shown during `topos update` and `topos uninstall`; skipped in CI, non-TTY, and `TOPOS_NO_UPDATE_NOTICES=1`).

### Changed

- **`topos uninstall`**: shell rc cleanup (`--prune-path-hints`) now happens by default; pass `--keep-path-hints` to skip.
- **`topos uninstall`**: removes the full `~/.local/state/topos/` state directory (provenance file, update-check cache, install-layout cache) instead of only the provenance file. Removal is dry-run aware.

## [0.3.4] - 2026-06-12

### Fixed

- GitNexus ``.gitnexus`` stores from gitnexus 1.6.x (LadybugDB storage v41) no longer crash MDG loading; evaluation degrades gracefully when the store cannot be read. (closes [#59](https://github.com/Krv-Labs/topos/issues/59))

### Changed

- Replaced the frozen ``real-ladybug`` dependency with ``ladybug>=0.17.0,<0.18`` to match GitNexus 1.6.x (``@ladybugdb/core ^0.17.0``).

## [0.3.2] - 2026-06-04

### Fixed

- macOS onefile CLI: sign embedded dylibs (including `libpython3.12.dylib`) during PyInstaller collect with the same Developer ID as the outer binary, fixing `topos --version` failures after curl install (`PYI-82977` / different Team IDs). ([#54](https://github.com/Krv-Labs/topos/pull/54), closes [#55](https://github.com/Krv-Labs/topos/issues/55))

### Security

- Bumped `pyo3` from `0.22` to `0.24.1` to remediate [GHSA-pph8-gcv7-4qj5](https://github.com/advisories/GHSA-pph8-gcv7-4qj5) (`PyString::from_object` buffer overflow). Contributed via [#53](https://github.com/Krv-Labs/topos/pull/53).

## [0.3.0] - 2026-06-03

Consolidates the work previously published under the mis-tagged releases v1.0.0–v1.1.1.
Topos is still in initial development (0.x), so these are folded into a single 0.x
milestone; the v1.x tags were created in error and have been removed. Benchmark and
calibration tooling now lives in the separate
[topos-leaderboard](https://github.com/Krv-Labs/topos-leaderboard) repository.

Topos is not published to PyPI. Install the **Topos CLI** and start the **MCP server** from
release binaries (see `install.sh` in the README and [installation docs](docs/source/installation.rst)).

### Added

- 3-pillar code quality evaluation model (Simple, Composable, Secure).
- Heyting algebra support for partial-confidence code evaluation on the 8-element lattice (SLOP → IDEAL).
- Evaluation types: `CharacteristicMorphism`, `ClassificationResult`, and preference-driven `UserPreferences` with induced relaxation walk on Ω.
- Representation models: `ControlFlowGraph`, `CodePropertyGraph`, `ModuleDependencyGraph`.
- Structural test coverage: CLI `topos structural-test-coverage` and MCP `topos_calculate_coverage` (declaration-level bipartite UAST matching).
- MCP `topos_preference_walk` and preferences-aware evaluate/assess tools.
- `verbose` option on `topos_evaluate_project` to include raw probe metric floats in the response.
- **Rust Backend (`topos-functors`)**: performance-critical graph construction and metric probes on a Rust core via PyO3 and Maturin.
- **Parity Tests** (`tests/parity/`) monitoring equivalence between the Rust core and the Python baseline.
- **CLI Reference docs** (`docs/source/cli.rst`) for evaluate, inspect, compare, structural test coverage, dependency graphs, and MCP.
- **CLI Progress Bar** for `topos eval`, **MCP Diagnostics** in tool responses, and **Language Detection** in `classify_file` from file suffixes.

### Changed

- **Hybrid Architecture**: hybrid Rust/Python package — performance-heavy logic (CFG, AST entropy, edit distance) runs at native speed (~6–8x speedup) behind readable Python wrappers.
- **Directory Restructuring**: moved Python source from `src/topos` to the repository root as `topos/`; repurposed `src/` for the Rust backend.
- **Build System**: switched from `hatchling` to `maturin` to support native extension compilation.
- Consolidated evaluation logic onto the structural code quality metrics; policies use independent binary thresholds per pillar.
- Project rollup (`combine_dimensions`) uses calibrated per-generator score floors.
- Migrated UAST structural test coverage implementation under `topos.functors.profunctors.uast`; aligned to declaration-level bipartite matching only.
- Refactored CLI into `topos.cli` submodules; entry point is `topos` (including `topos mcp`).
- **Categorical Documentation**: `topos.graphs` now explicitly defines graph construction as a **Functor** $R: \text{Lang} \to \mathcal{E}$.
- Updated documentation and README to reflect the 3-pillar approach, medal-podium lattice framing, and calibrated score floors.

### Removed

- Earlier experimental 0.x APIs and CLI commands that are no longer compatible.
- Legacy structural test coverage paths (pooled histogram and earlier recall variants); only declaration-level bipartite coverage remains (`declaration_coverage` / `DeclarationCoverageReport`).
- Obsolete pooled-coverage probe module after the profunctor migration.
