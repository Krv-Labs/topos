- Data dependence in the program dependence graph now understands variable
  declarations, function parameters, destructuring patterns, loop and `catch`
  bindings, compound assignments and `++`/`--` across Rust, JavaScript,
  TypeScript, Python, Go and C++. `pdg.data_deps` and `pdg.density` rise
  accordingly, and SECURE taint flows from a source to a sink through a
  declared variable are now detected in Rust and TypeScript as in Python.
