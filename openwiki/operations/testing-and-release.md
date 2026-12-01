---
type: operations runbook
title: Testing and Release Operations
description: Validation runbook and CI/release infrastructure guide covering Rust workspace test suites, MCP stdio lifecycle tests, CLI integration suites, packaging pytest, CI admission gating, version consistency checks, Docker builds, and multi-channel release pipelines.
tags: [operations, testing, ci, release, packaging, rust, docker]
verified:
  - by: openwiki/0.9.0
    at: 2026-12-01T21:45:43.206Z
sources:
  - id: openwiki-source-52ede14ca39633f994b4447a
    resource: repo://.github/workflows/badge.yml
  - id: openwiki-source-164e2da859b5277df81c7d94
    resource: repo://.github/workflows/ci.yml
  - id: openwiki-source-cbe3f4923c4302c01526e467
    resource: repo://.github/workflows/clawhub-publish.yml
  - id: openwiki-source-d558e38ccd1b08e055e4f3f5
    resource: repo://.github/workflows/docs.yml
  - id: openwiki-source-6d3ac2bdfb0e76882a670989
    resource: repo://.github/workflows/openwiki.yml
  - id: openwiki-source-4d1d392666be6dfdd7a91a2e
    resource: repo://.github/workflows/release.yml
  - id: openwiki-source-651d1fb6c9e49916a916ab51
    resource: repo://Cargo.toml
  - id: openwiki-source-bb1ebe868e35e9e500714501
    resource: repo://Dockerfile
  - id: openwiki-source-03ffc32a0ca502ab67c54b25
    resource: repo://install.sh
  - id: openwiki-source-2c152778a1a90158712820eb
    resource: repo://packaging/homebrew/topos.rb.template
  - id: openwiki-source-cde23208842b0b3ea8e3c334
    resource: repo://scripts/check_agent_plugin.py
  - id: openwiki-source-5b2f8b93121d4abdca86e76c
    resource: repo://scripts/check_skill.py
  - id: openwiki-source-9a974e970952438ad509f71c
    resource: repo://scripts/check_versions.py
  - id: openwiki-source-25ff351f2be56b85dd408a14
    resource: repo://scripts/ci_gate.py
  - id: openwiki-source-28976fde27ce06a780e9305c
    resource: repo://scripts/setup-lbug-prebuilt.sh
  - id: openwiki-source-109b3cc8dcd24a7fc78b0a8d
    resource: repo://tests/packaging/test_install_sh_preflight.py
  - id: openwiki-source-06d3c16386c87213458c954c
    resource: repo://topos/cli/tests/install_e2e.rs
  - id: openwiki-source-8680de586193e5fad2de692f
    resource: repo://topos/mcp/tests/lifecycle.rs
generated: { by: "openwiki/0.9.0", at: "2026-12-01T21:45:43.206Z" }
---

# Testing and Release Operations

Topos is structured as a Rust workspace with separate CLI and MCP packages. It ships as native release binaries, a `topos-mcp` bin wheel and MCP registry record, a VS Code extension, an Agent Plugins package, a skill publication workflow, and a Docker container image. Start validation with the narrowest check that proves a changed contract; use the full workspace suite for shared code or before merging pull requests. The [distribution guide](../integrations/distribution.md) explains what each delivered surface runs, while [Quickstart](../quickstart.md) and [Source Map](../source-map.md) detail workspace orientation.

## Test Suites and Local Validation

Topos maintains four primary layers of verification across its codebase:

1. **Engine unit tests (`cargo test -p topos-engine`)**: Validate core analysis engines, AST parser adapters, graph indexing, COMPOSABLE scoring algorithms, and internal data structures in `topos/engine/`.
2. **CLI integration tests (`topos/cli/tests/`)**: Driven through the compiled `topos` binary against scratch temporary directories (`$HOME` or test repositories). Suite files such as `install_e2e.rs`, `composable_e2e.rs`, `evaluate_e2e.rs`, `cache_e2e.rs`, and `pr_recap_e2e.rs` prove end-to-end CLI behavior, JSON output schemas (`--json`), and ensure zero-trace cleanup on uninstall.
3. **MCP lifecycle and stdio tests (`topos/mcp/tests/`)**: Pipe raw JSON-RPC frames into the compiled `topos-mcp` binary over stdio. `lifecycle.rs` tests legacy `initialize` (protocol version `2025-11-25`), notification handshakes (`notifications/initialized`), stateless `server/discover` (protocol version `2026-07-28`), tool listing (`tools/list`), and tool execution (`tools/call`). `tasks.rs`, `path_resolution.rs`, and `evaluate_project_summary.rs` verify runtime handlers.
4. **Packaging pytest suite (`tests/packaging/`)**: Pytest scripts (`test_install_sh_preflight.py`, `test_render_homebrew_formula.py`) validate `install.sh` preflight checks, channel detection (Homebrew vs direct binary), noninteractive piping behaviors, and Homebrew formula rendering.

### Summary of Command Invocations

```bash
python3 scripts/check_versions.py
python3 scripts/check_skill.py
python3 scripts/check_agent_plugin.py
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
pytest tests/packaging/
```

| Changed behavior | Focused proof | Escalate when |
| --- | --- | --- |
| Engine or CLI behavior | Run affected `cargo test -p topos-engine` or `cargo test -p topos` filters; run `cargo test --test install_e2e` for CLI install/uninstall checks; use a direct `cargo run -p topos -- …` smoke case for CLI output verification. | The change crosses crates or alters shared analysis. |
| MCP protocol, routes, or lifecycle | Run `cargo test -p topos-mcp` (which executes `topos/mcp/tests/lifecycle.rs`); build and pipe `initialize` or `server/discover` JSON-RPC frames directly to `topos-mcp`. | A wire or tool change needs a real stdio smoke test in addition to unit tests. |
| COMPOSABLE / GitNexus | Test the adapter path, then generate a `.gitnexus` store in a committed fixture repository with `gitnexus@1.6.8` and evaluate it (or run `cargo test --test composable_e2e`). | Store compatibility or scoring changes must demonstrate that a COMPOSABLE score is present, not merely that the command exits. |
| MCP wheel | `maturin build --release --bindings bin --manifest-path topos/mcp/Cargo.toml`; exercise the installed or extracted `topos-mcp` entrypoint. | Native dependencies or platform support changed. |
| VS Code extension | In `extensions/vscode/`: `pnpm install --frozen-lockfile`, then `pnpm run check-types`, `pnpm run lint`, and `pnpm run test:unit`. Use `pnpm run test` when staging behavior changed. | The extension bundle, VSIX contents, or host integration changed. |
| Agent skills or plugin | Run both `python3 scripts/check_skill.py` and `python3 scripts/check_agent_plugin.py`. | A release version changes or a canonical skill is copied into the plugin package. |
| Binary installer or Homebrew guidance | `pytest tests/packaging/test_install_sh_preflight.py` and `pytest tests/packaging/test_render_homebrew_formula.py`. | Installer preflight, channel detection, formula template, or advertised command changed. |
| Docker image | `docker build -t topos-mcp .` and run `docker run -i --rm topos-mcp` with stdio JSON-RPC initialization frames. | Container dependencies, base images, or environment variables changed. |

The Rust CI job also builds the MCP binary and asserts its `tools/list` response contains `topos_evaluate_code`; retain this end-to-end check when changing server registration or tool exposure.

## CI Admission and Required Checks

`CI` runs on pushes to `main` and on all pull requests. The unfiltered pull-request trigger is intentional: a stacked PR targets its parent topic branch, so a trigger filtered only on trunk bases would omit it. The `gate` job owns admission and exposes one `run` output consumed by the `rust`, `composable`, `wheel`, and `extension` jobs.

```mermaid
flowchart TD
  Event["Push or pull request"] --> Gate["gate job"]
  Gate --> Check["ci_gate selftest"]
  Check --> Pull{"Pull request"}
  Pull -->|"no"| Admit["run true"]
  Pull -->|"yes"| Trunk{"Trunk base"}
  Trunk -->|"yes"| Admit
  Trunk -->|"no"| Stack["Query stack membership"]
  Stack --> Known{"Valid stack response"}
  Known -->|"stacked"| Admit
  Known -->|"not stacked"| Skip["run false"]
  Known -->|"missing or invalid"| Admit
  Admit --> Jobs["rust, composable, wheel, extension"]
```
Figure 1: CI gate admission decision flow evaluating event types, trunk branches, and GraphQL stack responses.

This is the CI admission path: unreadable stack information results in more validation, not a skipped PR.

`scripts/ci_gate.py` mirrors the former PR-base allowlist in `TRUNK_PATTERNS`: `main`, `worktree-rust-migration-v0.4.0`, and `release/**`. It accepts non-PR events, accepts trunk-targeting PRs before querying GitHub, accepts a topic-base PR only when the raw GraphQL `PullRequestStack` response contains a stack, and normally skips an unstacked topic-base PR. Missing, malformed, or GraphQL-error responses deliberately fail open to `run=true` and print a warning. Its branch matcher follows Actions glob semantics—`*` does not cross `/`, while `**` does—so do not replace it with `fnmatch`.

Run the fully local decision table with:

```bash
python3 scripts/ci_gate.py --selftest
```

A real Actions run is still needed to verify token access to the new GraphQL field. Preserve the downstream `needs.gate.outputs.run == 'true'` condition on every required job, and use `actionlint` when modifying workflow syntax or expressions.

### Downstream CI Verification Responsibilities

- **rust**: Provisions a pinned static LadybugDB (`lbug`) library before restoring the Cargo cache, then runs version, skill, and Agent Plugin validation, format, Clippy with warnings denied, workspace tests (`cargo test --workspace`), and the MCP stdio smoke test. The ordering matters because the dependency build script does not register the environment variable as a rerun input; restoring a target built without `LBUG_LIBRARY_DIR` can retain a missing native search path.
- **composable**: Installs GitNexus `1.6.8`, builds the CLI, copies and commits the fixture, runs `gitnexus analyze --skip-agents-md`, requires a file—not directory—at `.gitnexus/lbug`, and fails if evaluation reports a missing store or omits `results[0].scores.composable`.
- **wheel**: Builds the `topos-mcp` Maturin `bin` wheel in a manylinux 2.34 environment. This is a packaging build, not a Python implementation test.
- **extension**: Installs with the lockfile (`pnpm install --frozen-lockfile`) and runs the extension's type, lint, and unit-test scripts.

`setup-lbug-prebuilt.sh` caches/downloads the requested lbug binary and exports `LBUG_LIBRARY_DIR`, `LBUG_INCLUDE_DIR`, and `LBUG_VERSION`; on macOS it refuses source-build override variables. When reproducing CI locally, evaluate its exported commands in the current shell (for example, `eval "$(./scripts/setup-lbug-prebuilt.sh)"`) before building.

## Metadata, Skills, and Plugin Invariants

The workspace package version in `Cargo.toml` (currently `0.18.0`) is authoritative. `check_versions.py` requires the same version in the VS Code manifest, `agent-plugin/plugin.json`, `.mcp/server.json`, and every MCP package entry; `--tag` accepts either `vX.Y.Z` or `X.Y.Z` but requires the normalized value to match Cargo. It also rejects a PyPI `registryBaseUrl` or a `--index-url` runtime argument in the MCP record because VS Code supplies its own index argument and duplicate arguments cause `uv` to reject the launch.

`check_skill.py` validates every non-hidden folder in `skills/`: a `SKILL.md`, matching slug/name, bounded description, and—in OpenClaw/Hermes metadata—the required metadata, documentation sections, credential declaration, and Cargo-version parity. `check_agent_plugin.py` schema-closes the plugin and MCP manifests, rejects plugin symlinks and path traversal in stdio command/working-directory entries, forbids client-reserved `PLUGIN_ROOT` and `PLUGIN_DATA` environment entries, and requires the packaged `agent-plugin/skills/topos/SKILL.md` to be a regular byte-for-byte copy of the canonical skill.

ClawHub publication is a separate reusable-workflow operation (`.github/workflows/clawhub-publish.yml`). It runs a dry-run for qualifying PRs and publishes skill changes on `main` pushes targeting `skills/**` through a pinned `openclaw/clawhub` reusable workflow (`v0.23.1`), with `CLAWHUB_TOKEN` passed by name and OIDC permissions (`id-token: write`). A missing token does not prevent the PR dry run, but upstream publishing fails on main events; fork PRs cannot receive the required OIDC token.

## Docker Container Pipeline

The repository includes a multi-stage `Dockerfile` to build containerized `topos-mcp` images (such as for Glama releases):

```mermaid
flowchart TD
  RustSrc["Rust source (topos/mcp, topos-engine)"] --> Builder["Builder: python:3.12-slim + Rust + Maturin"]
  Builder --> Wheel["Release bin wheel (/wheels/*.whl)"]
  Wheel --> Runtime["Runtime: python:3.12-slim + Node 20 + GitNexus"]
  Runtime --> Entrypoint["ENTRYPOINT ['topos-mcp'] (stdio, ROOT=/workspace)"]
```
Figure 2: Container build pipeline compiling the Rust MCP server into a wheel and installing it alongside Node.js and GitNexus in the runtime image.

- **Builder stage:** Uses `python:3.12-slim`, installs system build tools (`build-essential`, `curl`, `cmake`, `pkg-config`), provisions Rust stable via `rustup`, installs `maturin` (`>=1.5,<2.0`), and runs `maturin build --release --bindings bin --manifest-path topos/mcp/Cargo.toml --out /wheels` to produce a standalone executable wheel.
- **Runtime stage:** Uses `python:3.12-slim`, installs Node.js 20 from NodeSource and GitNexus (`gitnexus@1.6.8`) for COMPOSABLE scoring, installs the `/wheels/*.whl` wheel, sets `TOPOS_MCP_FILE_ROOT=/workspace`, sets `WORKDIR /workspace`, and configures the default entrypoint to `topos-mcp`.

## Installer and Homebrew Checks

`install.sh` is Bash, and all documented pipe examples must use `| bash`, not `| sh`. It resolves a Linux/macOS amd64/arm64 asset, downloads the matching release checksum, verifies SHA-256 before moving the executable into `TOPOS_INSTALL` (default `~/.local/bin`), optionally adds a marked PATH block, records binary-installer provenance, and verifies the installed binary. It supports `TOPOS_VERSION`, `TOPOS_NO_MODIFY_PATH`, `TOPOS_FORCE` / `TOPOS_YES`, and `TOPOS_SKIP_MAIN` for tests.

Before installation it discovers existing executables from `PATH` and known local targets, de-duplicates resolved paths, and distinguishes Homebrew using known layouts or an explicitly declared `HOMEBREW_PREFIX`. A same-target install is upgraded in place; foreign installations yield channel-specific advice. It prompts only when stdin is a terminal: piped, CI, and agent-shell installs warn and continue rather than reading `/dev/tty` and hanging. `TOPOS_FORCE`, `TOPOS_YES`, and update mode bypass the confirmation as appropriate. PATH order remains the effective executable selection, so test coexistence behavior after changing any install channel.

The packaging test checks Bash syntax, helper behavior, noninteractive/piped preflight, Homebrew-template expectations, and that install documentation does not advertise `| sh`. The formula intentionally has no Ruby `version` stanza because Homebrew derives it from the release URL. Its macOS branch declares `openssl@3`; during installation it bundles the two OpenSSL dylibs under `libexec`, rewrites their and the executable's load paths, and ad-hoc signs those files. Keep that template behavior and its behavioral `--help` test aligned with the portability checks on released binaries.

## Release Pipeline and Automation Runbook

`Build and Release` is a build verification workflow for PRs to `main`; publication happens only for a `v*` tag or manual dispatch. A dispatch accepts a version with or without `v`, and its `pypi_only` option omits the native binary, VSIX, GitHub Release, and Marketplace path while still building and publishing PyPI artifacts. Verify metadata first, then use the workflow rather than manually assembling a release.

```mermaid
flowchart TD
  Start["Tag or manual release"] --> Verify["verify-version"]
  Verify --> Native["Build native binaries"]
  Native --> VSIX["Stage binary and package VSIX"]
  VSIX --> GitHub["GitHub Release and checksums"]
  VSIX --> Market["VS Code Marketplace"]
  Verify --> Wheels["Build MCP bin wheels"]
  Wheels --> PyPI["PyPI publish skip existing"]
  PyPI --> Registry["Validate and publish MCP registry"]
```
Figure 3: Execution pipeline and artifact dependencies for full release and PyPI-only delivery.

This is the delivery dependency graph for a normal release; `pypi_only` follows the right-hand wheel path.

1. **Prepare and verify version.** Update all release-facing metadata and run `python3 scripts/check_versions.py`. For a tag or dispatch, the workflow repeats the check with `--tag`; do not create a mismatched tag.
2. **Build portable native artifacts.** The matrix builds `topos` for Linux amd64/arm64 and macOS arm64, stages target-named files, rejects non-system macOS libraries and unexpected Linux `DT_NEEDED` entries, then runs `--version`. macOS signing and notarization are attempted only outside PRs when the named Apple secrets are configured; missing secrets cause warnings and an unsigned/unnotarized artifact rather than exposing a secret. A signed macOS binary is smoke-tested again because hardened-runtime library validation can fail only after signing.
3. **Package the editor.** Each target VSIX downloads its matching binary artifact, stages it in `extensions/vscode/bin/topos`, checks VSIX size, and uploads the VSIX. The staging script accepts an explicit `TOPOS_BINARY_SOURCE` for tests, otherwise searches the expected `dist` artifact locations; it fails on a missing or empty binary and can require Darwin signature verification with `TOPOS_REQUIRE_DARWIN_CODESIGN=1`.
4. **Publish native channels.** The release job downloads all binary and VSIX artifacts, computes `checksums.txt`, and creates the GitHub Release using `softprops/action-gh-release@v2`. The Homebrew formula template at `packaging/homebrew/topos.rb.template` relies on these checksums when updating the formula. Marketplace publishing requires `VSCE_PAT`, uses `--skip-duplicate`, and summarizes per-target published, duplicate-skipped, failed, or unknown-log outcomes, making a partial upload rerunnable.
5. **Publish the MCP channels.** Maturin builds `topos-mcp` wheels for manylinux amd64/arm64 and macOS arm64. The workflow unpacks each wheel to reject non-system macOS linkage or unexpected Linux `DT_NEEDED` libraries before upload. PyPI preflight classifies filenames already present and trusted publishing uses `skip-existing: true`, so only missing files are uploaded on a rerun. Finally, a checksum-verified `mcp-publisher` authenticates with GitHub OIDC, validates `.mcp/server.json`, and publishes it to the MCP Registry.

Secret identifiers such as `APPLE_DEVELOPER_ID_CERTIFICATE_P12_BASE64` and `VSCE_PAT` are sufficient for operations documentation. Never copy secret values into manifests, test fixtures, logs, or runbooks.

## Documentation, Badges, and OpenWiki CI Automation

- **Sphinx documentation workflow:** `.github/workflows/docs.yml` builds Sphinx HTML using Python 3.12 and `uv` on `main` pushes and pull requests targeting `main`. Only successful pushes to `main` deploy the Pages site artifact.
- **Self-badge generator workflow:** `.github/workflows/badge.yml` triggers on path-filtered core Rust inputs and badge generation logic. It builds and indexes the repository with pinned GitNexus and opens an automated badge refresh pull request (`bot/self-badge`) via `peter-evans/create-pull-request@v7` on `main` pushes.
- **OpenWiki update workflow:** `.github/workflows/openwiki.yml` automates documentation synchronization. It runs on manual dispatch (`workflow_dispatch`) or on pushes to `main` that do not touch `openwiki/**`, `AGENTS.md`, or `CLAUDE.md`. The job sets up Node.js 22, installs `openwiki` globally, and executes `openwiki code --update --print` using Gemini 3.6 Flash (`OPENWIKI_MODEL_ID=gemini-3.6-flash`). Because the `openwiki` CLI writes a stock daily scheduled workflow (`.github/workflows/openwiki-update.yml`) as a side effect during code updates, the job explicitly deletes `openwiki-update.yml` and restores `openwiki.yml` before calling `peter-evans/create-pull-request@v7`. The pull request step targets branch `openwiki/update` and configures `add-paths` strictly to `openwiki`, `AGENTS.md`, and `CLAUDE.md`, omitting `.github/workflows/**` so automated documentation updates cannot alter workflow permissions, triggers, or schedules.

## Before Merge or Release

1. Run the focused check from the table, then workspace tests for shared Rust changes.
2. Run format and Clippy; run version, skill, and plugin checks for metadata or agent-asset changes.
3. Test the real boundary that changed: stdio frames for MCP, a generated GitNexus fixture for COMPOSABLE, staging for VSIX, or piped preflight for the installer.
4. For CI gate changes, run `python3 scripts/ci_gate.py --selftest` and confirm all four downstream jobs remain gated.
5. For delivery changes, inspect the whole release dependency path through the channel affected and preserve checksum, linkage, and rerun behavior.
