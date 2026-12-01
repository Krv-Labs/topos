//! Go → UAST mapper.

use std::collections::HashMap;

use tree_sitter::Node;

use super::mapper_common::{map_tree_sitter_to_uast, operator_attribute};
use super::models::{AttributeValue, UASTNode};

/// `go_statement`/`defer_statement` have no dedicated UAST control-flow
/// kind, so both map structurally (by node type, not callee identifier)
/// to plain expression statements -- consistent with how `panic(...)`
/// stays an ordinary CallExpr below.
pub fn map_node_kind(node: &Node) -> &'static str {
    let kind = node.kind();
    const NODE_KIND_TABLE: &[(&str, &str)] = &[
        // Declarations & imports
        ("function_declaration", "FunctionDecl"),
        ("method_declaration", "MethodDecl"),
        ("type_declaration", "TypeDecl"),
        ("const_declaration", "VarDecl"),
        ("var_declaration", "VarDecl"),
        ("short_var_declaration", "VarDecl"), // `x := expr`
        ("import_declaration", "ImportDecl"),
        // Blocks & control flow
        ("block", "BlockStmt"),
        ("if_statement", "IfStmt"),
        ("for_statement", "ForStmt"), // Go's single loop keyword covers all forms.
        ("expression_switch_statement", "MatchStmt"),
        ("type_switch_statement", "MatchStmt"),
        ("select_statement", "MatchStmt"), // channel-select: structurally a multi-way branch.
        ("expression_case", "CaseClause"),
        ("type_case", "CaseClause"),
        ("default_case", "CaseClause"),
        ("communication_case", "CaseClause"),
        ("return_statement", "ReturnStmt"),
        ("break_statement", "BreakStmt"),
        ("continue_statement", "ContinueStmt"),
        ("expression_statement", "ExprStmt"),
        ("go_statement", "ExprStmt"), // `go f()` goroutine launch
        ("defer_statement", "ExprStmt"),
        // Expressions
        ("assignment_statement", "AssignExpr"),
        ("inc_statement", "AssignExpr"), // `x++` / `x--`
        ("binary_expression", "BinaryExpr"),
        ("unary_expression", "UnaryExpr"),
        ("parenthesized_expression", "ParenExpr"),
        ("func_literal", "LambdaExpr"),
        ("call_expression", "CallExpr"), // covers `panic(...)` too.
        ("selector_expression", "MemberExpr"), // `x.y`, `pkg.Func`, method targets.
        ("index_expression", "MemberExpr"),
        ("slice_expression", "MemberExpr"),
        // Composite literals & fields
        ("composite_literal", "CompositeLiteral"),
        ("literal_value", "CompositeLiteral"),
        ("keyed_element", "FieldInit"),
        // Parameters & arguments
        ("parameter_list", "ParamList"),
        ("parameter_declaration", "Param"),
        ("variadic_parameter_declaration", "Param"),
        ("argument_list", "ArgList"),
        // Identifiers
        ("identifier", "Identifier"),
        ("field_identifier", "Identifier"),
        ("package_identifier", "Identifier"),
        // Types
        ("type_identifier", "TypeRef"),
        ("qualified_type", "TypeRef"),
        ("pointer_type", "TypeRef"),
        ("slice_type", "TypeRef"),
        ("array_type", "TypeRef"),
        ("map_type", "TypeRef"),
        ("channel_type", "TypeRef"),
        ("function_type", "TypeRef"),
        ("struct_type", "TypeRef"),
        ("interface_type", "TypeRef"),
        // Literals & trivia
        ("int_literal", "Literal"),
        ("float_literal", "Literal"),
        ("imaginary_literal", "Literal"),
        ("rune_literal", "Literal"),
        ("interpreted_string_literal", "Literal"),
        ("raw_string_literal", "Literal"),
        ("true", "Literal"),
        ("false", "Literal"),
        ("nil", "Literal"),
        ("comment", "Comment"),
        // File root
        ("source_file", "File"),
    ];
    NODE_KIND_TABLE
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or("Unknown", |(_, mapped)| mapped)
}

/// Classify a `type_declaration` as interface/struct via its `type_spec`
/// grandchild -- the discriminating grammar node lives one level below
/// the `TypeDecl`-mapped node itself (Go wraps every type declaration,
/// whether interface, struct, or alias, in the same outer
/// `type_declaration`). Aliases to primitives/other named types are
/// deliberately unclassified (no `typeKind`), excluding them from the
/// Abstractness ratio rather than miscounting them as concrete.
fn extract_type_attributes(node: &Node, _source: &[u8]) -> HashMap<String, AttributeValue> {
    if node.kind() != "type_declaration" {
        return HashMap::new();
    }
    let mut cursor = node.walk();
    for child in node.named_children(&mut cursor) {
        if child.kind() != "type_spec" {
            continue;
        }
        let mut inner_cursor = child.walk();
        for grandchild in child.named_children(&mut inner_cursor) {
            let kind = match grandchild.kind() {
                "interface_type" => Some("interface"),
                "struct_type" => Some("struct"),
                _ => None,
            };
            if let Some(kind) = kind {
                return HashMap::from([(
                    "typeKind".to_string(),
                    AttributeValue::Str(kind.to_string()),
                )]);
            }
        }
    }
    HashMap::new()
}

fn extract_attributes(node: &Node, source: &[u8]) -> HashMap<String, AttributeValue> {
    let mut attrs = extract_type_attributes(node, source);
    attrs.extend(operator_attribute(node, source));
    attrs
}

pub fn map_go_tree_to_uast(root: Node, source: &[u8], file: Option<&str>) -> UASTNode {
    map_tree_sitter_to_uast(
        root,
        "go",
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
    use crate::graphs::ast::dispatch::parse_source;

    #[test]
    fn maps_go_structural_kinds_and_operator_attributes() {
        let source = r#"
package demo
import "fmt"
// helper
func compute(a int, b int) []int {
    sum := a + b
    diff := a - b
    fnVal := func(x int) int { return x * 2 }
    switch sum {
    case 0:
        return []int{diff}
    default:
        fmt.Println(fnVal(sum))
        return []int{sum, diff}
    }
}
"#;
        let parsed = parse_source(source, "go", None).unwrap();
        fn walk<'a>(node: &'a UASTNode, out: &mut Vec<&'a UASTNode>) {
            out.push(node);
            for child in &node.children {
                walk(child, out);
            }
        }
        let mut all = Vec::new();
        walk(&parsed.uast_root, &mut all);

        assert!(all.iter().any(|n| n.kind == "ImportDecl"));
        assert!(all.iter().any(|n| n.kind == "BlockStmt"));
        assert!(all.iter().any(|n| n.kind == "CaseClause"));
        assert!(all.iter().any(|n| n.kind == "LambdaExpr"));
        assert!(all.iter().any(|n| n.kind == "Param"));
        assert!(all.iter().any(|n| n.kind == "TypeRef"));
        assert!(all.iter().any(|n| n.kind == "CompositeLiteral"));
        assert!(all.iter().any(|n| n.kind == "Comment"));

        let ops: Vec<&str> = all
            .iter()
            .filter_map(|n| match n.attributes.get("operator") {
                Some(AttributeValue::Str(s)) => Some(s.as_str()),
                _ => None,
            })
            .collect();
        assert!(ops.contains(&"+"), "missing `+` in {ops:?}");
        assert!(ops.contains(&"-"), "missing `-` in {ops:?}");
        assert!(ops.contains(&"*"), "missing `*` in {ops:?}");
    }
}
