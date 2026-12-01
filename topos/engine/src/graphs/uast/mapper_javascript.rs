//! JavaScript → UAST mapper.

use std::collections::HashMap;

use tree_sitter::Node;

use super::mapper_common::{map_tree_sitter_to_uast, operator_attribute};
use super::models::{AttributeValue, UASTNode};

pub fn map_node_kind(node: &Node) -> &'static str {
    let kind = node.kind();
    const NODE_KIND_TABLE: &[(&str, &str)] = &[
        // Declarations
        ("function_declaration", "FunctionDecl"),
        ("generator_function_declaration", "FunctionDecl"),
        ("function", "FunctionDecl"),
        ("function_expression", "FunctionDecl"),
        ("generator_function", "FunctionDecl"),
        ("arrow_function", "FunctionDecl"),
        ("class_declaration", "TypeDecl"),
        ("class", "TypeDecl"),
        ("method_definition", "MethodDecl"),
        ("lexical_declaration", "VarDecl"),
        ("variable_declaration", "VarDecl"),
        ("variable_declarator", "VarDeclarator"),
        ("import_statement", "ImportDecl"),
        ("export_statement", "ExportDecl"),
        // Blocks & control flow
        ("statement_block", "BlockStmt"),
        ("switch_body", "BlockStmt"),
        ("if_statement", "IfStmt"),
        ("for_statement", "ForStmt"),
        ("for_in_statement", "ForStmt"),
        ("while_statement", "WhileStmt"),
        ("do_statement", "WhileStmt"),
        ("switch_statement", "MatchStmt"),
        ("switch_case", "CaseClause"),
        ("switch_default", "CaseClause"),
        ("return_statement", "ReturnStmt"),
        ("break_statement", "BreakStmt"),
        ("continue_statement", "ContinueStmt"),
        ("throw_statement", "ThrowStmt"),
        ("try_statement", "TryStmt"),
        ("catch_clause", "CatchClause"),
        ("finally_clause", "FinallyClause"),
        ("expression_statement", "ExprStmt"),
        ("yield_expression", "YieldExpr"),
        // Expressions
        ("assignment_expression", "AssignExpr"),
        ("augmented_assignment_expression", "AssignExpr"),
        ("update_expression", "AssignExpr"),
        ("binary_expression", "BinaryExpr"),
        ("ternary_expression", "ConditionalExpr"),
        ("unary_expression", "UnaryExpr"),
        ("await_expression", "UnaryExpr"),
        ("spread_element", "UnaryExpr"),
        ("parenthesized_expression", "ParenExpr"),
        ("call_expression", "CallExpr"),
        ("new_expression", "CallExpr"),
        ("member_expression", "MemberExpr"),
        ("subscript_expression", "MemberExpr"),
        // Composite literals & JSX
        ("object", "CompositeLiteral"),
        ("array", "CompositeLiteral"),
        ("pair", "FieldInit"),
        ("jsx_element", "JsxExpr"),
        ("jsx_self_closing_element", "JsxExpr"),
        ("jsx_attribute", "FieldInit"),
        // Parameters & arguments
        ("formal_parameters", "ParamList"),
        ("arguments", "ArgList"),
        // Identifiers
        ("identifier", "Identifier"),
        ("property_identifier", "Identifier"),
        ("private_property_identifier", "Identifier"),
        ("shorthand_property_identifier", "Identifier"),
        ("shorthand_property_identifier_pattern", "Identifier"),
        ("this", "Identifier"),
        ("super", "Identifier"),
        ("nested_identifier", "Identifier"),
        // Patterns
        ("object_pattern", "Pattern"),
        ("array_pattern", "Pattern"),
        ("rest_pattern", "Pattern"),
        ("pair_pattern", "Pattern"),
        ("assignment_pattern", "Pattern"),
        ("object_assignment_pattern", "Pattern"),
        // Literals & trivia
        ("number", "Literal"),
        ("true", "Literal"),
        ("false", "Literal"),
        ("null", "Literal"),
        ("undefined", "Literal"),
        ("template_string", "Literal"),
        ("regex", "Literal"),
        ("jsx_text", "Literal"),
        ("comment", "Comment"),
        // File root
        ("program", "File"),
    ];
    if let Some((_, mapped)) = NODE_KIND_TABLE.iter().find(|(k, _)| *k == kind) {
        return mapped;
    }
    if kind.ends_with("literal") || matches!(kind, "string" | "integer" | "float") {
        return "Literal";
    }
    "Unknown"
}

/// Shared JS/TS attribute extraction: operator tokens and `isNew` on `new_expression`.
pub(super) fn extract_js_attributes(node: &Node, source: &[u8]) -> HashMap<String, AttributeValue> {
    let mut attrs = operator_attribute(node, source);
    if node.kind() == "new_expression" {
        attrs.insert("isNew".to_string(), AttributeValue::Bool(true));
    }
    attrs
}

pub fn map_javascript_tree_to_uast(root: Node, source: &[u8], file: Option<&str>) -> UASTNode {
    map_tree_sitter_to_uast(
        root,
        "javascript",
        map_node_kind,
        source,
        file,
        None,
        Some(&extract_js_attributes),
    )
}

#[cfg(test)]
mod tests {
    use super::super::models::AttributeValue;
    use super::*;
    use tree_sitter::Parser;

    fn parse(source: &str) -> tree_sitter::Tree {
        let mut parser = Parser::new();
        parser
            .set_language(&tree_sitter_javascript::LANGUAGE.into())
            .unwrap();
        parser.parse(source, None).unwrap()
    }

    fn collect_binary_operators(node: &UASTNode, out: &mut Vec<String>) {
        if node.kind == "BinaryExpr" {
            if let Some(AttributeValue::Str(op)) = node.attributes.get("operator") {
                out.push(op.clone());
            }
        }
        for child in &node.children {
            collect_binary_operators(child, out);
        }
    }

    #[test]
    fn records_logical_operators_on_binary_expr() {
        let source = "function f(a, b, c) { return a && b && c; }\n";
        let tree = parse(source);
        let uast = map_javascript_tree_to_uast(tree.root_node(), source.as_bytes(), None);
        let mut ops = Vec::new();
        collect_binary_operators(&uast, &mut ops);
        assert_eq!(ops, vec!["&&", "&&"]);
    }

    #[test]
    fn maps_subscript_expression_to_member_expr() {
        let source = "function requiredFunction(obj, key) { return obj[key]; }\n";
        let tree = parse(source);
        let uast = map_javascript_tree_to_uast(tree.root_node(), source.as_bytes(), None);
        fn find_member_expr(node: &UASTNode) -> bool {
            if node.kind == "MemberExpr" && node.native.node_kind == "subscript_expression" {
                return true;
            }
            node.children.iter().any(find_member_expr)
        }
        assert!(
            find_member_expr(&uast),
            "subscript_expression was not mapped to MemberExpr"
        );
    }

    #[test]
    fn maps_js_assignments_operators_loops_and_new_expr() {
        let source = r#"
            function demo(items) {
                // note
                let total = 0;
                for (const item of items) {
                    total += item + 1;
                    total -= 1;
                }
                do { total++; } while (total < 10);
                const d = new Date();
                switch (total) {
                    case 0: return null;
                    default: return { total, d };
                }
            }
        "#;
        let tree = parse(source);
        let uast = map_javascript_tree_to_uast(tree.root_node(), source.as_bytes(), None);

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
        assert!(has_kind("BlockStmt", "statement_block"));
        assert!(has_kind("ForStmt", "for_in_statement"));
        assert!(has_kind("WhileStmt", "do_statement"));
        assert!(has_kind("AssignExpr", "augmented_assignment_expression"));
        assert!(has_kind("AssignExpr", "update_expression"));
        assert!(has_kind("CallExpr", "new_expression"));
        assert!(has_kind("CaseClause", "switch_case"));
        assert!(has_kind("CaseClause", "switch_default"));
        assert!(has_kind("CompositeLiteral", "object"));
        assert!(has_kind("Literal", "number"));
        assert!(has_kind("Literal", "null"));
        assert!(has_kind("Comment", "comment"));

        let new_node = all
            .iter()
            .find(|n| n.native.node_kind == "new_expression")
            .unwrap();
        assert_eq!(
            new_node.attributes.get("isNew"),
            Some(&AttributeValue::Bool(true))
        );

        let ops: Vec<&str> = all
            .iter()
            .filter_map(|n| match n.attributes.get("operator") {
                Some(AttributeValue::Str(s)) => Some(s.as_str()),
                _ => None,
            })
            .collect();
        assert!(ops.contains(&"+"), "missing `+` in {ops:?}");
        assert!(ops.contains(&"+="), "missing `+=` in {ops:?}");
        assert!(ops.contains(&"-="), "missing `-=` in {ops:?}");
        assert!(ops.contains(&"++"), "missing `++` in {ops:?}");
        assert!(ops.contains(&"<"), "missing `<` in {ops:?}");
    }
}
