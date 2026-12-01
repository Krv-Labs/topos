- The Python, Go and C++ UAST mappers now map blocks, case arms, imports,
  parameters, types, literals, lambdas, composite literals and comments to UAST
  kinds instead of `Unknown`, and record the `operator` attribute on their
  binary, comparison, unary and `not` expressions. On Topos's own Python the
  `Unknown` share falls from about 55% to 34%.
- C++ `do … while` loops now count as loops in cyclomatic and function
  complexity, as JavaScript and TypeScript ones do.
