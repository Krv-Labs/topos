//! `ControlFlowGraph` — the CFG translational functor's image in the
//! topos `E`. Implements [`Representation`] and feeds the SIMPLE
//! generator of `H`.
//!
//! Metrics emitted (namespace `cfg.*`):
//! - `cfg.cyclomatic` — McCabe complexity (`E - N + 2P`, with `P = 1`).
//! - `cfg.essential` — essential complexity (structured-decomposition
//!   reduction).
//! - `cfg.nesting_depth` — maximum static nesting depth.
//! - `cfg.longest_path` — longest acyclic path (a rough proxy for path
//!   explosion).
//!
//! The metric algorithms here predate the v0.4.0 migration — they were
//! already hand-written in Rust (as a `topos-pyo3` probe, since Python
//! delegated this hot path to the Rust extension even before this
//! migration started) and are relocated unchanged in logic, only
//! stripped of `pyo3`/`serde` annotations `topos-core` doesn't need.

use std::collections::{HashMap, HashSet};

use petgraph::algo::dominators;
use petgraph::prelude::*;
use petgraph::visit::Reversed;

use super::builder::build_cfg_with_params;
use super::models::{Blocks, CFGEdge, EdgeKind};
use crate::graphs::base::Representation;
use crate::graphs::uast::models::UASTNode;

/// A language-independent control-flow graph built on UAST.
///
/// Construct via [`ControlFlowGraph::from_uast`] for a fully-populated
/// graph, or build `blocks`/`edges` directly for tests.
#[derive(Debug, Clone, Default)]
pub struct ControlFlowGraph {
    pub blocks: Blocks,
    pub edges: Vec<CFGEdge>,
    pub entry_id: usize,
    pub exit_id: usize,
    /// Per-procedure parameter UAST nodes, keyed by each callable's entry block id.
    pub procedure_params: HashMap<usize, Vec<UASTNode>>,
}

impl ControlFlowGraph {
    pub fn new(blocks: Blocks, edges: Vec<CFGEdge>, entry_id: usize, exit_id: usize) -> Self {
        ControlFlowGraph {
            blocks,
            edges,
            entry_id,
            exit_id,
            procedure_params: HashMap::new(),
        }
    }

    /// Build a CFG from a UAST root, covering every callable.
    pub fn from_uast(uast_root: &UASTNode) -> Self {
        let (blocks, edges, entry_id, exit_id, procedure_params) = build_cfg_with_params(uast_root);
        ControlFlowGraph {
            blocks,
            edges,
            entry_id,
            exit_id,
            procedure_params,
        }
    }

    // --- Graph queries ---------------------------------------------------

    pub fn successors(&self, block_id: usize) -> Vec<&CFGEdge> {
        self.edges.iter().filter(|e| e.source == block_id).collect()
    }

    pub fn predecessors(&self, block_id: usize) -> Vec<&CFGEdge> {
        self.edges.iter().filter(|e| e.target == block_id).collect()
    }

    // --- Metrics, delegated to Rust for performance (this crate no
    // longer needs to "delegate" — it just *is* the Rust side now) -------

    pub fn cyclomatic_complexity(&self) -> usize {
        let n = self.blocks.len() as i64;
        let e = self.edges.len() as i64;
        let p = self.connected_components() as i64;
        // E - N + 2P
        let result = e - n + 2 * p;
        if result > 1 {
            result as usize
        } else {
            1
        }
    }

    pub fn essential_complexity(&self) -> usize {
        let unstructured = self
            .edges
            .iter()
            .filter(|e| {
                matches!(
                    e.kind,
                    EdgeKind::Break | EdgeKind::Continue | EdgeKind::Return
                )
            })
            .count();
        (unstructured + 1).max(1)
    }

    /// Maximum static nesting depth: how many branch regions the most
    /// deeply-buried block sits inside.
    ///
    /// A block is *inside* branch head `h` when it is reachable from one
    /// of `h`'s `True`/`SwitchCase` successors **and does not
    /// post-dominate `h`**. Post-domination is what closes the region:
    /// the join where every path out of the branch reconverges
    /// post-dominates the head, so the walk stops there and whatever
    /// follows the branch is outside it.
    ///
    /// That second clause is the whole fix for issue #231.
    ///
    /// Successor walks skip [`Self::is_back_edge`] targets so loop
    /// `Loopback`/`Continue` cycles cannot re-increment depth (issue #288). The previous
    /// implementation relaxed a depth map monotonically along `True`
    /// edges and never restored at a join, so *sequential* branches
    /// accumulated as if they were nested — `adapters/discovery.rs`
    /// reported 1008 against a true nesting of ~3.
    ///
    /// ponytail: a branch whose join does not post-dominate its head —
    /// a `switch` where one arm returns — leaks one level onto the code
    /// after it, because there is no join left to stop the walk. Bounded
    /// and rare, where the old bug was unbounded and routine. The real
    /// upgrade is to read nesting off the UAST scope tree, where it is
    /// syntactic rather than recovered.
    pub fn max_nesting_depth(&self) -> usize {
        let mut graph = DiGraph::<usize, ()>::new();
        let mut indices: HashMap<usize, NodeIndex> = HashMap::new();
        for &id in self.blocks.keys() {
            indices.insert(id, graph.add_node(id));
        }
        for edge in &self.edges {
            if let (Some(&s), Some(&t)) = (indices.get(&edge.source), indices.get(&edge.target)) {
                graph.add_edge(s, t, ());
            }
        }
        let Some(&exit_idx) = indices.get(&self.exit_id) else {
            return 0;
        };
        let post_dom = dominators::simple_fast(Reversed(&graph), exit_idx);

        let mut depth: HashMap<usize, usize> = HashMap::new();
        for &head in self.blocks.keys() {
            let entries: Vec<usize> = self
                .successors(head)
                .iter()
                .filter(|e| matches!(e.kind, EdgeKind::True | EdgeKind::SwitchCase))
                .map(|e| e.target)
                .collect();
            if entries.is_empty() {
                continue;
            }
            // Blocks that post-dominate the head bound the region. A head
            // with no path to `exit` (an infinite loop) has none, so its
            // region stays open — the same degrade-don't-panic stance
            // `longest_acyclic_path` takes on an untagged cycle.
            let stop: HashSet<usize> = indices
                .get(&head)
                .into_iter()
                .flat_map(|&idx| post_dom.dominators(idx).into_iter().flatten())
                .map(|idx| graph[idx])
                .collect();

            let mut seen = stop;
            let mut stack = entries;
            while let Some(id) = stack.pop() {
                if !seen.insert(id) {
                    continue;
                }
                *depth.entry(id).or_insert(0) += 1;
                stack.extend(
                    self.successors(id)
                        .iter()
                        .filter(|e| !Self::is_back_edge(e.kind))
                        .map(|e| e.target),
                );
            }
        }
        depth.values().copied().max().unwrap_or(0)
    }

    /// `Loopback` and `Continue` are the only edge kinds the builder
    /// ever uses to jump backward to an already-visited block (both
    /// target a loop header). Stripping them makes the remaining graph a
    /// true DAG, so a topological-sort DP replaces what used to be
    /// exponential path enumeration.
    ///
    /// If that invariant is ever violated by an edge case the builder
    /// doesn't tag correctly, we degrade to `0` rather than panic — see
    /// the `longest_acyclic_path_returns_zero_on_untagged_cycle` test
    /// below. A single file with an unusual control-flow shape shouldn't
    /// be able to crash a whole `evaluate`/`inspect` run.
    pub fn longest_acyclic_path(&self) -> usize {
        let mut graph = DiGraph::<usize, ()>::new();
        let mut indices: HashMap<usize, NodeIndex> = HashMap::new();
        for &id in self.blocks.keys() {
            indices.insert(id, graph.add_node(id));
        }
        for edge in &self.edges {
            if matches!(edge.kind, EdgeKind::Loopback | EdgeKind::Continue) {
                continue;
            }
            if let (Some(&s), Some(&t)) = (indices.get(&edge.source), indices.get(&edge.target)) {
                graph.add_edge(s, t, ());
            }
        }

        let Ok(order) = petgraph::algo::toposort(&graph, None) else {
            return 0;
        };

        let Some(&entry_idx) = indices.get(&self.entry_id) else {
            return 0;
        };
        let mut dist: HashMap<NodeIndex, usize> = HashMap::new();
        dist.insert(entry_idx, 0);
        for node in order {
            let Some(&d) = dist.get(&node) else {
                continue;
            };
            for succ in graph.neighbors(node) {
                let candidate = d + 1;
                let entry = dist.entry(succ).or_insert(0);
                if candidate > *entry {
                    *entry = candidate;
                }
            }
        }

        indices
            .get(&self.exit_id)
            .and_then(|idx| dist.get(idx))
            .copied()
            .unwrap_or(0)
    }

    /// Builder back-edges that close loop cycles (body/continue → header).
    fn is_back_edge(kind: EdgeKind) -> bool {
        matches!(kind, EdgeKind::Loopback | EdgeKind::Continue)
    }

    fn connected_components(&self) -> usize {
        let mut graph = UnGraph::<usize, ()>::default();
        let mut indices = HashMap::new();
        for &id in self.blocks.keys() {
            indices.insert(id, graph.add_node(id));
        }
        for edge in &self.edges {
            if let (Some(&s), Some(&t)) = (indices.get(&edge.source), indices.get(&edge.target)) {
                graph.add_edge(s, t, ());
            }
        }
        petgraph::algo::connected_components(&graph)
    }
}

impl Representation for ControlFlowGraph {
    fn name(&self) -> &str {
        "cfg"
    }

    /// SIMPLE generator of `H(G_qual)`.
    fn dimension(&self) -> &str {
        "simple"
    }

    fn metrics(&self) -> HashMap<String, f64> {
        HashMap::from([
            (
                "cfg.cyclomatic".to_string(),
                self.cyclomatic_complexity() as f64,
            ),
            (
                "cfg.essential".to_string(),
                self.essential_complexity() as f64,
            ),
            (
                "cfg.nesting_depth".to_string(),
                self.max_nesting_depth() as f64,
            ),
            (
                "cfg.longest_path".to_string(),
                self.longest_acyclic_path() as f64,
            ),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphs::cfg::models::BasicBlock;

    fn blocks_from(pairs: &[(usize, &str)]) -> Blocks {
        pairs
            .iter()
            .map(|&(id, label)| (id, BasicBlock::new(id, label)))
            .collect()
    }

    #[test]
    fn cyclomatic_complexity_linear() {
        let cfg = ControlFlowGraph::new(
            blocks_from(&[(0, "entry"), (1, "exit")]),
            vec![CFGEdge::new(0, 1, EdgeKind::Unconditional)],
            0,
            1,
        );
        assert_eq!(cfg.cyclomatic_complexity(), 1);
    }

    #[test]
    fn cyclomatic_complexity_if_else() {
        let cfg = ControlFlowGraph::new(
            blocks_from(&[(0, "entry"), (1, "if"), (2, "else"), (3, "exit")]),
            vec![
                CFGEdge::new(0, 1, EdgeKind::True),
                CFGEdge::new(0, 2, EdgeKind::False),
                CFGEdge::new(1, 3, EdgeKind::Unconditional),
                CFGEdge::new(2, 3, EdgeKind::Unconditional),
            ],
            0,
            3,
        );
        // E = 4, N = 4, P = 1 => 4 - 4 + 2*1 = 2
        assert_eq!(cfg.cyclomatic_complexity(), 2);
    }

    #[test]
    fn essential_complexity_counts_unstructured_edges() {
        let cfg = ControlFlowGraph::new(
            blocks_from(&[(0, "entry"), (1, "exit")]),
            vec![CFGEdge::new(0, 1, EdgeKind::Return)],
            0,
            1,
        );
        assert_eq!(cfg.essential_complexity(), 2);
    }

    /// One `if` inside another's then-branch. Was previously asserted by
    /// a test *named* `..._of_sequential_true_branches` that in fact
    /// built this nested chain — so nothing in the suite pinned the
    /// sibling case, which is how issue #231 survived.
    #[test]
    fn max_nesting_depth_of_nested_branches() {
        let cfg = ControlFlowGraph::new(
            blocks_from(&[
                (0, "if_1"),
                (1, "then_1/if_2"),
                (2, "then_2"),
                (3, "join_2"),
                (4, "join_1"),
                (5, "exit"),
            ]),
            vec![
                CFGEdge::new(0, 1, EdgeKind::True),
                CFGEdge::new(0, 4, EdgeKind::False),
                CFGEdge::new(1, 2, EdgeKind::True),
                CFGEdge::new(1, 3, EdgeKind::False),
                CFGEdge::new(2, 3, EdgeKind::Unconditional),
                CFGEdge::new(3, 4, EdgeKind::Unconditional),
                CFGEdge::new(4, 5, EdgeKind::Unconditional),
            ],
            0,
            5,
        );
        assert_eq!(cfg.max_nesting_depth(), 2);
    }

    /// Regression test for issue #231: two `if`s one after the other are
    /// depth 1, not depth 2. The second branch starts from the first
    /// one's join, which is *outside* it.
    #[test]
    fn max_nesting_depth_of_sequential_branches_does_not_accumulate() {
        let cfg = ControlFlowGraph::new(
            blocks_from(&[
                (0, "if_1"),
                (1, "then_1"),
                (2, "join_1/if_2"),
                (3, "then_2"),
                (4, "join_2"),
                (5, "exit"),
            ]),
            vec![
                CFGEdge::new(0, 1, EdgeKind::True),
                CFGEdge::new(0, 2, EdgeKind::False),
                CFGEdge::new(1, 2, EdgeKind::Unconditional),
                CFGEdge::new(2, 3, EdgeKind::True),
                CFGEdge::new(2, 4, EdgeKind::False),
                CFGEdge::new(3, 4, EdgeKind::Unconditional),
                CFGEdge::new(4, 5, EdgeKind::Unconditional),
            ],
            0,
            5,
        );
        assert_eq!(cfg.max_nesting_depth(), 1);
    }

    /// The shape that produced 1008 on a 460-line file: `k` sequential
    /// diamonds. Depth is 1 no matter how long the file gets.
    #[test]
    fn max_nesting_depth_stays_flat_across_many_sequential_branches() {
        let k = 40;
        let mut blocks = Blocks::new();
        let mut edges = Vec::new();
        let mut next_id = 0usize;

        blocks.insert(0, BasicBlock::new(0, "entry"));
        next_id += 1;
        let mut current_split = 0usize;

        for _ in 0..k {
            let true_id = next_id;
            next_id += 1;
            let join_id = next_id;
            next_id += 1;
            blocks.insert(true_id, BasicBlock::new(true_id, "if_then"));
            blocks.insert(join_id, BasicBlock::new(join_id, "if_join"));

            edges.push(CFGEdge::new(current_split, true_id, EdgeKind::True));
            edges.push(CFGEdge::new(current_split, join_id, EdgeKind::False));
            edges.push(CFGEdge::new(true_id, join_id, EdgeKind::Unconditional));

            current_split = join_id;
        }

        let cfg = ControlFlowGraph::new(blocks, edges, 0, current_split);
        assert_eq!(cfg.max_nesting_depth(), 1);
    }

    /// Issue #288: branch inside a loop must not re-count nesting through
    /// the Loopback edge. Shape mirrors `for { if cond { body } }`.
    #[test]
    fn max_nesting_depth_if_inside_loop_is_one() {
        // entry → header -True→ then → join -Loopback→ header
        //                 -False→ after → exit
        //                         then -Uncond→ join
        let cfg = ControlFlowGraph::new(
            blocks_from(&[
                (0, "entry"),
                (1, "header"),
                (2, "then"),
                (3, "join"),
                (4, "after"),
                (5, "exit"),
            ]),
            vec![
                CFGEdge::new(0, 1, EdgeKind::Unconditional),
                CFGEdge::new(1, 2, EdgeKind::True),
                CFGEdge::new(1, 4, EdgeKind::False),
                CFGEdge::new(2, 3, EdgeKind::Unconditional),
                CFGEdge::new(3, 1, EdgeKind::Loopback),
                CFGEdge::new(4, 5, EdgeKind::Unconditional),
            ],
            0,
            5,
        );
        assert_eq!(cfg.max_nesting_depth(), 1);
    }

    /// Nested ifs inside a loop: only the two True edges count.
    #[test]
    fn max_nesting_depth_nested_ifs_inside_loop() {
        let cfg = ControlFlowGraph::new(
            blocks_from(&[
                (0, "entry"),
                (1, "header"),
                (2, "outer_then"),
                (3, "inner_then"),
                (4, "join"),
                (5, "after"),
                (6, "exit"),
            ]),
            vec![
                CFGEdge::new(0, 1, EdgeKind::Unconditional),
                CFGEdge::new(1, 2, EdgeKind::True),
                CFGEdge::new(1, 5, EdgeKind::False),
                CFGEdge::new(2, 3, EdgeKind::True),
                CFGEdge::new(2, 4, EdgeKind::False),
                CFGEdge::new(3, 4, EdgeKind::Unconditional),
                CFGEdge::new(4, 1, EdgeKind::Loopback),
                CFGEdge::new(5, 6, EdgeKind::Unconditional),
            ],
            0,
            6,
        );
        assert_eq!(cfg.max_nesting_depth(), 2);
    }

    /// Switch arm inside a loop increments once (SwitchCase), not via Loopback.
    #[test]
    fn max_nesting_depth_switch_inside_loop() {
        let cfg = ControlFlowGraph::new(
            blocks_from(&[
                (0, "entry"),
                (1, "header"),
                (2, "arm"),
                (3, "join"),
                (4, "after"),
                (5, "exit"),
            ]),
            vec![
                CFGEdge::new(0, 1, EdgeKind::Unconditional),
                CFGEdge::new(1, 2, EdgeKind::SwitchCase),
                CFGEdge::new(1, 4, EdgeKind::False),
                CFGEdge::new(2, 3, EdgeKind::Unconditional),
                CFGEdge::new(3, 1, EdgeKind::Loopback),
                CFGEdge::new(4, 5, EdgeKind::Unconditional),
            ],
            0,
            5,
        );
        assert_eq!(cfg.max_nesting_depth(), 1);
    }

    /// Continue back-edge must not inflate depth either.
    #[test]
    fn max_nesting_depth_ignores_continue_back_edge() {
        let cfg = ControlFlowGraph::new(
            blocks_from(&[(0, "entry"), (1, "header"), (2, "body"), (3, "exit")]),
            vec![
                CFGEdge::new(0, 1, EdgeKind::Unconditional),
                CFGEdge::new(1, 2, EdgeKind::True),
                CFGEdge::new(1, 3, EdgeKind::False),
                CFGEdge::new(2, 1, EdgeKind::Continue),
            ],
            0,
            3,
        );
        assert_eq!(cfg.max_nesting_depth(), 1);
    }

    #[test]
    fn longest_acyclic_path_forward_flow() {
        let cfg = ControlFlowGraph::new(
            blocks_from(&[(0, "entry"), (1, "b1"), (2, "exit")]),
            vec![
                CFGEdge::new(0, 1, EdgeKind::Unconditional),
                CFGEdge::new(1, 2, EdgeKind::Unconditional),
            ],
            0,
            2,
        );
        assert_eq!(cfg.longest_acyclic_path(), 2);
    }

    /// Regression test for issue #113: `k` sequential if/else diamonds
    /// used to force `2^k` path enumerations (hang); the DAG-DP
    /// implementation stays `O(V+E)`.
    #[test]
    fn longest_acyclic_path_many_sequential_branches() {
        let k = 40;
        let mut blocks = Blocks::new();
        let mut edges = Vec::new();
        let mut next_id = 0usize;

        blocks.insert(0, BasicBlock::new(0, "entry"));
        next_id += 1;
        let mut current_split = 0usize;

        for _ in 0..k {
            let true_id = next_id;
            next_id += 1;
            let false_id = next_id;
            next_id += 1;
            let join_id = next_id;
            next_id += 1;
            blocks.insert(true_id, BasicBlock::new(true_id, ""));
            blocks.insert(false_id, BasicBlock::new(false_id, ""));
            blocks.insert(join_id, BasicBlock::new(join_id, ""));

            edges.push(CFGEdge::new(current_split, true_id, EdgeKind::True));
            edges.push(CFGEdge::new(current_split, false_id, EdgeKind::False));
            edges.push(CFGEdge::new(true_id, join_id, EdgeKind::Unconditional));
            edges.push(CFGEdge::new(false_id, join_id, EdgeKind::Unconditional));

            current_split = join_id;
        }
        let exit_id = current_split;

        let cfg = ControlFlowGraph::new(blocks, edges, 0, exit_id);
        assert_eq!(cfg.longest_acyclic_path(), 2 * k);
    }

    #[test]
    fn longest_acyclic_path_returns_zero_on_untagged_cycle() {
        let blocks = blocks_from(&[(0, "a"), (1, "b"), (2, "c")]);
        let edges = vec![
            CFGEdge::new(0, 1, EdgeKind::True),
            CFGEdge::new(1, 2, EdgeKind::True),
            CFGEdge::new(2, 0, EdgeKind::True),
        ];
        let cfg = ControlFlowGraph::new(blocks, edges, 0, 2);
        assert_eq!(cfg.longest_acyclic_path(), 0);
    }

    #[test]
    fn from_uast_empty_file_is_trivially_connected() {
        use crate::graphs::ast::dispatch::parse_source;
        let result = parse_source("", "python", None).unwrap();
        let cfg = ControlFlowGraph::from_uast(&result.uast_root);
        assert_eq!(cfg.cyclomatic_complexity(), 1);
    }

    #[test]
    fn from_uast_survives_deeply_nested_supported_languages() {
        use crate::graphs::ast::dispatch::parse_source;
        const DEPTH: usize = 10_000;
        let open = "(".repeat(DEPTH);
        let close = ")".repeat(DEPTH);
        let cases = [
            ("python", format!("x = {open}1{close}\n")),
            ("rust", format!("const X: i32 = {open}1{close};\n")),
            ("javascript", format!("const x = {open}1{close};\n")),
            ("typescript", format!("const x: number = {open}1{close};\n")),
            ("cpp", format!("int x = {open}1{close};\n")),
            ("go", format!("package p\nvar x = {open}1{close}\n")),
        ];

        for (language, source) in cases {
            let result = parse_source(&source, language, None).unwrap();
            let cfg = ControlFlowGraph::from_uast(&result.uast_root);

            assert!(!cfg.blocks.is_empty(), "failed for {language}");
        }
    }

    #[test]
    fn from_uast_survives_deeply_nested_control_flow() {
        use crate::graphs::ast::dispatch::parse_source;
        // Nested parens (above) exercise parse/clone/drop but contain no
        // control flow; nested `if`s drive the CFG builder's continuation
        // machinery itself, which is what must stay stack-safe. The UAST
        // shape is language-neutral past the mapper, so one language
        // suffices. Depth is bounded by cost (block statements clone
        // their subtree, so nested control flow is quadratic to build);
        // the deliberately small thread stack is what makes this depth a
        // hard stack-safety gate — a recursive builder overflows 512 KiB
        // immediately, while the iterative machine stays on the heap.
        const DEPTH: usize = 1_000;
        let mut source = String::from("function f(x) {\n");
        source.push_str(&"if (x) { ".repeat(DEPTH));
        source.push_str("x = 1;");
        source.push_str(&" }".repeat(DEPTH));
        source.push_str("\n}\n");

        let cyclomatic = std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn(move || {
                let result = parse_source(&source, "javascript", None).unwrap();
                let cfg = ControlFlowGraph::from_uast(&result.uast_root);
                cfg.cyclomatic_complexity()
            })
            .expect("spawn test thread")
            .join()
            .expect("deeply nested control flow must not overflow the stack");

        assert_eq!(cyclomatic, DEPTH + 1);
    }

    #[test]
    fn from_uast_single_if_has_cyclomatic_two() {
        use crate::graphs::ast::dispatch::parse_source;
        let source = "def f(x):\n    if x:\n        return 1\n    return 0\n";
        let result = parse_source(source, "python", None).unwrap();
        let cfg = ControlFlowGraph::from_uast(&result.uast_root);
        assert_eq!(cfg.cyclomatic_complexity(), 2);
    }

    #[test]
    fn from_uast_python_match_counts_each_arm() {
        use crate::graphs::ast::dispatch::parse_source;
        let source = "def f(x):\n    match x:\n        case 1:\n            y = 1\n        case 2:\n            y = 2\n        case _:\n            y = 3\n    return y\n";
        let result = parse_source(source, "python", None).unwrap();
        let cfg = ControlFlowGraph::from_uast(&result.uast_root);
        // 3 case arms => 3 branches (was 1 before `match_statement` was mapped).
        assert_eq!(cfg.cyclomatic_complexity(), 3);
    }

    #[test]
    fn from_uast_javascript_switch_counts_each_arm() {
        use crate::graphs::ast::dispatch::parse_source;
        let source = "function f(x) {\n  let y;\n  switch (x) {\n    case 1: y = 1;\n    case 2: y = 2;\n    default: y = 3;\n  }\n  return y;\n}\n";
        let result = parse_source(source, "javascript", None).unwrap();
        let cfg = ControlFlowGraph::from_uast(&result.uast_root);
        assert_eq!(cfg.cyclomatic_complexity(), 3);
    }

    #[test]
    fn from_uast_typescript_switch_case_keeps_statements_before_break() {
        use crate::graphs::ast::dispatch::parse_source;
        let source = "function f(x: number, d: number): number {\n  let r = 0;\n  switch (x) {\n    case 1:\n      r = d;\n      break;\n    default:\n      r = 1;\n      break;\n  }\n  return r;\n}\n";
        let result = parse_source(source, "typescript", None).unwrap();
        let cfg = ControlFlowGraph::from_uast(&result.uast_root);
        let stmts: Vec<&str> = cfg
            .blocks
            .values()
            .flat_map(|b| b.statements.iter().map(|s| s.kind.as_str()))
            .collect();
        assert!(
            stmts.contains(&"ExprStmt") || stmts.contains(&"AssignExpr"),
            "expected assignment statement in switch case to be present in CFG statements, got: {stmts:?}"
        );
    }

    #[test]
    fn from_uast_cpp_switch_counts_each_arm() {
        use crate::graphs::ast::dispatch::parse_source;
        let source = "int f(int x) {\n    int y;\n    switch (x) {\n        case 1: y = 1;\n        case 2: y = 2;\n        default: y = 3;\n    }\n    return y;\n}\n";
        let result = parse_source(source, "cpp", None).unwrap();
        let cfg = ControlFlowGraph::from_uast(&result.uast_root);
        assert_eq!(cfg.cyclomatic_complexity(), 3);
    }

    #[test]
    fn from_uast_cpp_do_while_body_keeps_its_branches() {
        use crate::graphs::ast::dispatch::parse_source;
        // C++ `do_statement` is a loop (`WhileStmt`): the body's `if` and the
        // loop itself each add a branch, as for JavaScript `do … while`.
        let source = "int f(int n) {\n    int s = 0;\n    do {\n        if (n % 2) { s += n; }\n        n--;\n    } while (n > 0);\n    return s;\n}\n";
        let result = parse_source(source, "cpp", None).unwrap();
        let cfg = ControlFlowGraph::from_uast(&result.uast_root);
        assert_eq!(cfg.cyclomatic_complexity(), 3);
    }

    #[test]
    fn from_uast_go_discriminantless_switch_counts_each_case_once() {
        use crate::graphs::ast::dispatch::parse_source;
        // Regression: the discriminant-less Go switch used to flatten each
        // case's statements into separate branches (over-count).
        let source = "package p\nfunc f(x int) int {\n\tvar y int\n\tswitch {\n\tcase x > 2:\n\t\ty = 1\n\t\ty = 11\n\tcase x > 1:\n\t\ty = 2\n\t\ty = 22\n\tdefault:\n\t\ty = 3\n\t}\n\treturn y\n}\n";
        let result = parse_source(source, "go", None).unwrap();
        let cfg = ControlFlowGraph::from_uast(&result.uast_root);
        // 3 case arms => exactly 3 SwitchCase branches, not one per statement
        // (regression: the discriminant-less Go switch used to flatten each
        // case's statements into separate branches).
        let switch_branches = cfg
            .edges
            .iter()
            .filter(|e| e.kind == EdgeKind::SwitchCase)
            .count();
        assert_eq!(switch_branches, 3);
        // Cyclomatic used to read 4 here: the `package` clause survived the
        // module-level filter and bought Go an empty extra callable worth
        // +1 (issue #230). It now matches the identical C++ program above.
        assert_eq!(cfg.cyclomatic_complexity(), 3);
    }

    #[test]
    fn from_uast_rust_top_level_const_and_static_do_not_inflate_cyclomatic() {
        use crate::graphs::ast::dispatch::parse_source;
        let plain = "fn f(x: i32) -> i32 { if x > 0 { 1 } else { 0 } }\n";
        let with_consts = "const LIMIT: i32 = 10;\nstatic NAME: &str = \"a\";\nfn f(x: i32) -> i32 { if x > 0 { 1 } else { 0 } }\n";
        let cfg_plain =
            ControlFlowGraph::from_uast(&parse_source(plain, "rust", None).unwrap().uast_root);
        let cfg_consts = ControlFlowGraph::from_uast(
            &parse_source(with_consts, "rust", None).unwrap().uast_root,
        );
        assert_eq!(
            cfg_consts.cyclomatic_complexity(),
            cfg_plain.cyclomatic_complexity()
        );
    }

    #[test]
    fn from_uast_rust_match_and_js_loops_emit_expected_edges() {
        use crate::graphs::ast::dispatch::parse_source;
        let rs = "fn f(x: i32) -> i32 { match x { 1 => 10, 2 => 20, _ => 30 } }\n";
        let cfg_rs =
            ControlFlowGraph::from_uast(&parse_source(rs, "rust", None).unwrap().uast_root);
        assert_eq!(
            cfg_rs
                .edges
                .iter()
                .filter(|e| e.kind == EdgeKind::SwitchCase)
                .count(),
            3
        );
        assert_eq!(cfg_rs.cyclomatic_complexity(), 3);

        let js = "function f(xs) { let n = 0; for (const x of xs) { n += x; } do { n++; } while (n < 5); return n; }\n";
        let cfg_js =
            ControlFlowGraph::from_uast(&parse_source(js, "javascript", None).unwrap().uast_root);
        assert_eq!(
            cfg_js
                .edges
                .iter()
                .filter(|e| e.kind == EdgeKind::Loopback)
                .count(),
            2
        );
        assert_eq!(cfg_js.cyclomatic_complexity(), 3);
    }

    #[test]
    fn from_uast_rust_tail_expression_is_represented_in_cfg() {
        use crate::graphs::ast::dispatch::parse_source;
        let rs = "fn f(x: i32) -> i32 {\n    let s = x + 1;\n    s\n}\n";
        let cfg = ControlFlowGraph::from_uast(&parse_source(rs, "rust", None).unwrap().uast_root);
        let stmt_kinds: Vec<&str> = cfg
            .blocks
            .iter()
            .flat_map(|(_, b)| b.statements.iter())
            .map(|s| s.kind.as_str())
            .collect();
        assert!(
            stmt_kinds.contains(&"Identifier") || stmt_kinds.contains(&"ReturnStmt"),
            "expected tail expression `s` in CFG nodes, got: {stmt_kinds:?}"
        );
    }
}
