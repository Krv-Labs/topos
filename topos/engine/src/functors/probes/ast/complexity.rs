//! Per-function complexity analysis over the UAST.
//!
//! # Deviation from the Python original
//!
//! Python's `calculate_function_complexities` builds a per-function
//! sub-`ProgramObject` without wiring `uast_root`, so its intended
//! language-neutral path (walking `DECISION_UAST_KINDS`) never actually
//! runs — it silently falls back to Python-specific native tree-sitter
//! node-type strings (`"function_definition"`, `"elif_clause"`, ...),
//! so every other language gets `max_function_complexity = 0` always (a
//! vacuous pass of the `<= 10.0` gate). Filed as issue #153.
//!
//! This is a from-scratch implementation rather than a faithful port of
//! that bug: it walks the already-built UAST directly for
//! `FunctionDecl`/`MethodDecl` nodes, genuinely multi-language, and
//! simpler than Python's per-function AST reconstruction.

use std::collections::HashMap;

use crate::graphs::uast::models::{AttributeValue, UASTNode};

const DECISION_UAST_KINDS: &[&str] = &[
    "IfStmt",
    "ForStmt",
    "WhileStmt",
    "ConditionalExpr",
    "WithStmt",
    "AssertStmt",
];

/// Count implicit `for` and filter `if` clauses inside a Python comprehension.
fn comprehension_decision_points(node: &UASTNode) -> usize {
    let mut points = 0;
    fn walk(node: &UASTNode, count: &mut usize) {
        match node.native.node_kind.as_str() {
            "for_in_clause" | "for_clause" | "if_clause" => *count += 1,
            _ => {}
        }
        for child in &node.children {
            walk(child, count);
        }
    }
    walk(node, &mut points);
    points
}

/// Cyclomatic complexity of one callable's subtree: each decision node
/// (`IfStmt`/`ForStmt`/`WhileStmt`/`ConditionalExpr`/…) adds one, a
/// `MatchStmt` adds one per case arm beyond the first (a k-way switch is
/// k-1 decisions), `TryStmt` adds one plus one per handler beyond the
/// first (mirroring old Python per-`except_clause` counting), a
/// `Comprehension` adds one per implicit `for` and filter `if`, and a
/// short-circuit `BinaryExpr` (`and`/`or`/`&&`/`||`) adds one.
///
/// Note: counting per-arm here intentionally diverges from the last Python
/// release (`topos-mcp==0.3.11`), which counted a whole match/switch as a
/// single decision. The divergence is documented in the `[0.4.0]` CHANGELOG
/// entry (the parity/benchmark harness that originally allowlisted it was a
/// migration-verification artifact and has since been removed).
fn node_complexity(node: &UASTNode) -> usize {
    fn walk(node: &UASTNode, count: &mut usize) {
        match node.kind.as_str() {
            // A k-way switch/match contributes k branches (k - 1 decisions),
            // counted from its arms so this agrees with the CFG builder.
            "MatchStmt" => {
                *count += crate::graphs::cfg::builder::match_arm_count(node).saturating_sub(1);
            }
            // Try body + one decision per handler; first handler is covered by
            // the base +1, extras match old Python per-`except_clause` tally.
            "TryStmt" => {
                let handlers = node
                    .children
                    .iter()
                    .filter(|c| c.kind == "CatchClause")
                    .count();
                *count += 1 + handlers.saturating_sub(1);
            }
            "Comprehension" => {
                *count += comprehension_decision_points(node);
            }
            k if DECISION_UAST_KINDS.contains(&k) => *count += 1,
            "BinaryExpr" => {
                if let Some(AttributeValue::Str(op)) = node.attributes.get("operator") {
                    if matches!(op.as_str(), "and" | "or" | "&&" | "||") {
                        *count += 1;
                    }
                }
            }
            _ => {}
        }
        for child in &node.children {
            walk(child, count);
        }
    }
    let mut count = 0;
    walk(node, &mut count);
    count + 1
}

/// Cyclomatic complexity for each function/method in a UAST, keyed by
/// UAST node id.
///
/// Python keys by extracted function *name*; this crate's mappers don't
/// carry token text yet (same limitation as `pdg::object`), so node id
/// is the only stable key available — and it has the incidental benefit
/// of not colliding on same-named nested/overloaded functions the way a
/// name-keyed map would.
pub fn calculate_function_complexities(uast_root: &UASTNode) -> HashMap<String, usize> {
    let mut complexities = HashMap::new();
    let mut stack: Vec<&UASTNode> = vec![uast_root];
    while let Some(node) = stack.pop() {
        if matches!(node.kind.as_str(), "FunctionDecl" | "MethodDecl") {
            complexities.insert(node.id.clone(), node_complexity(node));
        }
        stack.extend(node.children.iter());
    }
    complexities
}

/// Cyclomatic complexity of the whole tree, top-level code included: `1`
/// when the file makes no decision anywhere.
pub fn calculate_file_complexity(uast_root: &UASTNode) -> usize {
    node_complexity(uast_root)
}

/// Maximum cyclomatic complexity found in any function/method; `0` if
/// there are none.
pub fn calculate_max_function_complexity(uast_root: &UASTNode) -> usize {
    calculate_function_complexities(uast_root)
        .values()
        .copied()
        .max()
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphs::ast::dispatch::parse_source;

    #[test]
    fn flat_function_has_complexity_one() {
        let result = parse_source("def f(x):\n    return x\n", "python", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 1);
    }

    #[test]
    fn nested_if_and_for_increase_complexity() {
        let source = "def f(items):\n    for item in items:\n        if item:\n            return item\n    return None\n";
        let result = parse_source(source, "python", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 3);
    }

    #[test]
    fn works_across_languages_unlike_the_python_original() {
        // The point of issue #153: Rust functions must be counted too.
        let source = "fn f(x: i32) -> i32 {\n    if x > 0 {\n        return x;\n    }\n    0\n}\n";
        let result = parse_source(source, "rust", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 2);
    }

    #[test]
    fn no_functions_is_zero() {
        let result = parse_source("x = 1\n", "python", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 0);
    }

    #[test]
    fn python_match_arms_count_toward_complexity() {
        // Each case arm is a decision: a 3-arm match => 2 decisions + base 1
        // = complexity 3, consistent with cfg.cyclomatic (#153 follow-up).
        // Intentionally diverges from 0.3.11 (allowlisted in parity_check.py).
        let source = "def f(x):\n    match x:\n        case 1:\n            y = 1\n        case 2:\n            y = 2\n        case _:\n            y = 3\n    return y\n";
        let result = parse_source(source, "python", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 3);
    }

    #[test]
    fn go_switch_arms_count_toward_complexity() {
        let source = "package p\nfunc f(x int) int {\n\tvar y int\n\tswitch {\n\tcase x > 2:\n\t\ty = 1\n\tcase x > 1:\n\t\ty = 2\n\tdefault:\n\t\ty = 3\n\t}\n\treturn y\n}\n";
        let result = parse_source(source, "go", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 3);
    }

    #[test]
    fn boolean_chain_breaks_simple_gate() {
        let source = "def f(a, b, c, d, e, f, g, h, i, j, k):\n    return a and b and c and d and e and f and g and h and i and j and k\n";
        let result = parse_source(source, "python", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 11);
    }

    #[test]
    fn boolean_chain_three_term_rust() {
        let source = "fn f(a: bool, b: bool, c: bool) -> bool {\n    a && b && c\n}\n";
        let result = parse_source(source, "rust", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 3);
    }

    #[test]
    fn boolean_chain_three_term_go() {
        let source = "package p\nfunc f(a, b, c bool) bool {\n\treturn a && b && c\n}\n";
        let result = parse_source(source, "go", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 3);
    }

    #[test]
    fn javascript_ternary_increases_complexity() {
        let source = "function f(x) { return x ? 1 : 0; }\n";
        let result = parse_source(source, "javascript", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 2);
    }

    #[test]
    fn filtered_comprehension_increases_complexity() {
        let source = "def f(items):\n    return [x for x in items if x > 0]\n";
        let result = parse_source(source, "python", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 3);
    }

    #[test]
    fn with_statement_increases_complexity() {
        let source = "def f():\n    with open('x') as fh:\n        return fh.read()\n";
        let result = parse_source(source, "python", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 2);
    }

    #[test]
    fn assert_statement_increases_complexity() {
        let source = "def f(x):\n    assert x\n    return x\n";
        let result = parse_source(source, "python", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 2);
    }

    #[test]
    fn python_multi_except_counts_per_handler() {
        let source = "def f():\n    try:\n        pass\n    except ValueError:\n        pass\n    except TypeError:\n        pass\n    except KeyError:\n        pass\n";
        let result = parse_source(source, "python", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 4);
    }

    #[test]
    fn js_for_of_and_do_while_increase_complexity() {
        let source = "function f(xs) { let n = 0; for (const x of xs) { n += x; } do { n++; } while (n < 5); return n; }\n";
        let result = parse_source(source, "typescript", None).unwrap();
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 3);
    }

    #[test]
    fn rust_closures_stay_lambda_expr_and_do_not_inflate_callable_count() {
        let source = "fn f(xs: &[i32]) -> Vec<i32> { xs.iter().map(|x| x + 1).collect() }\n";
        let result = parse_source(source, "rust", None).unwrap();
        assert_eq!(calculate_function_complexities(&result.uast_root).len(), 1);
        assert_eq!(
            calculate_function_complexity_entries(&result.uast_root, source).len(),
            1
        );
        assert_eq!(calculate_max_function_complexity(&result.uast_root), 1);
    }
}

// ---------------------------------------------------------------------------
// Per-function complexity *entries* — name/span-aware, still UAST-only
// ---------------------------------------------------------------------------
//
// `calculate_function_complexities` above answers "what's the worst
// complexity" (keyed by opaque node id, fine for a gate check).
// `calculate_function_complexity_entries` answers "which function, at
// which lines" for agent-facing reporting — it needs a real name and a
// span. Both come from the shared `super::scopes` walk, so this reuses
// `node_complexity` above rather than re-deriving complexity via a
// second, tree-sitter-native pass. Genuinely multi-language, same as
// `calculate_function_complexities`.

/// One function/method/closure's complexity, name, span, and scope kind.
pub struct FunctionComplexityEntry {
    pub name: String,
    pub qualified_name: String,
    pub kind: &'static str,
    pub start_line: usize,
    pub end_line: usize,
    pub complexity: usize,
}

/// Per-function complexity with locations, parallel to the gate metric.
///
/// Same decision-node counting as [`calculate_function_complexities`],
/// but keyed by real (dotted, qualified) names with spans, from the
/// shared [`super::scopes::function_scopes`] walk.
pub fn calculate_function_complexity_entries(
    uast_root: &UASTNode,
    source: &str,
) -> Vec<FunctionComplexityEntry> {
    super::scopes::function_scopes(uast_root, source)
        .into_iter()
        .map(|scope| FunctionComplexityEntry {
            name: scope.name,
            qualified_name: scope.qualified_name,
            kind: scope.kind,
            start_line: scope.start_line,
            end_line: scope.end_line,
            complexity: node_complexity(scope.node),
        })
        .collect()
}

#[cfg(test)]
mod entries_tests {
    use super::*;
    use crate::graphs::ast::dispatch::parse_source;

    fn entries(source: &str, language: &str) -> Vec<FunctionComplexityEntry> {
        let result = parse_source(source, language, None).expect("parse should not fail");
        calculate_function_complexity_entries(&result.uast_root, source)
    }

    #[test]
    fn top_level_function_kind_and_span() {
        let source = "def foo(x):\n    if x:\n        return 1\n    return 0\n";
        let es = entries(source, "python");
        assert_eq!(es.len(), 1);
        let foo = &es[0];
        assert_eq!(foo.name, "foo");
        assert_eq!(foo.qualified_name, "foo");
        assert_eq!(foo.kind, "function");
        assert_eq!(foo.start_line, 1);
        assert_eq!(foo.complexity, 2);
    }

    #[test]
    fn method_inside_class_is_qualified_and_kind_method() {
        let source = "class C:\n    def m(self):\n        return 1\n";
        let es = entries(source, "python");
        let m = es.iter().find(|e| e.name == "m").unwrap();
        assert_eq!(m.qualified_name, "C.m");
        assert_eq!(m.kind, "method");
    }

    #[test]
    fn nested_closure_is_dotted_and_outer_includes_nested_count() {
        let source = "def outer():\n    def inner():\n        if True:\n            return 1\n    return inner\n";
        let es = entries(source, "python");
        let inner = es.iter().find(|e| e.name == "inner").unwrap();
        let outer = es.iter().find(|e| e.name == "outer").unwrap();
        assert_eq!(inner.qualified_name, "outer.inner");
        assert_eq!(inner.kind, "closure");
        assert!(outer.complexity >= inner.complexity);
    }

    #[test]
    fn module_level_only_has_no_entries() {
        assert!(entries("x = 1\n", "python").is_empty());
    }

    #[test]
    fn async_function_kind_is_detected() {
        let es = entries("async def bar():\n    return 1\n", "python");
        assert_eq!(es[0].kind, "async_function");
    }

    #[test]
    fn works_across_languages_unlike_the_python_original() {
        let source = "fn f(x: i32) -> i32 {\n    if x > 0 {\n        return x;\n    }\n    0\n}\n";
        let es = entries(source, "rust");
        assert_eq!(es.len(), 1);
        assert_eq!(es[0].name, "f");
        assert_eq!(es[0].complexity, 2);
    }

    #[test]
    fn visibility_modifier_does_not_hide_the_name() {
        // `pub` maps to a leading `visibility_modifier` child, so a
        // `children.first()`-only name lookup made every `pub fn` in the
        // workspace anonymous — and therefore invisible to the location
        // path, even while it counted toward the gate.
        let source =
            "pub fn wide(x: i32) -> i32 {\n    if x > 0 {\n        return x;\n    }\n    0\n}\n";
        let es = entries(source, "rust");
        assert_eq!(es.len(), 1);
        assert_eq!(es[0].name, "wide");
        assert_eq!(es[0].kind, "function");
        assert_eq!(es[0].start_line, 1);
        assert_eq!(es[0].end_line, 6);
    }

    #[test]
    fn async_is_detected_behind_a_visibility_modifier() {
        // The span starts at `pub`, not `async`, so the keyword has to be
        // found across the whole header rather than as a prefix.
        let source = "pub async fn fetch(x: i32) -> i32 {\n    if x > 0 {\n        return x;\n    }\n    0\n}\n";
        let es = entries(source, "rust");
        assert_eq!(es[0].name, "fetch");
        assert_eq!(es[0].kind, "async_function");
    }

    #[test]
    fn async_lookalike_identifier_is_not_async() {
        let es = entries("fn async_run(x: i32) -> i32 {\n    x\n}\n", "rust");
        assert_eq!(es[0].name, "async_run");
        assert_eq!(es[0].kind, "function");
    }

    #[test]
    fn go_method_receiver_does_not_hide_the_name() {
        // Go's `MethodDecl` leads with the receiver `parameter_list`.
        let source =
            "package p\nfunc (r *T) M(x int) int {\n\tif x > 0 {\n\t\treturn x\n\t}\n\treturn 0\n}\n";
        let es = entries(source, "go");
        assert_eq!(es.len(), 1);
        assert_eq!(es[0].name, "M");
        assert_eq!(es[0].kind, "method");
    }

    #[test]
    fn javascript_method_name_comes_from_property_identifier() {
        let source = "class C {\n  m(x) {\n    return x ? 1 : 0;\n  }\n}\n";
        let es = entries(source, "javascript");
        let m = es.iter().find(|e| e.name == "m").expect("method entry");
        assert_eq!(m.qualified_name, "C.m");
        assert_eq!(m.kind, "method");
    }

    #[test]
    fn anonymous_callable_gets_a_located_synthetic_name() {
        let source = "[1, 2].map(function (x) {\n  return x ? 1 : 0;\n});\n";
        let es = entries(source, "javascript");
        assert_eq!(es.len(), 1);
        assert_eq!(es[0].name, "<anonymous>@1");
        assert_eq!(es[0].qualified_name, "<anonymous>@1");
        assert_eq!(es[0].start_line, 1);
        assert_eq!(es[0].end_line, 3);
        assert_eq!(es[0].complexity, 2);
    }

    #[test]
    fn named_function_inside_an_anonymous_one_is_still_qualified() {
        let source = "run(function () {\n  function inner(x) {\n    return x ? 1 : 0;\n  }\n});\n";
        let es = entries(source, "javascript");
        let inner = es.iter().find(|e| e.name == "inner").expect("inner entry");
        assert_eq!(inner.qualified_name, "<anonymous>@1.inner");
        assert_eq!(inner.kind, "closure");
    }

    /// The regression that matters: `calculate_max_function_complexity`
    /// feeds the SIMPLE `ast.max_function_complexity` gate while these
    /// entries feed `metric_locations` -> `refactor_targets` ->
    /// `binding_constraint`. If the two paths disagree, a real gate failure
    /// has no location, never becomes a refactor target, and can never be
    /// picked as the binding constraint — an un-fixable gate. So every node
    /// the gate counts must produce exactly one entry.
    #[test]
    fn every_gate_counted_function_has_exactly_one_entry() {
        let cases: &[(&str, &str)] = &[
            (
                "rust",
                "pub fn wide(x: i32) -> i32 {\n    if x > 0 && x < 9 {\n        return x;\n    }\n    if x == 0 {\n        return 1;\n    }\n    0\n}\n",
            ),
            (
                "rust",
                "struct S;\nimpl S {\n    pub async fn m(&self, x: i32) -> i32 {\n        if x > 0 {\n            x\n        } else {\n            0\n        }\n    }\n}\n",
            ),
            (
                "javascript",
                "[1, 2].map(function (x) {\n  return x ? 1 : 0;\n});\nconst g = (a, b) => (a ? b : 0);\nclass C {\n  m(x) {\n    return x ? 1 : 0;\n  }\n}\n",
            ),
            (
                "go",
                "package p\nfunc (r *T) M(x int) int {\n\tif x > 0 {\n\t\treturn x\n\t}\n\treturn 0\n}\n",
            ),
            (
                "python",
                "class C:\n    async def m(self, x):\n        def inner(y):\n            return 1 if y else 0\n\n        return inner(x)\n",
            ),
            ("python", "x = 1\n"),
        ];

        for (language, source) in cases {
            let result = parse_source(source, language, None).expect("parse should not fail");
            let es = calculate_function_complexity_entries(&result.uast_root, source);
            assert_eq!(
                es.len(),
                calculate_function_complexities(&result.uast_root).len(),
                "entry count must match the gate's function count for {language}: {source:?}"
            );
            assert_eq!(
                es.iter().map(|e| e.complexity).max().unwrap_or(0),
                calculate_max_function_complexity(&result.uast_root),
                "worst entry must match the gate metric for {language}: {source:?}"
            );
        }
    }
}
