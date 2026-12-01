---
type: workflow guide
title: Agent and CLI Workflows
description: Workflows for Topos CLI subcommands (evaluate, inspect, pr-recap, install, update), MCP stdio tool execution, agent context optimization, diagnostics, and refactoring guidance.
tags: [workflows, cli, mcp, agents, refactoring, rust]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-01T21:45:43.206Z
sources:
  - id: openwiki-source-93f85226798aef0cc55ea558
    resource: repo://topos/cli/src/commands/composable.rs
  - id: openwiki-source-9ae056f05184f6cd4549bf83
    resource: repo://topos/cli/src/commands/depgraph/generate.rs
  - id: openwiki-source-fd92a1f76530ba578d64972c
    resource: repo://topos/cli/src/commands/evaluate/inputs.rs
  - id: openwiki-source-aae6dcfdb6a81846df457e44
    resource: repo://topos/cli/src/commands/evaluate/mod.rs
  - id: openwiki-source-78651bb6dbb5d3f75755062b
    resource: repo://topos/cli/src/commands/inspect/mod.rs
  - id: openwiki-source-1acdcf52cfb4a8b45468a39a
    resource: repo://topos/cli/src/commands/install/mod.rs
  - id: openwiki-source-3e71a723bc6b684f48f3f2f7
    resource: repo://topos/cli/src/commands/update/mod.rs
  - id: openwiki-source-fc2ccc731e9f8934a8dd55ae
    resource: repo://topos/cli/src/main.rs
  - id: openwiki-source-df79c5469592649ea5754e19
    resource: repo://topos/engine/src/graphs/ast/languages.rs
  - id: openwiki-source-d65707c192fde6f442351358
    resource: repo://topos/mcp/src/context_budget.rs
  - id: openwiki-source-d2e755265f68157a7939a2d3
    resource: repo://topos/mcp/src/diagnostics.rs
  - id: openwiki-source-3ffc625fdcca55488739d27a
    resource: repo://topos/mcp/src/evaluation/build.rs
  - id: openwiki-source-ca5302a9c887c6fd31583237
    resource: repo://topos/mcp/src/evaluation/mod.rs
  - id: openwiki-source-77a648c7756456f39c453398
    resource: repo://topos/mcp/src/schemas.rs
  - id: openwiki-source-416dcb63c9e3e0c0c2cb0eed
    resource: repo://topos/mcp/src/security.rs
  - id: openwiki-source-3812b1def9fbad0607404761
    resource: repo://topos/mcp/src/server.rs
  - id: openwiki-source-026163d37be258514f2ed30e
    resource: repo://topos/mcp/src/snapshots.rs
  - id: openwiki-source-90db280a595a9086ae8d8ccd
    resource: repo://topos/mcp/src/tools/assess.rs
  - id: openwiki-source-49b6443637d16286e0c5781a
    resource: repo://topos/mcp/src/tools/coverage.rs
  - id: openwiki-source-a9e2b99472d2a9efbdb51629
    resource: repo://topos/mcp/src/tools/depgraph.rs
  - id: openwiki-source-87366b3b37cab8a2fcc1f0be
    resource: repo://topos/mcp/src/tools/evaluate.rs
  - id: openwiki-source-95838d4cc7205bfd5c485808
    resource: repo://topos/mcp/src/tools/refactor.rs
  - id: openwiki-source-8680de586193e5fad2de692f
    resource: repo://topos/mcp/tests/lifecycle.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-01T21:45:43.206Z" }
---

# Agent and CLI Workflows

Topos provides the `topos` CLI for local terminal operations and the stdio `topos-mcp` server for Model Context Protocol (MCP) hosts and autonomous AI agents. Both interfaces invoke the same underlying quality engine in `topos-engine`, but operate under distinct interaction contracts: CLI output is formatted for human terminal display, shell scripts, and interactive TTY prompts, whereas MCP tool definitions, JSON schemas, token-budgeted result structures, tool annotations, protocol revisions, and filesystem containment boundaries constitute public contracts for external agents. Quality lattice verdicts are defined in the [Quality Model](../domain/quality-model.md); structural test coverage and advisory refactoring hotspot analysis operate as complementary architectural signals outside the four-pillar lattice.

## Command Invocation and Dispatch Architecture

While CLI commands run ephemerally from shell arguments and write formatted human text, interactive menus, or JSON documents directly to standard streams, MCP tool calls run over a long-lived JSON-RPC stdio connection with strict security containment checks and standardized response structures.

```mermaid
sequenceDiagram
    participant User as User / Terminal TTY / CI
    participant Main as CLI Main Entrypoint
    participant Clap as Pre-Dispatch & Clap Parser
    participant Handler as Subcommand Handler (evaluate/inspect/pr-recap/install/update)
    participant Engine as Topos Engine / GitNexus
    participant Output as Terminal Stdout / Stderr

    User->>Main: topos <subcommand> [flags]
    Main->>Clap: Check empty args or help flags
    alt empty args
        Clap-->>User: Print root help to stderr (exit 2)
    else help flag (-h / --help)
        Clap-->>User: Print help to stdout (exit 0)
    else valid subcommand
        Clap->>Handler: Dispatch to subcommand handler
        alt interactive TTY check (Streams::detect)
            Handler->>User: Render interactive menu / prompt (if TTY)
        end
        Handler->>Engine: Resolve inputs & GitNexus graph status
        alt graph missing or stale
            Engine->>Engine: Run gitnexus analyze --skip-agents-md
        end
        Handler->>Engine: CharacteristicMorphism scoring or lifecycle action
        Engine-->>Handler: Lattice verdict, metric scores, or status report
        Handler->>Output: Render human text summary, review card, or JSON
        Output-->>User: Exit status 0 (or exit status 1 on error)
    end
```
*Sequence diagram for Topos CLI command dispatch: pre-dispatch check, clap parsing, TTY detection, subcommand handler execution, GitNexus graph resolution, quality engine scoring, and terminal output rendering.*

```mermaid
sequenceDiagram
    participant Host as MCP Host / Agent
    participant Server as ToposServer (stdio)
    participant Sec as Security Boundary
    participant Router as Tool Router
    participant Store as GitNexus Store
    participant Engine as Quality Engine

    Host->>Server: JSON-RPC CallToolRequest (e.g. topos_evaluate_file)
    Server->>Sec: Validate path containment against TOPOS_MCP_FILE_ROOT
    alt path out of root or invalid
        Sec-->>Host: Return Path Access Error frame
    else valid path
        Sec->>Router: Dispatch parameters to tool router
        Router->>Store: Check graph status (ensure_gitnexus_dir_with_cancel)
        alt store missing / stale
            Store->>Store: Trigger gitnexus analyze --skip-agents-md
        end
        Router->>Engine: Score SIMPLE, SECURE, NAVIGABLE, COMPOSABLE
        Engine-->>Router: ClassificationResult & metric scores
        Router->>Router: Apply security overlays & allowlists
        Router-->>Host: JSON-RPC CallToolResponse (AgentContract, PreferenceWalk, RefactorTargets)
    end
```
*Sequence diagram for MCP tool request execution: JSON-RPC request parsing, security path boundary enforcement, tool router dispatch, COMPOSABLE store handling, engine scoring, security overlay application, and structured response construction.*

## Human CLI Subcommands and MCP Tool Counterparts

The root `topos` executable dispatches fourteen subcommands. Subcommand dispatch logic intercepts empty argument lists and lone `-h`/`--help` flags before clap parsing: an empty invocation prints root help to standard error and exits with status 2, while explicit help prints to standard output and exits with status 0. Handlers report execution errors as `Error: ...` and exit with status 1.

The table below maps human CLI commands to their MCP tool counterparts across core workflows:

| Domain Workflow | Human CLI Command | MCP Tool Counterpart | Primary Responsibilities & Execution Mode |
| --- | --- | --- | --- |
| Single/Multi File Evaluation | `topos evaluate PATH... [flags]` | `topos_evaluate_file`, `topos_evaluate_project`, `topos_evaluate_code` | Scores quality lattice pillars (SIMPLE, SECURE, NAVIGABLE, and COMPOSABLE if graph available). Emits terminal summary/details or JSON document. |
| Single File Inspection | `topos inspect FILE [flags]` | `topos_inspect_code` | Provides function-level metrics, UAST representation, line-level targets, and remediation guidance for a single source target or snippet. |
| Pull Request / Range Recap | `topos pr-recap RANGE_OR_PR [flags]` | `topos_pr_recap` | Computes structural diff ledger between base and head commits, detects split clusters, applies PR gate policies (`relaxed`, `recommended`, `strict`), and produces terminal cards or Markdown review comments. |
| Harness Registration & Management | `topos install [subcommand]`, `topos uninstall` | N/A (Server Operational Management) | Registers or removes the Topos MCP stdio server across agent harnesses (Claude Desktop, Cursor, Windsurf, Zed, Goose, Roo Code, Cline, etc.) and reports registration status. See [Harness Registration](harness-registration.md). |
| Binary & Release Updates | `topos update [flags]` | N/A (Server Operational Management) | Surveys installation channels (binary, Homebrew, Cargo, source checkout), checks release checksums, and updates Topos binaries safely. |
| Refactor Hotspot Analysis | `topos refactor FILE [flags]` | `topos_refactor_hotspots` | Computes CFG cycle bases (homology), MDG Forman curvature, or GitNexus process graph curvature to identify architectural friction points outside scoring. |
| Structural Test Coverage | `topos coverage PATH...` | `topos_calculate_coverage` | Matches UAST declarations and k-gram call paths against test files without executing test code, operating outside the quality lattice. |
| Dependency Graph Management | `topos depgraph generate [PATH]`, `topos depgraph status` | `topos_depgraph_status` (read-only), `topos_generate_depgraph` (side-effecting) | Generates, refreshes, or verifies the GitNexus Module Dependency Graph (MDG) required for COMPOSABLE scoring. |
| Structural AST Comparison | `topos compare PATH1 PATH2` | `topos_compare_files`, `topos_compare_revisions` | Calculates tree edit distance, operation breakdown, and structural similarity percentage between two source files or Git revisions. |

`topos mcp` creates a multi-threaded Tokio runtime and delegates directly to `topos_mcp::server::serve`, sharing the exact serving implementation as `topos-mcp`.

### Positional Input Target and Discovery Filter Resolution

`topos evaluate` accepts one or more files or directories as positional targets. Directory discovery descends into subdirectories only when `-r`/`--recursive` is supplied. The `--language` flag filters discovery targets:

- **Without `--language`**: Topos recursively discovers all supported file extensions (`.py`, `.rs`, `.js`, `.ts`, `.cpp`, `.go`) and infers language per file.
- **With `--language LANGUAGE`**: Topos validates the language name and restricts directory discovery strictly to extensions associated with that language.
- **Explicit file targets**: Explicit file arguments are never silently omitted. Passing an unsupported file type or a file that conflicts with an active `--language` filter fails immediately with an explicit error detailing the mismatch.
- **Empty directories**: Evaluating an empty directory succeeds; text mode notes that no supported files were found (and suggests `-r` if omitted), while `--json` emits an empty project evaluation result.

Output flags operate independently of discovery: `--json` cannot be combined with `--info` or `--failures PILLAR`. `--verbose` prints per-file classifications and raw metrics, `--info` highlights actionable line details for weak files, and `--failures` targets files failing a designated pillar. `--priority` accepts a single pillar name or a comma-separated ranking (e.g. `simple,composable,secure,navigable`).

```bash
# Discover all supported languages recursively under src/
topos evaluate src/ -r

# Limit directory discovery to Python files
topos evaluate services/ -r --language python

# Explicit mismatch error if file language conflicts with filter
topos evaluate src/main.rs --language python
```

### Pull Request Recaps (`topos pr-recap`)

`topos pr-recap` computes a structural balance sheet between a base commit and head commit:

- **Format Modes (`--format`)**: Renders full terminal cards (`card` / `compact`), GitHub PR comments (`github`), or standard Markdown (`markdown`).
- **Gate Presets (`--preset`)**: Enforces preset threshold policies: `relaxed`, `recommended` (default), or `strict`.
- **Failure Policy (`--fail-on`)**: Configures process exit thresholds (`block`, `warn`, `never`).
- **Split Detection**: Grouping heuristic identifies functions or modules split into multiple smaller components across commits, calculating net structural improvement or debt.

```bash
# Renders a terminal card comparing main to feature branch
topos pr-recap main..HEAD --preset recommended

# Emits Markdown formatted for GitHub review comments
topos pr-recap origin/main...HEAD --format github
```

### Harness Installation and Lifecycle (`topos install` & `topos uninstall`)

`topos install` registers the `topos-mcp` stdio server entry directly into agent host configurations (e.g., Claude Desktop, Cursor, Windsurf, Zed, Goose, Roo Code, Cline). 

- **Single Purpose Execution**: Resolves the canonical absolute path of the `topos` binary (`topos_mcp::install::binary::resolve`) and updates host JSON/TOML configuration files atomically.
- **Subcommands & Options**: `topos install status [--json]` reports current harness integration status across all 9 supported harnesses. `topos uninstall [--harnesses <LIST>] [--all] [-y]` removes server entries cleanly.
- **Interactivity**: When standard error is an interactive TTY (`Streams::detect()`), `topos install` presents an interactive menu (`run_menu`) for selecting target harnesses. Non-interactive calls require explicit harness IDs or `--all`.

### Updates and Binary Maintenance (`topos update`)

`topos update` surveys installed Topos binaries across four release channels:

1. **Binary Install (`~/.local/bin`)**: Installed via `install.sh`. Upgraded by verifying SHA-256 release checksums before atomically replacing the binary executable.
2. **Homebrew (`brew install krv-labs/tap/topos`)**: Upgraded by delegating directly to `brew upgrade topos`.
3. **Cargo (`~/.cargo/bin`)**: Instructs the user to execute `cargo install topos --force`.
4. **Source Checkout**: Instructs the user to execute `git pull && cargo build --release -p topos`.

Passive update checks are throttled to once every 24 hours (cached in `~/.topos/update_notice.json`). Setting `TOPOS_NO_UPDATE_NOTICES=1` silences passive terminal notices entirely. Explicit executions (`topos update`) bypass the throttle and survey published releases immediately. Running with `--check` reports update availability without prompting; `-y`/`--yes` applies available updates directly.

### COMPOSABLE Preparation and GitNexus Integration Policy

COMPOSABLE scoring relies on a GitNexus Module Dependency Graph (MDG); SIMPLE, SECURE, and NAVIGABLE do not. Unless `--no-composable` or `no_composable: true` is passed, CLI commands and filesystem MCP tools execute `ensure_gitnexus_dir` (or its cancellation-aware variant `ensure_gitnexus_dir_with_cancel`) to inspect graph store state. If store state is `missing`, `stale`, `branch_not_indexed`, or `load_error`, Topos attempts to auto-generate or refresh the store by running `gitnexus analyze --skip-agents-md`.

Subprocess execution during store generation is bounded by `TOPOS_DEPGRAPH_TIMEOUT` (300 seconds by default). If `gitnexus` is missing from `$PATH`, generation fails, or a schema mismatch occurs, Topos gracefully degrades evaluation: SIMPLE, SECURE, and NAVIGABLE pillars are scored normally, COMPOSABLE is marked as not measured, and a top-level notice explains why graph analysis was omitted.

`topos depgraph generate` provides the explicit, strict graph generation entrypoint. It no-ops if a fresh graph exists (`present`) unless `--force` is supplied and refuses a schema-mismatched store (`schema_mismatch`) rather than overwriting it. In MCP contexts, `topos_depgraph_status` is read-only (`read_only_hint = true`), whereas `topos_generate_depgraph` is its side-effecting counterpart (`read_only_hint = false`).

### Store Location and Project Root Resolution

For CLI invocations, the default graph root is the Git repository root containing the current working directory. Passing `--gitnexus-dir <PATH>` or `gitnexus_dir` sets the store location and establishes its parent directory as the COMPOSABLE project root (`resolve_composable_project_root`). Relative override paths are resolved against the default root exactly once via `resolve_override_for_root` before reuse to avoid relative-path double-joining when deriving child roots.

In MCP contexts, file paths determine the detected project root (searching upward for `.git`, `pyproject.toml`, or `Cargo.toml`). `resolve_mcp_composable_project_root` ensures that if an explicit `gitnexus_dir` override would place the derived project root outside the trusted `TOPOS_MCP_FILE_ROOT` boundary, the resolver falls back to the trusted file root, preventing store path escape. An override inside the root that has not been created yet represents a first-run `missing` state and triggers auto-generation; symlink escapes or paths outside the root fail closed as invalid overrides.

## MCP Protocol Lifecycle and Context Budget Management

The stdio `ToposServer` aggregates ten tool routers (`evaluate`, `inspect`, `pr_recap`, `coverage`, `depgraph`, `compare`, `assess`, `refactor`, `preferences`, and `docs`). It advertises 18 tools, resources (`topos://docs/<slug>` and `topos://build`), prompts (`topos_refactor_until_ideal`), and task capabilities.

```mermaid
sequenceDiagram
    participant Host as MCP Host
    participant Server as ToposServer
    alt initialize era (protocol 2025-11-25 and earlier)
        Host->>Server: initialize (protocol version)
        Server-->>Host: negotiated version & capabilities
        Host->>Server: notifications/initialized
    else stateless era (protocol 2026-07-28)
        Host->>Server: server/discover (with request metadata)
        Server-->>Host: capabilities, instructions & version
    end
    Host->>Server: tools/list or tools/call
    Server-->>Host: Tool surface & JSON-RPC response
```
*MCP protocol initialization and discovery lifecycles for initialize-era and stateless connection flows.*

Topos explicitly supports MCP protocol revisions from `2024-11-05` through `2026-07-28`. Initialize-era hosts send `initialize` followed by `notifications/initialized`. Protocol `2026-07-28` clients issue `server/discover` and supply client capabilities and protocol revision per request via `_meta`. Integration tests in `topos/mcp/tests/lifecycle.rs` send raw stdio JSON-RPC frames to verify protocol parity across connection flows.

### Wire Size Limits and Ratcheted Context Ceilings

To prevent discovery context bloat in agent sessions, `topos/mcp/src/context_budget.rs` enforces strict, ratcheted upper bounds on the tool-definition wire surface:

- **Total Tool Surface Ceiling**: `42,100` characters (~10,525 tokens, estimated at `chars / 4`).
- **Per-Tool Definition Ceiling**: `5,000` characters (~1,250 tokens).
- **Ratcheting Policy**: Any pull request that reduces tool parameters ratchets the ceiling test down, preventing silent context window consumption growth across SDK releases.

### Filesystem Containment Boundaries

Every filesystem MCP tool canonicalizes target file paths prior to reading. When `TOPOS_MCP_FILE_ROOT` is set, it establishes an absolute maximum containment boundary. Callers must supply absolute file paths or relative paths that resolve strictly within this root.

Project context is resolved by identifying the nearest ancestor directory containing `.git`, `pyproject.toml`, or `Cargo.toml`. Target paths located outside the trusted boundary, symlink escapes, or directory trees missing project markers fail closed and return path access errors.

### Response Formatting, Pagination, and Cache Controls

Project-wide evaluations can generate large result sets. `topos_evaluate_project` provides explicit parameters to budget context consumption:

- **`detail`**: Accepts `"summary"` (default) to return top-level aggregate floor verdicts, language rollups, and worst files, or `"full"` to return per-file evaluation rows.
- **`limit` and `offset`**: Controls page sizes (clamped between 1 and 500, default 25) and enables zero-based pagination via returned `next_offset` values.
- **`include_security_findings`**: Opts in to attaching full security diagnostic findings to file entries.
- **Static Discovery Caching**: Static discovery endpoints (`tools/list`, `prompts/list`, `resources/list`, `resources/templates/list`, and `topos://docs/*`) specify `ttlMs = 86400000` (24 hours) with `cacheScope = "public"` to enable client-side caching.
- **Dynamic Resource Handling**: Process-specific diagnostic resources like `topos://build` specify `ttlMs = 0` and `cacheScope = "private"` to prevent stale build metadata reuse.

```json
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "tools/call",
  "params": {
    "name": "topos_evaluate_project",
    "arguments": {
      "path": "/project/src",
      "detail": "full",
      "limit": 10,
      "offset": 0,
      "verbose": false
    }
  }
}
```

## Diagnostics, Risk Allowlists, and Error Output Formatting

Topos standardizes diagnostic presentation and error reporting across CLI and MCP interfaces.

### Error Output Formatting

Error handling is designed to be clear and actionable across execution modes:

- **CLI Terminal Formatting**: When a command fails validation or execution, Topos prints `Error: <reason>` to standard error and exits with process status code 1. Parameter errors or missing required arguments output clap help text to standard error and exit with status code 2.
- **MCP Tool Error Formatting**: MCP tool responses encapsulate execution failures cleanly without crashing standard I/O streams. The tool returns a structured payload (e.g., `EvaluationResult::error_result` or `RefactorResult`) containing an `error` field alongside formatted Markdown text structured as `## <Title>\n\n> ⚠️ **Error:** <message>`.

### Security Diagnostic Overlays and Risk Allowlists

Security findings are generated when CPG or CFG analyses detect dangerous call patterns or untrusted data flows. When evaluating files, security diagnostic overlays (`SecurityOverlay` in `topos/mcp/src/diagnostics.rs`) classify findings into active risks and acknowledged risks based on the caller-supplied `allow` vector (e.g. `allow: ["exec", "eval"]`):

- **Active Findings**: Findings that match forbidden patterns without matching an allowlist entry gate the SECURE pillar score and block progression to `IDEAL`.
- **Acknowledged Risks**: Findings explicitly matched by an allowlist rule are marked as acknowledged risks (`AcknowledgedRisk`). They are retained in the response payload for explicit audit transparency without degrading the SECURE score.
- **Sighthound Advisories**: Summary advisories are attached to active findings for reporting without altering quality score calculations.

## AI Agent Tool Calling Patterns and Refactoring Guidance

Autonomous AI agents interact with Topos tools using flat parameter schemas without nested `params` wrappers. To operate effectively within LLM context windows, Topos structures responses to provide compact loop guidance and configurable response detail.

### Structured Loop Guidance: AgentContract, PreferenceWalk, and RefactorTarget

Evaluation responses embed structured metadata packets that guide agent loop decisions without extra LLM reasoning cycles:

1. **`AgentContract`**: Supplies next-step loop instructions:
   - `next_tool`: Recommended next MCP tool to execute (e.g. `"topos_inspect_code"`, `"topos_assess_worktree_change"`).
   - `next_actions`: Array of actionable next steps.
   - `blocked_by`: Flags preventing advancement (e.g. `["parse_failures"]`, `["composable_unavailable"]`).
   - `verification_gates`: Array of gate checks required before completing the loop.
   - `risk_flags`: Active risk indicators (e.g. `["active_security_findings"]`).

2. **`PreferenceWalk`**: Materializes user pillar ranking preferences:
   - `ranking`: Ordered pillar list (e.g. `["secure", "simple", "composable", "navigable"]`).
   - `target`: Aspirational target verdict (e.g. `"IDEAL"`).
   - `fallback_target`: Acceptable fallback target verdict.
   - `walk`: Sequence of intermediate lattice steps toward target.
   - `next_step`: Recommended next lattice step.
   - `next_pillar`: Closest failing pillar gate in priority order.
   - `progress`: Floating-point completion ratio (0.0 to 1.0).

3. **`RefactorTarget`**: Provides prioritized line-level refactoring targets:
   - `target_id`, `kind` (`"function"`, `"module"`, `"security_call"`), `filepath`, `symbol`, `line_start`, `line_end`.
   - `severity`: Marked as `"fix"` when gating pillar `achieved` status, or `"improve"` when advisory. Gating targets are ordered first.
   - `metric`, `current_value`, `threshold`, `recommended_operations`, and `constraints`.

### Refactoring Hotspot Analysis (`topos_refactor_hotspots`)

The `topos refactor` CLI command and `topos_refactor_hotspots` MCP tool provide focused structural refactoring guidance outside the quality lattice scoring. They support three analysis targets:

- **`cycles`**: Extracts CFG cycle bases (homology / Betti-1 numbers) to detect complex cyclomatic control flow loops within single functions.
- **`dependencies`**: Calculates balanced Forman Ricci curvature on the Module Dependency Graph (MDG) to identify architectural coupling bottlenecks between modules.
- **`process`**: Calculates directed Forman-Ricci curvature on GitNexus process graphs to spot cross-module execution hot paths.

### Autonomous Refactoring Prompt (`topos_refactor_until_ideal`)

The `topos_refactor_until_ideal` MCP prompt returns a structured prompt template for agent orchestration. It takes the following arguments:

- `filepath` (required string): Target source file path to refactor.
- `priority` (optional string): Primary pillar priority (`"simple"`, `"composable"`, `"secure"`, `"navigable"`; default `"secure"`).
- `max_iterations` (optional integer): Maximum iteration budget (default `5`).
- `ranking` (optional array of strings): Custom pillar ranking preference list.

The prompt instructs the agent to measure initial quality via `topos_evaluate_file`, inspect target functions via `topos_inspect_code`, execute source edits, and verify structural improvements using worktree or snapshot assessment tools until reaching `IDEAL` or exhausting the iteration budget.

### Baseline-Aware Evaluate-Edit-Assess Loop

Iterative code refactoring requires establishing a baseline *before* modifying source files. Committed baselines are read directly from Git, while uncommitted or untracked pre-edit states use content-addressed snapshots.

```mermaid
sequenceDiagram
    participant Agent as AI Agent
    participant Server as Topos MCP Server
    participant Git as Git Repository
    participant Snap as Snapshot Store
    participant Engine as Quality Engine

    Agent->>Server: topos_evaluate_file (filepath)
    Server->>Engine: Measure quality lattice & refactor targets
    Engine-->>Agent: EvaluationResult (verdict, targets, contract)
    alt committed baseline
        Agent->>Agent: Edit source code in place
        Agent->>Server: topos_assess_worktree_change (filepath, baseline_ref = HEAD)
        Server->>Git: Read baseline code at ref (git show HEAD:file)
        Git-->>Server: Baseline content
    else dirty or untracked baseline
        Agent->>Server: topos_begin_refactor (filepath)
        Server->>Snap: Store content-addressed snapshot (24h TTL)
        Snap-->>Agent: snapshot_id
        Agent->>Agent: Edit source code in place
        Agent->>Server: topos_assess_snapshot (snapshot_id)
        Server->>Snap: Retrieve stored baseline content
        Snap-->>Server: Baseline content
    end
    Server->>Engine: Calculate score deltas & AST edit distance
    Engine-->>Server: Assessment result (status, deltas, anomaly check)
    Server-->>Agent: CallToolResponse (status, improvement verification)
```
*Baseline-aware evaluate-edit-assess loop using Git reference comparisons (`topos_assess_worktree_change`) or content-addressed snapshot tracking (`topos_begin_refactor` and `topos_assess_snapshot`).*

1. **Initial Evaluation**: Invoke `topos_evaluate_file` or `topos_inspect_code` to classify initial quality lattice scores, retrieve `AgentContract` recommendations, and extract line-level `RefactorTarget` locations.
2. **Committed Baseline Assessment (`topos_assess_worktree_change`)**: For files committed in Git, make edits in place and call `topos_assess_worktree_change` with `filepath` and optional `baseline_ref` (default `"HEAD"`). The tool reads `<ref>:<path>` via Git; dash-prefixed refs are rejected to prevent flag injection.
3. **Dirty/Untracked Baseline Assessment (`topos_begin_refactor` & `topos_assess_snapshot`)**: For uncommitted or untracked files, call `topos_begin_refactor` before editing. Topos creates a content-addressed snapshot in `TOPOS_SNAPSHOT_DIR` (or temporary storage). Snapshots survive server restarts, expire after 24 hours, and bind to the file path. After editing, pass the returned `snapshot_id` to `topos_assess_snapshot`.
4. **Side-by-Side & Multi-File Variant Assessments**: Use `topos_assess_improvement` for explicit side-by-side variants (accepting `filepath`/`current_code` vs `proposed_filepath`/`proposed_code`). Use `topos_assess_changeset` for multi-file Git diff assessments.

### Assessment Outcomes and Metric Gaming Detection

Assessment tools evaluate structural changes between baseline and edited versions, computing score deltas, pillar status shifts, and normalized AST edit distance.

If normalized AST edit distance is below `0.02` while any score delta magnitude is at least `3.0`, Topos flags the result with `SUSPICIOUS_NO_STRUCTURAL_CHANGE`. This anomaly flag highlights potential metric gaming or scoring instability where numerical metrics shifted without substantive AST structural modifications. Agents must only accept refactor iterations when status is `IMPROVEMENT` or `IMPROVEMENT_SCORE` without suspicious flags, active SECURE findings are fixed or explicitly acknowledged, and behavior test suites pass.

## Contract Evolution, Verification, and Testing

Changes to MCP tool definitions, descriptions, JSON schemas, tool annotations, or protocol handlers affect external host integration. When introducing a new tool, implement its router with `#[tool_router]`, register it in `ToposServer::new`, and verify tool listing and call handling in integration tests.

Run target test suites during development and release verification:

```bash
cargo test -p topos
cargo test -p topos-mcp
cargo test -p topos-mcp --test lifecycle
```

- **CLI Test Suites**: Verify multi-language discovery, `--language` filter validation, missing path reporting, empty directory success handling, harness install/uninstall, and update channel surveys.
- **Snapshot Test Suites**: Confirm content-addressed storage persistence, path binding, and 24-hour expiration lifecycle.
- **Security Test Suites**: Verify containment boundary enforcement (`TOPOS_MCP_FILE_ROOT`), path canonicalization, and symlink escape rejection.
- **Context Budget Ratchet Tests**: Enforce tool surface total char ceiling (`42,100` chars) and per-tool ceiling (`5,000` chars) in `topos/mcp/src/context_budget.rs`.
- **MCP Lifecycle Integration Tests**: Validate stdio protocol negotiation and tool surface parity across `2025-11-25` initialize-era and `2026-07-28` stateless `server/discover` flows.

For operational deployment and harness setup, see [Harness Registration](harness-registration.md) and [Architecture Overview](../architecture/overview.md).
