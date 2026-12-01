- `topos-engine` gains a default `ladybug` Cargo feature that gates the
  LadybugDB native client. Build with `--no-default-features` for a pure-Rust
  engine; reading a binary dependency-graph store then returns a clear error,
  while JSON stores keep working.
