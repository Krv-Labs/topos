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
