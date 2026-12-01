//! Academic Program Dependence Graph (Ferrante/Ottenstein style).
//!
//! An intra-procedural Program Dependence Graph composes two edge
//! families over the procedure's statement nodes:
//!
//! - **Data Dependence Graph (DDG)**: `u -DDG-> v` iff `u` defines a
//!   variable later read by `v` (no intervening redefinition).
//! - **Control Dependence Graph (CDG)**: `u -CDG-> v` iff `v` executes
//!   only when `u` takes a particular branch (computed from the CFG
//!   post-dominator tree).
//!
//! The fused graph is what slicing, taint, and program-aware diff use.
//! It implements [`Representation`] so the rest of Topos can treat it
//! uniformly. This v1 PDG is intentionally **not** a generator source
//! for the lattice (it has no `Φ` of its own); it is consumed by the CPG
//! builder. Its `dimension` is therefore set to a neutral `"composable"`
//! value so the dispatcher ignores it when there are no dedicated PDG
//! metrics — but the metrics it emits are still surfaced for
//! diagnostics.

use std::collections::{HashMap, HashSet};

use crate::graphs::base::Representation;
use crate::graphs::cfg::models::EdgeKind;
use crate::graphs::cfg::object::ControlFlowGraph;
use crate::graphs::uast::models::{node_key, UASTNode};

use super::dataflow::{defs_and_uses, extract_param_defs};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DependenceKind {
    Data,
    Control,
}

/// A typed dependence edge between two UAST nodes by stable id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DependenceEdge {
    pub source: String,
    pub target: String,
    pub kind: DependenceKind,
    /// For DATA edges: the variable name carrying the dependence.
    pub var: String,
}

impl DependenceEdge {
    fn new(source: String, target: String, kind: DependenceKind, var: impl Into<String>) -> Self {
        DependenceEdge {
            source,
            target,
            kind,
            var: var.into(),
        }
    }
}

/// Intra-procedural Program Dependence Graph.
#[derive(Debug, Clone, Default)]
pub struct ProgramDependenceGraph {
    /// All UAST statement nodes contributing to dependence.
    pub statements: Vec<UASTNode>,
    /// Typed dependence edges (DATA / CONTROL).
    pub edges: Vec<DependenceEdge>,
    /// The CFG from which control dependence was derived.
    pub cfg: Option<ControlFlowGraph>,
}

impl ProgramDependenceGraph {
    /// Construct DDG ∪ CDG using a freshly-built CFG.
    ///
    /// `source` is optional (pass `""` for backward compatibility) and,
    /// when supplied, lets data dependence recover real identifier text
    /// (see the `dataflow` module) instead of falling back to each
    /// occurrence's own node id.
    pub fn from_uast(uast_root: &UASTNode, source: &str) -> Self {
        Self::from_cfg(ControlFlowGraph::from_uast(uast_root), source)
    }

    /// Construct DDG ∪ CDG for a single function/method UAST node, so the
    /// CFG covers only that callable rather than its whole file.
    pub fn from_function(func: &UASTNode, source: &str) -> Self {
        Self::from_uast(func, source)
    }

    /// Construct DDG ∪ CDG taking ownership of an already-built [`ControlFlowGraph`].
    pub fn from_cfg(cfg: ControlFlowGraph, source: &str) -> Self {
        let mut pdg = Self::from_cfg_ref(&cfg, source);
        pdg.cfg = Some(cfg);
        pdg
    }

    /// Construct DDG ∪ CDG by borrowing an already-built [`ControlFlowGraph`],
    /// avoiding both a redundant CFG build and a deep clone of its basic blocks
    /// when the caller (`ProgramMorphism`, `build_cpg`) already caches the CFG.
    pub fn from_cfg_ref(cfg: &ControlFlowGraph, source: &str) -> Self {
        // `cfg.blocks` is a `HashMap`, whose iteration order carries no
        // relationship to program order (unlike Python's insertion-ordered
        // `dict`) -- block ids are assigned sequentially by the builder, so
        // sorting by id recovers the textual order reaching-definitions
        // analysis (below) depends on.
        let mut block_ids: Vec<&usize> = cfg.blocks.keys().collect();
        block_ids.sort();
        let mut statements: Vec<UASTNode> = Vec::new();
        for &block_id in &block_ids {
            statements.extend(cfg.blocks[block_id].statements.iter().cloned());
        }

        let mut edges = Vec::new();
        for (entry_id, procedure_statements) in statements_by_procedure(cfg) {
            let params = entry_id
                .and_then(|id| cfg.procedure_params.get(&id))
                .map(Vec::as_slice)
                .unwrap_or(&[]);
            edges.extend(compute_data_dependence(
                params,
                &procedure_statements,
                source,
            ));
        }
        edges.extend(compute_control_dependence(cfg));

        ProgramDependenceGraph {
            statements,
            edges,
            cfg: None,
        }
    }
}

impl Representation for ProgramDependenceGraph {
    fn name(&self) -> &str {
        "pdg"
    }

    /// The PDG does not own a generator; it surfaces diagnostic metrics
    /// under the COMPOSABLE generator (which already covers
    /// inter-statement structure for module-level dep graphs).
    fn dimension(&self) -> &str {
        "composable"
    }

    fn metrics(&self) -> HashMap<String, f64> {
        let data = self
            .edges
            .iter()
            .filter(|e| e.kind == DependenceKind::Data)
            .count();
        let control = self
            .edges
            .iter()
            .filter(|e| e.kind == DependenceKind::Control)
            .count();
        let n = self.statements.len().max(1) as f64;
        HashMap::from([
            ("pdg.data_deps".to_string(), data as f64),
            ("pdg.control_deps".to_string(), control as f64),
            ("pdg.density".to_string(), (data + control) as f64 / n),
        ])
    }
}

// --- Internals -----------------------------------------------------------

/// Approximate reaching-definitions data dependence.
///
/// Seeds `last_def` with each procedure parameter's bound variable names,
/// then walks the statement list in textual order; for each statement records
/// the variables it defines (`VarDecl`, `AssignExpr`, `ForStmt`, `CatchClause`,
/// `Pattern` bindings) and the variables it uses. A dependence edge
/// `u -DDG-> v[var]` is emitted when the most recent definer of `var` is `u`.
///
/// This is intentionally coarse — no alias analysis, no SSA, no flow
/// sensitivity. Sufficient for the security probes in v1.
fn compute_data_dependence(
    params: &[UASTNode],
    statements: &[&UASTNode],
    source: &str,
) -> Vec<DependenceEdge> {
    let mut edges = Vec::new();
    let mut last_def: HashMap<String, String> = HashMap::new();

    for param in params {
        let param_id = node_key(param);
        for var in extract_param_defs(param, source) {
            last_def.insert(var, param_id.clone());
        }
    }

    for &stmt in statements {
        let (defs, uses) = defs_and_uses(stmt, source);
        let stmt_id = node_key(stmt);
        for var in &uses {
            if let Some(definer) = last_def.get(var) {
                if definer != &stmt_id {
                    edges.push(DependenceEdge::new(
                        definer.clone(),
                        stmt_id.clone(),
                        DependenceKind::Data,
                        var.clone(),
                    ));
                }
            }
        }
        for var in defs {
            last_def.insert(var, stmt_id.clone());
        }
    }

    edges
}

/// Return `(Option<entry_block_id>, statements)` grouped by callable/module entry.
///
/// The CFG builder wires the synthetic entry block to one `call_*`
/// entry block per callable (and one implicit module-level callable
/// when needed). Data dependence is intra-procedural, so each group
/// gets its own reaching-definitions map instead of sharing
/// file-global variable names.
fn statements_by_procedure(cfg: &ControlFlowGraph) -> Vec<(Option<usize>, Vec<&UASTNode>)> {
    let procedure_entries: Vec<usize> = cfg
        .edges
        .iter()
        .filter(|edge| edge.source == cfg.entry_id && edge.target != cfg.exit_id)
        .map(|edge| edge.target)
        .collect();

    if procedure_entries.is_empty() {
        let mut block_ids: Vec<&usize> = cfg.blocks.keys().collect();
        block_ids.sort();
        let mut all: Vec<&UASTNode> = block_ids
            .into_iter()
            .flat_map(|id| cfg.blocks[id].statements.iter())
            .collect();
        all.sort_by_key(|s| s.span.start_byte);
        return vec![(None, all)];
    }

    let entry_set: HashSet<usize> = procedure_entries.iter().copied().collect();
    let mut sorted_block_ids: Vec<usize> = cfg.blocks.keys().copied().collect();
    sorted_block_ids.sort();
    procedure_entries
        .iter()
        .map(|&entry_id| {
            let reachable = reachable_procedure_blocks(cfg, entry_id, &entry_set);
            let mut group = Vec::new();
            for block_id in &sorted_block_ids {
                if reachable.contains(block_id) {
                    group.extend(cfg.blocks[block_id].statements.iter());
                }
            }
            group.sort_by_key(|s: &&UASTNode| s.span.start_byte);
            (Some(entry_id), group)
        })
        .collect()
}

fn reachable_procedure_blocks(
    cfg: &ControlFlowGraph,
    entry_id: usize,
    procedure_entries: &HashSet<usize>,
) -> HashSet<usize> {
    let mut reachable = HashSet::new();
    let mut stack = vec![entry_id];
    while let Some(block_id) = stack.pop() {
        if reachable.contains(&block_id) || block_id == cfg.exit_id {
            continue;
        }
        reachable.insert(block_id);
        for edge in cfg.successors(block_id) {
            if procedure_entries.contains(&edge.target) && edge.target != entry_id {
                continue;
            }
            stack.push(edge.target);
        }
    }
    reachable
}

/// Control dependence: every statement in a TRUE/FALSE/SWITCH_CASE
/// successor block is control-dependent on the predicate statement in
/// the source block.
///
/// This is a structural shortcut around the canonical post-dominator
/// algorithm. Good enough for the v1 CPG; refine later if needed.
fn compute_control_dependence(cfg: &ControlFlowGraph) -> Vec<DependenceEdge> {
    let mut edges = Vec::new();

    for edge in &cfg.edges {
        if !matches!(
            edge.kind,
            EdgeKind::True | EdgeKind::False | EdgeKind::SwitchCase
        ) {
            continue;
        }
        let Some(predicate_block) = cfg.blocks.get(&edge.source) else {
            continue;
        };
        let Some(successor_block) = cfg.blocks.get(&edge.target) else {
            continue;
        };
        let Some(predicate_stmt) = predicate_block.statements.last() else {
            continue;
        };
        let predicate_id = node_key(predicate_stmt);
        for dep_stmt in &successor_block.statements {
            let target = node_key(dep_stmt);
            if target == predicate_id {
                continue;
            }
            edges.push(DependenceEdge::new(
                predicate_id.clone(),
                target,
                DependenceKind::Control,
                "",
            ));
        }
    }

    edges
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphs::ast::dispatch::parse_source;

    #[test]
    fn from_uast_computes_control_dependence_for_if() {
        let source = "def f(x):\n    if x:\n        y = 1\n    return 0\n";
        let result = parse_source(source, "python", None).unwrap();
        let pdg = ProgramDependenceGraph::from_uast(&result.uast_root, source);
        assert!(pdg.edges.iter().any(|e| e.kind == DependenceKind::Control));
    }

    /// Issue #154: without real identifier text, two occurrences of the
    /// same variable across statements were never recognized as the
    /// same dependence key -- `pdg.data_deps` was always 0.
    #[test]
    fn from_uast_recovers_data_dependence_via_source_text() {
        let source = "def f():\n    x = 1\n    y = x\n";
        let result = parse_source(source, "python", None).unwrap();
        let pdg = ProgramDependenceGraph::from_uast(&result.uast_root, source);
        assert!(
            pdg.edges
                .iter()
                .any(|e| e.kind == DependenceKind::Data && e.var == "x"),
            "expected a data-dependence edge on `x`, got {:?}",
            pdg.edges
        );
    }

    #[test]
    fn from_uast_without_source_falls_back_to_node_id() {
        let source = "def f():\n    x = 1\n    y = x\n";
        let result = parse_source(source, "python", None).unwrap();
        let pdg = ProgramDependenceGraph::from_uast(&result.uast_root, "");
        assert!(!pdg.edges.iter().any(|e| e.kind == DependenceKind::Data));
    }

    #[test]
    fn metrics_density_uses_statement_count_floor_of_one() {
        let pdg = ProgramDependenceGraph::default();
        let metrics = pdg.metrics();
        assert_eq!(metrics["pdg.data_deps"], 0.0);
        assert_eq!(metrics["pdg.density"], 0.0);
    }

    fn data_edge_vars(source: &str, language: &str) -> HashSet<String> {
        let result = parse_source(source, language, None).unwrap();
        assert!(!result.has_errors, "parse error in {language} fixture");
        let pdg = ProgramDependenceGraph::from_uast(&result.uast_root, source);
        pdg.edges
            .iter()
            .filter(|e| e.kind == DependenceKind::Data)
            .map(|e| e.var.clone())
            .collect()
    }

    #[test]
    fn multilang_data_dependence_covers_params_vardecl_and_compound_assign() {
        let cases = [
            (
                "rust",
                "fn f(a: i32) -> i32 {\n    let x = a + 1;\n    let mut y = x;\n    y += 2;\n    y\n}\n",
                &["a", "x", "y"][..],
            ),
            (
                "typescript",
                "function f(a: number) {\n    const x = a + 1;\n    let y = x;\n    y += 2;\n    return y;\n}\n",
                &["a", "x", "y"][..],
            ),
            (
                "javascript",
                "function f(a) {\n    const x = a + 1;\n    let y = x;\n    y += 2;\n    return y;\n}\n",
                &["a", "x", "y"][..],
            ),
            (
                "go",
                "package p\nfunc f(a int) int {\n    x := a + 1\n    y := x\n    y++\n    return y\n}\n",
                &["a", "x", "y"][..],
            ),
            (
                "cpp",
                "int f(int a) {\n    int x = a + 1;\n    int y = x;\n    return y;\n}\n",
                &["a", "x", "y"][..],
            ),
            (
                "python",
                "def f(a):\n    x = a + 1\n    y = x\n    y += 2\n    return y\n",
                &["a", "x", "y"][..],
            ),
        ];

        for (lang, source, expected_vars) in cases {
            let vars = data_edge_vars(source, lang);
            for &expected in expected_vars {
                assert!(
                    vars.contains(expected),
                    "[{lang}] expected data edge for `{expected}`, got {vars:?}"
                );
            }
            assert!(
                !vars.contains("i32") && !vars.contains("number") && !vars.contains("int"),
                "[{lang}] type name leaked into data edges: {vars:?}"
            );
        }
    }

    #[test]
    fn destructuring_patterns_emit_data_edges_in_rust_and_typescript() {
        let rs = "fn f(p: (i32, i32)) -> i32 {\n    let (a, b) = p;\n    return a + b;\n}\n";
        let rs_vars = data_edge_vars(rs, "rust");
        for expected in ["p", "a", "b"] {
            assert!(
                rs_vars.contains(expected),
                "rust destructuring missing `{expected}` in {rs_vars:?}"
            );
        }

        let ts = "function f(p: { a: number; b: number }) {\n    const { a, b } = p;\n    return a + b;\n}\n";
        let ts_vars = data_edge_vars(ts, "typescript");
        for expected in ["p", "a", "b"] {
            assert!(
                ts_vars.contains(expected),
                "ts destructuring missing `{expected}` in {ts_vars:?}"
            );
        }
    }

    #[test]
    fn for_loop_and_catch_clause_bindings_emit_data_edges() {
        let rs_for = "fn f(xs: &[i32]) -> i32 {\n    let mut s = 0;\n    for x in xs {\n        s += x;\n    }\n    return s;\n}\n";
        let rs_vars = data_edge_vars(rs_for, "rust");
        for expected in ["xs", "x", "s"] {
            assert!(
                rs_vars.contains(expected),
                "rust for-loop missing `{expected}` in {rs_vars:?}"
            );
        }

        let ts_catch = "function f() {\n    try {\n        work();\n    } catch (err) {\n        log(err);\n    }\n}\n";
        let ts_vars = data_edge_vars(ts_catch, "typescript");
        assert!(
            ts_vars.contains("err"),
            "ts catch binding missing `err` in {ts_vars:?}"
        );

        let py_catch =
            "def f():\n    try:\n        work()\n    except ValueError as err:\n        log(err)\n";
        let py_vars = data_edge_vars(py_catch, "python");
        assert!(
            py_vars.contains("err"),
            "python except binding missing `err` in {py_vars:?}"
        );
    }

    #[test]
    fn member_lhs_records_receiver_def_and_index_use() {
        let ts = "function f(arr: number[], i: number, val: number) {\n    arr[i] = val;\n    return arr;\n}\n";
        let vars = data_edge_vars(ts, "typescript");
        for expected in ["i", "val", "arr"] {
            assert!(
                vars.contains(expected),
                "member LHS missing `{expected}` in {vars:?}"
            );
        }
    }

    #[test]
    fn param_data_edges_resolve_to_cpg_nodes() {
        use crate::graphs::cpg::object::CodePropertyGraph;

        let source = "fn f(a: i32) -> i32 {\n    let x = a + 1;\n    return x;\n}\n";
        let result = parse_source(source, "rust", None).unwrap();
        let cpg = CodePropertyGraph::from_uast(&result.uast_root, source);
        let ddg_edges: Vec<_> = cpg
            .edges
            .iter()
            .filter(|e| e.kind == crate::graphs::cpg::models::CPGEdgeKind::Ddg)
            .collect();
        assert!(!ddg_edges.is_empty());
        for edge in ddg_edges {
            assert!(
                cpg.nodes.contains_key(&edge.source),
                "DDG edge source missing from CPG nodes: {}",
                edge.source
            );
            assert!(
                cpg.nodes.contains_key(&edge.target),
                "DDG edge target missing from CPG nodes: {}",
                edge.target
            );
        }
    }

    #[test]
    fn from_function_and_advanced_bindings_work_across_languages() {
        // Rust struct destructuring + `from_function`
        let rs = "fn f(p: Point) -> i32 {\n    let Point { x, y: z } = p;\n    return x + z;\n}\n";
        let parsed = parse_source(rs, "rust", None).unwrap();
        let func = parsed
            .uast_root
            .children
            .iter()
            .find(|c| c.kind == "FunctionDecl")
            .expect("rust FunctionDecl");
        let pdg = ProgramDependenceGraph::from_function(func, rs);
        let rs_vars: HashSet<String> = pdg
            .edges
            .iter()
            .filter(|e| e.kind == DependenceKind::Data)
            .map(|e| e.var.clone())
            .collect();
        for expected in ["p", "x", "z"] {
            assert!(
                rs_vars.contains(expected),
                "missing `{expected}` in {rs_vars:?}"
            );
        }
        assert!(!rs_vars.contains("Point") && !rs_vars.contains("y"));

        // Go method receiver + `var` + `range` loop
        let go = "package p\nfunc (s *Srv) Sum(xs []int) int {\n    var total int = s.base\n    for _, item := range xs {\n        total += item\n    }\n    return total\n}\n";
        let go_vars = data_edge_vars(go, "go");
        for expected in ["s", "xs", "item", "total"] {
            assert!(
                go_vars.contains(expected),
                "go missing `{expected}` in {go_vars:?}"
            );
        }

        // C++ compound assign + update + catch binding
        let cpp = "int f(int a) {\n    int x = a;\n    x += 1;\n    x++;\n    try { work(x); } catch (const int& err) { return err; }\n    return x;\n}\n";
        let cpp_vars = data_edge_vars(cpp, "cpp");
        for expected in ["a", "x", "err"] {
            assert!(
                cpp_vars.contains(expected),
                "cpp missing `{expected}` in {cpp_vars:?}"
            );
        }

        // TypeScript for-of + renamed/default destructuring
        let ts = "function f(items: number[], cfg: any, fallback: number) {\n    const { key: renamed, c = fallback } = cfg;\n    let acc = renamed + c;\n    for (const item of items) {\n        acc += item;\n    }\n    return acc;\n}\n";
        let ts_vars = data_edge_vars(ts, "typescript");
        for expected in ["cfg", "fallback", "renamed", "c", "items", "item", "acc"] {
            assert!(
                ts_vars.contains(expected),
                "ts missing `{expected}` in {ts_vars:?}"
            );
        }
        assert!(!ts_vars.contains("key"));
    }

    #[test]
    fn struct_and_object_field_names_are_not_variable_uses() {
        let rs = "struct P { a: i32, b: i32 }\nfn f(x: i32, b: i32) -> P {\n    let a = 1;\n    let p = P { a: x, b };\n    p\n}\n";
        let rs_vars = data_edge_vars(rs, "rust");
        assert!(
            !rs_vars.contains("a"),
            "rust field name `a` read as a variable: {rs_vars:?}"
        );
        assert!(rs_vars.contains("b"));

        let ts = "function f(x: number, b: number) {\n    const total = 1;\n    const o = { total: x, b };\n    return o;\n}\n";
        let ts_vars = data_edge_vars(ts, "typescript");
        assert!(
            !ts_vars.contains("total"),
            "ts property name `total` read as a variable: {ts_vars:?}"
        );
        assert!(ts_vars.contains("b"));
    }

    fn data_edges_by_text(source: &str, language: &str) -> Vec<(String, String, String)> {
        let result = parse_source(source, language, None).unwrap();
        assert!(!result.has_errors, "parse error in {language} fixture");
        let pdg = ProgramDependenceGraph::from_uast(&result.uast_root, source);
        let text: HashMap<String, String> = pdg
            .statements
            .iter()
            .map(|s| {
                let t = source[s.span.start_byte..s.span.end_byte].to_string();
                (node_key(s), t)
            })
            .collect();
        pdg.edges
            .iter()
            .filter(|e| e.kind == DependenceKind::Data)
            .filter_map(|e| {
                Some((
                    text.get(&e.source)?.clone(),
                    text.get(&e.target)?.clone(),
                    e.var.clone(),
                ))
            })
            .collect()
    }

    #[test]
    fn a_definition_inside_a_nested_loop_body_reaches_the_use_after_the_loop() {
        let cases = [
            (
                "typescript",
                "function f(xs: number[]) {\n    let t = 0;\n    for (const x of xs) {\n        if (x > 0) {\n            t += x;\n        }\n    }\n    return t;\n}\n",
                "t += x;",
                "return t;",
            ),
            (
                "rust",
                "fn f(xs: &[i32]) -> i32 {\n    let mut t = 0;\n    for x in xs {\n        if *x > 0 {\n            t += x;\n        }\n    }\n    return t;\n}\n",
                "t += x;",
                "return t",
            ),
        ];
        for (lang, source, def, use_) in cases {
            let edges = data_edges_by_text(source, lang);
            assert!(
                edges
                    .iter()
                    .any(|(s, t, v)| s == def && t == use_ && v == "t"),
                "[{lang}] expected `{def}` -> `{use_}` on `t`, got {edges:?}"
            );
        }
    }

    #[test]
    fn let_bound_match_and_if_preserve_binding_data_edges() {
        let src = "fn f(x: i32) -> i32 {\n    let r = match x {\n        0 => 1,\n        _ => x,\n    };\n    let s = if r > 0 { r } else { 0 };\n    return s;\n}\n";
        let vars = data_edge_vars(src, "rust");
        for expected in ["x", "r", "s"] {
            assert!(vars.contains(expected), "missing `{expected}` in {vars:?}");
        }
    }
}
