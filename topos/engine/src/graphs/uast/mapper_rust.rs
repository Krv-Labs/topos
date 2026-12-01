//! Rust → UAST mapper.

use std::collections::{HashMap, HashSet};

use tree_sitter::Node;

use super::mapper_common::{map_tree_sitter_to_uast, operator_attribute, TestNodeFilter};
use super::models::{AttributeValue, UASTNode};

/// Classify a `#[cfg(...)]` `token_tree` for `test` predicates:
/// - `Some("cfg")` when `test` is required (bare `test` or inside `all(...)`, not negated by `not(...)`).
/// - `Some("cfg_any")` when `test` appears inside an `any(...)` disjunction (e.g. `any(test, feature = "...")`).
/// - `None` otherwise (e.g. `not(test)`, `all(not(test), unix)`, `unix`, `feature = "test"`).
fn cfg_token_tree_test_kind(tree: &Node, source: &[u8]) -> Option<&'static str> {
    let mut stack = vec![(*tree, false)];
    let mut saw_any = false;
    while let Some((current, in_any)) = stack.pop() {
        let mut cursor = current.walk();
        let tokens: Vec<Node> = current
            .named_children(&mut cursor)
            .filter(|n| !matches!(n.kind(), "line_comment" | "block_comment"))
            .collect();
        let mut i = 0;
        while i < tokens.len() {
            let tok = tokens[i];
            if tok.kind() == "identifier" {
                let text = tok.utf8_text(source).unwrap_or("");
                let next_is_group = tokens.get(i + 1).is_some_and(|n| n.kind() == "token_tree");
                match text {
                    "not" if next_is_group => {
                        // Skip the negated predicate group entirely.
                        i += 2;
                        continue;
                    }
                    "all" if next_is_group => {
                        stack.push((tokens[i + 1], in_any));
                        i += 2;
                        continue;
                    }
                    "any" if next_is_group => {
                        stack.push((tokens[i + 1], true));
                        i += 2;
                        continue;
                    }
                    "test" if !next_is_group => {
                        if !in_any {
                            return Some("cfg");
                        }
                        saw_any = true;
                    }
                    _ => {}
                }
            } else if tok.kind() == "token_tree" {
                stack.push((tok, in_any));
            }
            i += 1;
        }
    }
    saw_any.then_some("cfg_any")
}

/// Classify the attribute syntax, never text inside strings or comments.
fn test_attribute(node: &Node, source: &[u8]) -> Option<&'static str> {
    if node.kind() != "attribute_item" {
        return None;
    }
    let mut cursor = node.walk();
    let attribute = node
        .named_children(&mut cursor)
        .find(|n| n.kind() == "attribute")?;
    let mut cursor = attribute.walk();
    let mut parts = attribute
        .named_children(&mut cursor)
        .filter(|n| !matches!(n.kind(), "line_comment" | "block_comment"));
    let path = parts.next()?;
    match path.kind() {
        "identifier" if path.utf8_text(source).ok()? == "cfg" => {
            let arguments = parts.next()?;
            if arguments.kind() != "token_tree" {
                return None;
            }
            cfg_token_tree_test_kind(&arguments, source)
        }
        "identifier" | "scoped_identifier" => {
            let name = if path.kind() == "identifier" {
                path
            } else {
                path.child_by_field_name("name")?
            };
            (name.utf8_text(source).ok()? == "test").then_some("test")
        }
        _ => None,
    }
}

/// Rust's [`TestNodeFilter`]: drop `#[cfg(...test...)]`, `#[test]`, and
/// `#[*::test]`-annotated items.
///
/// Tree-sitter-rust represents an attribute as a *preceding sibling* of
/// the item it annotates (both children of the same parent), not as a
/// descendant of that item — so this is a single forward scan over
/// `siblings`, not a per-node lookup: the test attribute itself is
/// dropped, and so is the item immediately following it (skipping over
/// any intervening non-test attributes and comments).
pub struct CfgTestFilter;

impl TestNodeFilter for CfgTestFilter {
    fn drop_set(&self, named_siblings: &[Node], source: &[u8]) -> HashSet<usize> {
        let mut dropped = HashSet::new();
        let mut pending_test_attr = false;
        for sibling in named_siblings {
            if sibling.kind() == "attribute_item" {
                if test_attribute(sibling, source).is_some() {
                    pending_test_attr = true;
                    dropped.insert(sibling.id());
                }
                continue;
            }
            if matches!(sibling.kind(), "line_comment" | "block_comment") {
                continue;
            }
            if pending_test_attr {
                pending_test_attr = false;
                dropped.insert(sibling.id());
            }
        }
        dropped
    }
}

pub fn map_node_kind(node: &Node) -> &'static str {
    let kind = node.kind();
    const NODE_KIND_TABLE: &[(&str, &str)] = &[
        // Declarations
        ("struct_item", "TypeDecl"),
        ("enum_item", "TypeDecl"),
        ("impl_item", "TypeDecl"),
        ("trait_item", "TypeDecl"),
        ("type_item", "TypeDecl"),
        ("union_item", "TypeDecl"),
        ("function_item", "FunctionDecl"),
        ("function_signature_item", "FunctionDecl"),
        ("let_declaration", "VarDecl"),
        ("const_item", "VarDecl"),
        ("static_item", "VarDecl"),
        ("use_declaration", "ImportDecl"),
        // Blocks & control flow
        ("block", "BlockStmt"),
        ("unsafe_block", "BlockStmt"),
        ("async_block", "BlockStmt"),
        ("match_block", "BlockStmt"),
        ("if_expression", "IfStmt"),
        ("for_expression", "ForStmt"),
        ("while_expression", "WhileStmt"),
        ("loop_expression", "WhileStmt"),
        ("match_expression", "MatchStmt"),
        ("match_arm", "CaseClause"),
        ("return_expression", "ReturnStmt"),
        ("break_expression", "BreakStmt"),
        ("continue_expression", "ContinueStmt"),
        ("expression_statement", "ExprStmt"),
        // Expressions
        ("assignment_expression", "AssignExpr"),
        ("compound_assignment_expr", "AssignExpr"),
        ("binary_expression", "BinaryExpr"),
        ("let_chain", "BinaryExpr"),
        ("unary_expression", "UnaryExpr"),
        ("reference_expression", "UnaryExpr"),
        ("dereference_expression", "UnaryExpr"),
        ("try_expression", "UnaryExpr"),
        ("await_expression", "UnaryExpr"),
        ("type_cast_expression", "CastExpr"),
        ("parenthesized_expression", "ParenExpr"),
        ("closure_expression", "LambdaExpr"),
        ("call_expression", "CallExpr"),
        ("macro_invocation", "CallExpr"),
        ("tuple_struct_expression", "CallExpr"),
        ("field_expression", "MemberExpr"),
        ("index_expression", "MemberExpr"),
        // Composite literals & initializers
        ("struct_expression", "CompositeLiteral"),
        ("array_expression", "CompositeLiteral"),
        ("tuple_expression", "CompositeLiteral"),
        ("range_expression", "CompositeLiteral"),
        ("field_initializer_list", "FieldInitList"),
        ("field_initializer", "FieldInit"),
        ("shorthand_field_initializer", "FieldInit"),
        // Parameters & arguments
        ("parameters", "ParamList"),
        ("closure_parameters", "ParamList"),
        ("parameter", "Param"),
        ("self_parameter", "Param"),
        ("variadic_parameter", "Param"),
        ("arguments", "ArgList"),
        ("token_tree", "ArgList"),
        // Identifiers
        ("identifier", "Identifier"),
        ("field_identifier", "Identifier"),
        ("shorthand_field_identifier", "Identifier"),
        ("scoped_identifier", "Identifier"),
        ("generic_function", "Identifier"),
        ("self", "Identifier"),
        ("super", "Identifier"),
        ("crate", "Identifier"),
        ("metavariable", "Identifier"),
        // Patterns
        ("tuple_pattern", "Pattern"),
        ("tuple_struct_pattern", "Pattern"),
        ("struct_pattern", "Pattern"),
        ("slice_pattern", "Pattern"),
        ("field_pattern", "Pattern"),
        ("or_pattern", "Pattern"),
        ("wildcard_pattern", "Pattern"),
        ("captured_pattern", "Pattern"),
        ("remaining_field_pattern", "Pattern"),
        ("mut_pattern", "Pattern"),
        ("ref_pattern", "Pattern"),
        ("reference_pattern", "Pattern"),
        ("range_pattern", "Pattern"),
        ("match_pattern", "Pattern"),
        ("let_condition", "Pattern"),
        // Types
        ("type_identifier", "TypeRef"),
        ("scoped_type_identifier", "TypeRef"),
        ("primitive_type", "TypeRef"),
        ("generic_type", "TypeRef"),
        ("reference_type", "TypeRef"),
        ("array_type", "TypeRef"),
        ("tuple_type", "TypeRef"),
        ("function_type", "TypeRef"),
        ("bounded_type", "TypeRef"),
        ("dynamic_type", "TypeRef"),
        ("pointer_type", "TypeRef"),
        ("unit_type", "TypeRef"),
        ("never_type", "TypeRef"),
        ("abstract_type", "TypeRef"),
        // Literals & trivia
        ("unit_expression", "Literal"),
        ("line_comment", "Comment"),
        ("block_comment", "Comment"),
        // File root
        ("source_file", "File"),
    ];
    if let Some((_, mapped)) = NODE_KIND_TABLE.iter().find(|(k, _)| *k == kind) {
        return mapped;
    }
    if kind.ends_with("literal") || matches!(kind, "string" | "integer" | "float") {
        return "Literal";
    }
    "Unknown"
}

/// Martin Abstractness classification for `TypeDecl` nodes. `impl_item`
/// is intentionally absent: it implements an existing type rather than
/// declaring a new one, so it must not be double-counted in the
/// abstract/concrete ratio.
fn type_kind(kind: &str) -> Option<&'static str> {
    match kind {
        "trait_item" => Some("trait"),
        "struct_item" => Some("struct"),
        "enum_item" => Some("enum"),
        _ => None,
    }
}

fn extract_type_attributes(node: &Node, _source: &[u8]) -> HashMap<String, AttributeValue> {
    match type_kind(node.kind()) {
        Some(kind) => HashMap::from([(
            "typeKind".to_string(),
            AttributeValue::Str(kind.to_string()),
        )]),
        None => HashMap::new(),
    }
}

fn extract_block_attributes(node: &Node) -> HashMap<String, AttributeValue> {
    match node.kind() {
        "unsafe_block" => HashMap::from([(
            "blockKind".to_string(),
            AttributeValue::Str("unsafe".to_string()),
        )]),
        "async_block" => HashMap::from([(
            "blockKind".to_string(),
            AttributeValue::Str("async".to_string()),
        )]),
        _ => HashMap::new(),
    }
}

fn extract_attributes(node: &Node, source: &[u8]) -> HashMap<String, AttributeValue> {
    let mut attrs = extract_type_attributes(node, source);
    attrs.extend(extract_block_attributes(node));
    attrs.extend(operator_attribute(node, source));
    if let Some(kind @ ("cfg" | "test")) = test_attribute(node, source) {
        attrs.insert(
            "rustTestAttribute".to_string(),
            AttributeValue::Str(kind.to_string()),
        );
    }
    attrs
}

pub fn map_rust_tree_to_uast(root: Node, source: &[u8], file: Option<&str>) -> UASTNode {
    map_tree_sitter_to_uast(
        root,
        "rust",
        map_node_kind,
        source,
        file,
        Some(&CfgTestFilter),
        Some(&extract_attributes),
    )
}

/// Like [`map_rust_tree_to_uast`] but keeps `#[cfg(test)]` items, so
/// structural coverage can count inline tests instead of discarding them.
pub fn map_rust_tree_to_uast_with_tests(root: Node, source: &[u8], file: Option<&str>) -> UASTNode {
    map_tree_sitter_to_uast(
        root,
        "rust",
        map_node_kind,
        source,
        file,
        None,
        Some(&extract_attributes),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use tree_sitter::Parser;

    fn parse(source: &str) -> tree_sitter::Tree {
        let mut parser = Parser::new();
        parser
            .set_language(&tree_sitter_rust::LANGUAGE.into())
            .unwrap();
        parser.parse(source, None).unwrap()
    }

    fn collect_kinds(node: &UASTNode, out: &mut HashSet<String>) {
        out.insert(node.native.node_kind.clone());
        for child in &node.children {
            collect_kinds(child, out);
        }
    }

    #[test]
    fn drops_cfg_test_module() {
        let source = "fn add(a: i32, b: i32) -> i32 { a + b }\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn it_adds() {}\n}\n";
        let tree = parse(source);
        let uast = map_rust_tree_to_uast(tree.root_node(), source.as_bytes(), None);
        let mut kinds = HashSet::new();
        collect_kinds(&uast, &mut kinds);
        assert!(!kinds.contains("mod_item"));
        assert!(kinds.contains("function_item"));
    }

    #[test]
    fn cfg_test_filter_uses_syntax_and_skips_comments() {
        let source = r#"
            #[doc = "cfg(test)"]
            fn production() {}
            #[ /* leading */ cfg /* between */ ( /* condition */ test )]
            // explanation
            #[allow(dead_code)]
            mod tests { fn checks() {} }
        "#;
        let tree = parse(source);
        let uast = map_rust_tree_to_uast(tree.root_node(), source.as_bytes(), None);
        let declarations =
            crate::functors::profunctors::uast::structural_test_coverage::extract_declarations(
                &uast,
            );
        assert_eq!(declarations.len(), 1);
        assert_eq!(declarations[0].span.start_line, 3);
    }

    #[test]
    fn keeps_non_test_attributes() {
        let source = "#[derive(Debug)]\nstruct Point { x: i32, y: i32 }\n";
        let tree = parse(source);
        let uast = map_rust_tree_to_uast(tree.root_node(), source.as_bytes(), None);
        let mut kinds = HashSet::new();
        collect_kinds(&uast, &mut kinds);
        assert!(kinds.contains("struct_item"));
    }

    #[test]
    fn cfg_test_filter_handles_compound_cfg_and_test_attributes() {
        let source = r#"
            fn prod_plain() {}
            #[cfg(not(test))]
            fn prod_not_test() {}
            #[cfg(all(not(test), unix))]
            fn prod_all_not_test() {}
            #[cfg(unix)]
            fn prod_unix() {}
            #[cfg(feature = "test")]
            fn prod_feature_test() {}
            #[cfg(test)]
            fn dropped_cfg_test() {}
            #[cfg(all(test, unix))]
            fn dropped_all_test_unix() {}
            #[cfg(all(unix, test))]
            fn dropped_all_unix_test() {}
            #[cfg(any(test, feature = "test-utils"))]
            fn dropped_any_test() {}
            #[test]
            fn dropped_unit_test() {}
            #[tokio::test]
            async fn dropped_tokio_test() {}
        "#;
        let tree = parse(source);
        let filtered = map_rust_tree_to_uast(tree.root_node(), source.as_bytes(), None);
        let unfiltered =
            map_rust_tree_to_uast_with_tests(tree.root_node(), source.as_bytes(), None);
        let filtered_names: Vec<String> =
            crate::functors::profunctors::uast::ledger::snapshot_functions(
                &filtered, source, "t.rs",
            )
            .into_iter()
            .map(|s| s.name)
            .collect();
        let unfiltered_names: Vec<String> =
            crate::functors::profunctors::uast::ledger::snapshot_functions(
                &unfiltered,
                source,
                "t.rs",
            )
            .into_iter()
            .map(|s| s.name)
            .collect();
        assert_eq!(
            filtered_names,
            vec![
                "prod_plain",
                "prod_not_test",
                "prod_all_not_test",
                "prod_unix",
                "prod_feature_test",
            ]
        );
        assert_eq!(unfiltered_names.len(), 11);
    }

    #[test]
    fn maps_rust_structural_kinds_and_operator_attributes() {
        let source = r#"
            use std::collections::HashMap;
            const LIMIT: usize = 10;
            fn demo(x: i32, arr: &[i32]) -> i32 {
                // comment
                let mut sum = x + 1;
                let diff = x - 1;
                sum += diff;
                let f = |v: i32| v * 2;
                let n = unsafe { arr[0] };
                println!("{}", f(n));
                match sum {
                    0 => 0,
                    _ => sum,
                }
            }
        "#;
        let tree = parse(source);
        let uast = map_rust_tree_to_uast(tree.root_node(), source.as_bytes(), None);

        fn walk<'a>(node: &'a UASTNode, out: &mut Vec<&'a UASTNode>) {
            out.push(node);
            for child in &node.children {
                walk(child, out);
            }
        }
        let mut all = Vec::new();
        walk(&uast, &mut all);

        let has_kind = |uast_kind: &str, native_kind: &str| {
            all.iter()
                .any(|n| n.kind == uast_kind && n.native.node_kind == native_kind)
        };
        assert!(has_kind("ImportDecl", "use_declaration"));
        assert!(has_kind("VarDecl", "const_item"));
        assert!(has_kind("BlockStmt", "block"));
        assert!(has_kind("BlockStmt", "unsafe_block"));
        assert!(has_kind("LambdaExpr", "closure_expression"));
        assert!(has_kind("AssignExpr", "compound_assignment_expr"));
        assert!(has_kind("MemberExpr", "index_expression"));
        assert!(has_kind("CallExpr", "macro_invocation"));
        assert!(has_kind("CaseClause", "match_arm"));
        assert!(has_kind("Param", "parameter"));
        assert!(has_kind("TypeRef", "primitive_type"));
        assert!(has_kind("Comment", "line_comment"));

        let unsafe_block = all
            .iter()
            .find(|n| n.native.node_kind == "unsafe_block")
            .unwrap();
        assert_eq!(
            unsafe_block.attributes.get("blockKind"),
            Some(&AttributeValue::Str("unsafe".to_string()))
        );

        let ops: Vec<&str> = all
            .iter()
            .filter_map(|n| match n.attributes.get("operator") {
                Some(AttributeValue::Str(s)) => Some(s.as_str()),
                _ => None,
            })
            .collect();
        assert!(ops.contains(&"+"), "missing `+` operator in {ops:?}");
        assert!(ops.contains(&"-"), "missing `-` operator in {ops:?}");
        assert!(ops.contains(&"+="), "missing `+=` operator in {ops:?}");
        assert!(ops.contains(&"*"), "missing `*` operator in {ops:?}");
    }
}
