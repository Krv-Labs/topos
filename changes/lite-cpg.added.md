- `topos-engine` adds `LiteCpg`, a pure-Rust lightweight code property graph
  built from parsed sources: package → module → file → function containment
  (`BoundaryId`, resolved from `Cargo.toml` / `package.json` or the directory
  layout) plus one-hop `Calls` and `UsesType` edges per function. Output is
  deterministic regardless of input order; unsupported or unparsable files are
  recorded as diagnostics instead of failing the build.
