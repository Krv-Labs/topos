//! Pure-Rust 3-layer Lightweight Code Property Graph (`LiteCpg`).
//!
//! Decoupled from GitNexus and LadybugDB (no Node.js, no native graph store):
//!
//! - **Layer 1 (Normalized UAST):** Parsed [`UASTNode`] trees plus
//!   [`block_statement_sequences`] for statement-level block analysis.
//! - **Layer 2 (Containment Hierarchy):** Deterministic `Package -> Module ->
//!   File -> Function` [`BoundaryId`] and `Contains` edges.
//! - **Layer 3 (1-Hop Symbol Anchors):** Syntactic `Calls` and `UsesType`
//!   edges attached to every callable.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::Serialize;

use super::boundary::{normalize_posix_path, BoundaryId, BoundaryResolver};
use super::symbols::{collect_calls, collect_type_refs, CallRef, TypeUsage};
use crate::functors::probes::ast::scopes::function_scopes;
use crate::graphs::ast::dispatch::parse_source;
use crate::graphs::uast::models::{SourceSpan, UASTNode};

/// One parsed source file in a [`LiteCpg`].
#[derive(Debug, Clone, Serialize)]
pub struct LiteCpgFile {
    pub id: String,
    pub path: PathBuf,
    pub language: String,
    pub boundary: BoundaryId,
    #[serde(skip)]
    pub uast_root: UASTNode,
}

/// One callable (function/method) node in a [`LiteCpg`].
#[derive(Debug, Clone, Serialize)]
pub struct FunctionNode {
    pub id: String,
    pub name: String,
    pub qualified_name: String,
    /// Matches `scopes::function_scopes` (`"function" | "method" | "async_function" | "closure"`),
    /// where `"closure"` denotes a nested `FunctionDecl`/`MethodDecl` (e.g. nested `fn`,
    /// Python nested `def`, or JS/TS `arrow_function` inside another callable) — not
    /// `LambdaExpr` (Rust `closure_expression`).
    pub kind: String,
    pub nested: bool,
    pub lang: String,
    pub boundary: BoundaryId,
    pub span: SourceSpan,
    pub uast_root_id: String,
    pub calls: Vec<CallRef>,
    pub type_refs: Vec<TypeUsage>,
}

/// Edge family in a [`LiteCpg`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LiteCpgEdgeKind {
    Contains,
    Calls,
    UsesType,
}

/// A directed edge in a [`LiteCpg`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct LiteCpgEdge {
    pub source: String,
    pub target: String,
    pub kind: LiteCpgEdgeKind,
}

/// Non-fatal per-file issue recorded during [`LiteCpg::from_sources`].
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct LiteCpgDiagnostic {
    pub path: PathBuf,
    pub reason: String,
}

/// Pure-Rust 3-layer lightweight CPG (Normalized UAST + Containment + 1-hop symbols).
#[derive(Debug, Clone, Default, Serialize)]
pub struct LiteCpg {
    pub files: Vec<LiteCpgFile>,
    pub functions: Vec<FunctionNode>,
    pub edges: Vec<LiteCpgEdge>,
    /// Non-fatal per-file issues (unsupported language or parse error), sorted by `path`.
    pub diagnostics: Vec<LiteCpgDiagnostic>,
}

/// Return ordered statement subtrees inside each `BlockStmt` container of
/// `func_node`, excluding `Comment`, `ImportDecl`, and empty statements.
///
/// Useful for sliding-window statement-block fingerprinting and k-gram analysis.
pub fn block_statement_sequences<'a>(func_node: &'a UASTNode) -> Vec<Vec<&'a UASTNode>> {
    let mut sequences = Vec::new();
    let mut stack = vec![func_node];
    while let Some(node) = stack.pop() {
        if node.kind == "BlockStmt" {
            let stmts: Vec<&'a UASTNode> = node
                .children
                .iter()
                .filter(|c| {
                    !matches!(c.kind.as_str(), "Comment" | "ImportDecl")
                        && c.native.node_kind != "empty_statement"
                })
                .collect();
            if !stmts.is_empty() {
                sequences.push(stmts);
            }
        }
        stack.extend(node.children.iter().rev());
    }
    sequences
}

impl LiteCpg {
    /// Build a deterministic 3-layer `LiteCpg` from `(relative_path, language, source)`
    /// tuples rooted at `repo_root` (used to locate `Cargo.toml` / `package.json` for
    /// [`BoundaryId`]).
    ///
    /// Unsupported languages and parse errors are skipped without aborting the batch
    /// and recorded in [`LiteCpg::diagnostics`].
    pub fn from_sources<'a>(
        repo_root: &Path,
        sources: impl IntoIterator<Item = (&'a Path, &'a str, &'a str)>,
    ) -> Self {
        let mut resolver = BoundaryResolver::new(repo_root);
        let mut graph = LiteCpg::default();
        let mut edge_set: BTreeSet<LiteCpgEdge> = BTreeSet::new();

        for (rel_path, language, source) in sources {
            let norm_path = normalize_posix_path(rel_path);
            let path_str = norm_path.to_string_lossy().into_owned();
            match parse_source(source, language, Some(&path_str)) {
                Ok(parsed) => {
                    let boundary = resolver.resolve(&norm_path, language);
                    graph.ingest_uast(parsed.uast_root, source, boundary, &mut edge_set);
                }
                Err(err) => {
                    graph.diagnostics.push(LiteCpgDiagnostic {
                        path: norm_path,
                        reason: err.to_string(),
                    });
                }
            }
        }

        graph.edges = edge_set.into_iter().collect();
        graph.sort_deterministically();
        graph
    }

    /// Build a single-file `LiteCpg` from an already-parsed [`UASTNode`] and explicit
    /// [`BoundaryId`] (zero filesystem access).
    pub fn from_uast(uast_root: UASTNode, source: &str, boundary: BoundaryId) -> Self {
        let mut graph = LiteCpg::default();
        let mut edge_set: BTreeSet<LiteCpgEdge> = BTreeSet::new();
        graph.ingest_uast(uast_root, source, boundary, &mut edge_set);
        graph.edges = edge_set.into_iter().collect();
        graph.sort_deterministically();
        graph
    }

    fn ingest_uast(
        &mut self,
        uast_root: UASTNode,
        source: &str,
        boundary: BoundaryId,
        edge_set: &mut BTreeSet<LiteCpgEdge>,
    ) {
        let pkg_id = format!("pkg:{}", boundary.package);
        let mod_id = format!("mod:{}:{}", boundary.package, boundary.module);
        let file_id = format!("file:{}", boundary.file.to_string_lossy());

        edge_set.insert(LiteCpgEdge {
            source: pkg_id,
            target: mod_id.clone(),
            kind: LiteCpgEdgeKind::Contains,
        });
        edge_set.insert(LiteCpgEdge {
            source: mod_id,
            target: file_id.clone(),
            kind: LiteCpgEdgeKind::Contains,
        });

        let scopes = function_scopes(&uast_root, source);
        for scope in scopes {
            let calls = collect_calls(scope.node, source);
            let type_refs = collect_type_refs(scope.node, source);
            let fn_id = if scope.node.id.is_empty() {
                format!(
                    "fn:{}:{}:{}",
                    boundary.file.to_string_lossy(),
                    scope.qualified_name,
                    scope.start_line
                )
            } else {
                scope.node.id.clone()
            };

            edge_set.insert(LiteCpgEdge {
                source: file_id.clone(),
                target: fn_id.clone(),
                kind: LiteCpgEdgeKind::Contains,
            });
            for call in &calls {
                edge_set.insert(LiteCpgEdge {
                    source: fn_id.clone(),
                    target: format!("sym:{}", call.callee),
                    kind: LiteCpgEdgeKind::Calls,
                });
            }
            for tref in &type_refs {
                edge_set.insert(LiteCpgEdge {
                    source: fn_id.clone(),
                    target: format!("type:{}", tref.name),
                    kind: LiteCpgEdgeKind::UsesType,
                });
            }

            self.functions.push(FunctionNode {
                id: fn_id,
                name: scope.name,
                qualified_name: scope.qualified_name,
                kind: scope.kind.to_string(),
                nested: scope.kind == "closure",
                lang: uast_root.lang.clone(),
                boundary: boundary.clone(),
                span: scope.node.span.clone(),
                uast_root_id: uast_root.id.clone(),
                calls,
                type_refs,
            });
        }

        self.files.push(LiteCpgFile {
            id: file_id,
            path: boundary.file.clone(),
            language: uast_root.lang.clone(),
            boundary,
            uast_root,
        });
    }

    fn sort_deterministically(&mut self) {
        self.files.sort_by(|a, b| a.path.cmp(&b.path));
        self.functions.sort_by(|a, b| {
            a.boundary
                .file
                .cmp(&b.boundary.file)
                .then(a.span.start_byte.cmp(&b.span.start_byte))
                .then(a.qualified_name.cmp(&b.qualified_name))
                .then(a.id.cmp(&b.id))
        });
        self.edges.sort_by(|a, b| {
            a.kind
                .cmp(&b.kind)
                .then(a.source.cmp(&b.source))
                .then(a.target.cmp(&b.target))
        });
        self.diagnostics.sort();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn from_sources_is_deterministic_across_input_order_and_records_diagnostics() {
        let dir = std::env::temp_dir().join(format!("topos_lite_cpg_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("crates/core/src")).unwrap();
        std::fs::write(
            dir.join("crates/core/Cargo.toml"),
            "[package]\nname = \"core-lib\"\nversion = \"0.1.0\"\n",
        )
        .unwrap();
        std::fs::create_dir_all(dir.join("ui/src")).unwrap();
        std::fs::write(dir.join("ui/package.json"), r#"{"name": "ui-app"}"#).unwrap();

        let rs_src = r#"
            fn check(batch: &OrderBatch) -> bool {
                // ignore comment
                let ok = validate(batch);
                if !ok {
                    bail!("invalid");
                }
                ok
            }
        "#;
        let ts_src = r#"
            export function run(state: CartState): Date {
                const res = fetchState(state);
                return new Date(res);
            }
        "#;

        let inputs_a = vec![
            (Path::new("crates/core/src/check.rs"), "rust", rs_src),
            (Path::new("ui/src/run.ts"), "typescript", ts_src),
            (Path::new("README.md"), "markdown", "# hello\n"),
        ];
        let inputs_b = vec![
            (Path::new("README.md"), "markdown", "# hello\n"),
            (Path::new("ui/src/run.ts"), "typescript", ts_src),
            (Path::new("crates/core/src/check.rs"), "rust", rs_src),
        ];

        let cpg_a = LiteCpg::from_sources(&dir, inputs_a);
        let cpg_b = LiteCpg::from_sources(&dir, inputs_b);

        assert_eq!(
            serde_json::to_string(&cpg_a).unwrap(),
            serde_json::to_string(&cpg_b).unwrap()
        );
        assert_eq!(cpg_a.files.len(), 2);
        assert_eq!(cpg_a.functions.len(), 2);
        assert_eq!(cpg_a.diagnostics.len(), 1);
        assert_eq!(cpg_a.diagnostics[0].path, PathBuf::from("README.md"));

        let rs_fn = cpg_a.functions.iter().find(|f| f.name == "check").unwrap();
        assert_eq!(rs_fn.boundary.package, "core-lib");
        assert_eq!(rs_fn.boundary.module, "check");
        assert!(rs_fn.calls.iter().any(|c| c.callee == "validate"));
        assert!(rs_fn
            .calls
            .iter()
            .any(|c| c.callee == "bail!" && c.is_macro));
        assert!(rs_fn
            .type_refs
            .iter()
            .any(|t| t.name == "OrderBatch" && !t.is_primitive));

        let ts_fn = cpg_a.functions.iter().find(|f| f.name == "run").unwrap();
        assert_eq!(ts_fn.boundary.package, "ui-app");
        assert_eq!(ts_fn.boundary.module, "src");
        assert!(ts_fn.calls.iter().any(|c| c.callee == "Date" && c.is_new));
        assert!(ts_fn
            .type_refs
            .iter()
            .any(|t| t.name == "CartState" && !t.is_primitive));

        assert!(cpg_a
            .edges
            .iter()
            .any(|e| e.kind == LiteCpgEdgeKind::Contains));
        assert!(cpg_a
            .edges
            .iter()
            .any(|e| e.kind == LiteCpgEdgeKind::Calls && e.target == "sym:bail!"));
        assert!(cpg_a
            .edges
            .iter()
            .any(|e| e.kind == LiteCpgEdgeKind::UsesType && e.target == "type:OrderBatch"));

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn block_statement_sequences_excludes_comments_and_imports() {
        let src = r#"
            fn demo(x: i32) -> i32 {
                use std::cmp::max;
                // leading comment
                let a = x + 1;
                let b = max(a, 10);
                b
            }
        "#;
        let parsed = parse_source(src, "rust", None).unwrap();
        let scopes = function_scopes(&parsed.uast_root, src);
        let seqs = block_statement_sequences(scopes[0].node);
        assert_eq!(seqs.len(), 1);
        assert_eq!(seqs[0].len(), 3);
        assert!(seqs[0]
            .iter()
            .all(|s| !matches!(s.kind.as_str(), "Comment" | "ImportDecl")));
    }
}
