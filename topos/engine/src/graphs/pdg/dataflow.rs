//! Stack-safe identifier definition/use discovery for PDG data edges.

use std::collections::HashSet;

use crate::graphs::uast::models::{AttributeValue, UASTNode};

/// Mode for walking a UAST subtree during def/use discovery.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum WalkMode {
    /// Identifiers are read (uses).
    Use,
    /// Identifiers are written (defs).
    Def,
    /// Identifiers are both read and written (e.g. LHS of `x += y` or `x++`).
    DefAndUse,
}

/// Return `(defs, uses)` — variable names defined / used by `stmt`.
pub(super) fn defs_and_uses(stmt: &UASTNode, source: &str) -> (HashSet<String>, HashSet<String>) {
    let mut defs = HashSet::new();
    let mut uses = HashSet::new();
    let mut stack = vec![(stmt, WalkMode::Use)];

    while let Some((node, mode)) = stack.pop() {
        if is_type_node(node) || node.kind == "Comment" {
            continue;
        }
        match node.kind.as_str() {
            "AssignExpr" => push_assign_expr(node, source, &mut stack),
            "VarDecl" => push_var_decl(node, &mut stack),
            "VarDeclarator" => push_var_declarator(node, &mut stack),
            "ForStmt" => push_for_stmt(node, &mut stack),
            "CatchClause" => push_catch_clause(node, &mut stack),
            "TryStmt" => push_try_stmt(node, &mut stack),
            "IfStmt" | "WhileStmt" | "MatchStmt" => push_control_header(node, &mut stack),
            "MemberExpr" => push_member_expr(node, mode, &mut stack),
            "Pattern" => push_pattern(node, mode, &mut stack),
            "Identifier" => record_identifier(node, mode, source, &mut defs, &mut uses),
            "FieldInit" => push_field_init(node, mode, &mut stack),
            _ => push_native_fallback(node, mode, &mut stack),
        }
    }

    (defs, uses)
}

/// `P { a: x }` / `{ total: x }` / `<C prop={x} />`: the key names a field, not a
/// local, so only the value is walked. Shorthand `P { a }` / `{ a }` keeps its
/// single identifier, which is a real use.
fn push_field_init<'a>(
    node: &'a UASTNode,
    mode: WalkMode,
    stack: &mut Vec<(&'a UASTNode, WalkMode)>,
) {
    let skip_key = node.children.len() >= 2
        && matches!(
            node.children[0].native.node_kind.as_str(),
            "field_identifier" | "property_identifier" | "private_property_identifier"
        );
    let start = usize::from(skip_key);
    stack.extend(node.children[start..].iter().rev().map(|c| (c, mode)));
}

/// Extract bound parameter variable names from a single parameter UAST node
/// (skipping type annotations and default-value expressions).
pub(super) fn extract_param_defs(param: &UASTNode, source: &str) -> HashSet<String> {
    let mut defs = HashSet::new();
    let mut unused_uses = HashSet::new();
    let mut stack: Vec<(&UASTNode, WalkMode)> = Vec::new();

    push_param_node(param, &mut stack);

    while let Some((node, mode)) = stack.pop() {
        if is_type_node(node) || node.kind == "Comment" {
            continue;
        }
        match node.kind.as_str() {
            "Identifier" => record_identifier(node, mode, source, &mut defs, &mut unused_uses),
            "Pattern" => push_pattern(node, mode, &mut stack),
            _ => {
                let native = node.native.node_kind.as_str();
                if matches!(
                    native,
                    "default_parameter" | "typed_default_parameter" | "typed_parameter"
                ) {
                    if let Some(first) = node.children.iter().find(|c| !is_type_node(c)) {
                        stack.push((first, WalkMode::Def));
                    }
                } else if native == "optional_parameter_declaration" {
                    // C++ `int x = 0`: take declarator child before default value.
                    if let Some(decl) = node.children.iter().find(|c| !is_type_node(c)) {
                        stack.push((decl, WalkMode::Def));
                    }
                } else if matches!(
                    native,
                    "pointer_declarator"
                        | "reference_declarator"
                        | "array_declarator"
                        | "parenthesized_declarator"
                        | "list_splat_pattern"
                        | "dictionary_splat_pattern"
                ) {
                    stack.extend(node.children.iter().rev().map(|c| (c, mode)));
                } else if mode == WalkMode::Def {
                    stack.extend(node.children.iter().rev().map(|c| (c, WalkMode::Def)));
                }
            }
        }
    }

    defs
}

fn push_param_node<'a>(param: &'a UASTNode, stack: &mut Vec<(&'a UASTNode, WalkMode)>) {
    let native = param.native.node_kind.as_str();
    match native {
        "self_parameter" => {
            // Rust `self` / `&self` / `&mut self` — find the `self` Identifier child.
            if let Some(self_id) = param
                .children
                .iter()
                .find(|c| c.kind == "Identifier" || c.native.node_kind == "self")
            {
                stack.push((self_id, WalkMode::Def));
            }
        }
        "parameter" | "required_parameter" | "optional_parameter" => {
            // Rust `x: T` or TS `x?: T = default`: first non-type child is the binding pattern.
            if let Some(binding) = param
                .children
                .iter()
                .find(|c| !is_type_node(c) && c.kind != "Comment")
            {
                stack.push((binding, WalkMode::Def));
            }
        }
        "parameter_declaration" | "variadic_parameter_declaration" => {
            // Go `a, b int` (multiple leading identifiers before type) or C++ `const int* p`.
            for child in param.children.iter().rev() {
                if !is_type_node(child) && child.kind != "Comment" {
                    stack.push((child, WalkMode::Def));
                }
            }
        }
        _ => {
            stack.push((param, WalkMode::Def));
        }
    }
}

fn push_assign_expr<'a>(
    node: &'a UASTNode,
    source: &str,
    stack: &mut Vec<(&'a UASTNode, WalkMode)>,
) {
    let native = node.native.node_kind.as_str();
    if matches!(native, "update_expression" | "inc_statement") {
        // `x++`, `++x`, `x--`: single operand is both read and written.
        for child in node.children.iter().rev() {
            stack.push((child, WalkMode::DefAndUse));
        }
        return;
    }

    let compound = is_compound_assignment(node, source);
    let lhs_mode = if compound {
        WalkMode::DefAndUse
    } else {
        WalkMode::Def
    };

    let mut children = node.children.iter();
    if let Some(lhs) = children.next() {
        stack.extend(children.rev().map(|rhs| (rhs, WalkMode::Use)));
        stack.push((lhs, lhs_mode));
    }
}

fn is_compound_assignment(node: &UASTNode, source: &str) -> bool {
    let native = node.native.node_kind.as_str();
    if matches!(
        native,
        "compound_assignment_expr"
            | "augmented_assignment_expression"
            | "augmented_assignment"
            | "update_expression"
            | "inc_statement"
    ) {
        return true;
    }
    if let Some(AttributeValue::Str(op)) = node.attributes.get("operator") {
        return !op.is_empty() && op != "=";
    }
    // Go `assignment_statement` and C++ `assignment_expression` use the same
    // native kind for both `=` and `+=`/`-=`/...: check the source slice between
    // LHS and RHS when source is available.
    if matches!(native, "assignment_statement" | "assignment_expression")
        && node.children.len() >= 2
        && !source.is_empty()
    {
        let lhs_end = node.children[0].span.end_byte;
        let rhs_start = node.children[1].span.start_byte;
        if lhs_end <= rhs_start && rhs_start <= source.len() {
            let between = source[lhs_end..rhs_start].trim();
            return !between.is_empty() && between != "=";
        }
    }
    false
}

fn push_var_decl<'a>(node: &'a UASTNode, stack: &mut Vec<(&'a UASTNode, WalkMode)>) {
    let native = node.native.node_kind.as_str();
    match native {
        // JS/TS `let x = 1, y = 2;` -> children are `VarDeclarator`s.
        "lexical_declaration" | "variable_declaration" => {
            stack.extend(node.children.iter().rev().map(|c| (c, WalkMode::Use)));
        }
        // Go `x := a + 1` or `a, b := f()` -> [lhs expression_list, rhs expression_list].
        "short_var_declaration" => {
            let mut children = node.children.iter();
            if let Some(lhs) = children.next() {
                stack.extend(children.rev().map(|rhs| (rhs, WalkMode::Use)));
                stack.push((lhs, WalkMode::Def));
            }
        }
        // Go `var x = 1` / `const x = 1` -> children are `var_spec` / `var_spec_list` / `const_spec`.
        "var_declaration" | "const_declaration" => {
            stack.extend(node.children.iter().rev().map(|c| (c, WalkMode::Use)));
        }
        // C++ `int x = a + 1, y = x;` -> [type specifiers..., init_declarator | declarator...].
        "declaration" | "field_declaration" => {
            for child in node.children.iter().rev() {
                if is_type_node(child) {
                    continue;
                }
                if child.native.node_kind == "init_declarator" {
                    push_init_declarator(child, stack);
                } else {
                    stack.push((child, WalkMode::Def));
                }
            }
        }
        // Rust `let x: T = expr;`, `const X: T = expr;`, `static S: T = expr;`, or generic VarDecl.
        _ => {
            let mut non_type_non_meta = node.children.iter().filter(|c| {
                !is_type_node(c)
                    && c.kind != "Comment"
                    && !matches!(
                        c.native.node_kind.as_str(),
                        "visibility_modifier" | "mutable_specifier" | "attribute_item"
                    )
            });
            if let Some(pattern) = non_type_non_meta.next() {
                let rest: Vec<&UASTNode> = non_type_non_meta.collect();
                for init in rest.into_iter().rev() {
                    if !is_block_container(init) {
                        stack.push((init, WalkMode::Use));
                    }
                }
                stack.push((pattern, WalkMode::Def));
            }
        }
    }
}

fn push_var_declarator<'a>(node: &'a UASTNode, stack: &mut Vec<(&'a UASTNode, WalkMode)>) {
    let mut non_type = node
        .children
        .iter()
        .filter(|c| !is_type_node(c) && c.kind != "Comment");
    if let Some(binding) = non_type.next() {
        let rest: Vec<&UASTNode> = non_type.collect();
        for init in rest.into_iter().rev() {
            stack.push((init, WalkMode::Use));
        }
        stack.push((binding, WalkMode::Def));
    }
}

fn push_init_declarator<'a>(node: &'a UASTNode, stack: &mut Vec<(&'a UASTNode, WalkMode)>) {
    let mut children = node.children.iter();
    if let Some(declarator) = children.next() {
        stack.extend(children.rev().map(|init| (init, WalkMode::Use)));
        stack.push((declarator, WalkMode::Def));
    }
}

fn push_for_stmt<'a>(node: &'a UASTNode, stack: &mut Vec<(&'a UASTNode, WalkMode)>) {
    let native = node.native.node_kind.as_str();
    let header_children: Vec<&UASTNode> = node
        .children
        .iter()
        .filter(|c| !is_block_container(c) && c.kind != "Comment")
        .collect();

    if header_children.is_empty() {
        return;
    }

    // Range/for-in/for-of loops: Rust `for_expression`, JS/TS `for_in_statement`,
    // Python `for_statement`, C++ `for_range_loop`.
    let is_for_in_style = matches!(
        native,
        "for_expression" | "for_in_statement" | "for_range_loop"
    ) || (native == "for_statement" && node.lang == "python");

    if is_for_in_style {
        // First non-type child is loop binding (Identifier/Pattern); rest are iterable expressions.
        let mut iter = header_children.into_iter().filter(|c| !is_type_node(c));
        if let Some(binding) = iter.next() {
            let rest: Vec<&UASTNode> = iter.collect();
            for rhs in rest.into_iter().rev() {
                stack.push((rhs, WalkMode::Use));
            }
            stack.push((binding, WalkMode::Def));
        }
        return;
    }

    // C-style `for` (JS/TS/C++) or Go `for_statement` (which wraps `range_clause` or `for_clause`):
    for child in header_children.into_iter().rev() {
        stack.push((child, WalkMode::Use));
    }
}

fn push_catch_clause<'a>(node: &'a UASTNode, stack: &mut Vec<(&'a UASTNode, WalkMode)>) {
    for child in node.children.iter().rev() {
        if is_block_container(child) || child.kind == "Comment" {
            continue;
        }
        match child.native.node_kind.as_str() {
            // C++ `catch (const E& e)` wraps the parameter in `parameter_list`.
            "parameter_list" => {
                for param in child.children.iter().rev() {
                    if !is_type_node(param) && param.kind != "Comment" {
                        push_param_node(param, stack);
                    }
                }
            }
            // Python `except ValueError as e:`: `as_pattern` has [expr (type), as_pattern_target (def)].
            "as_pattern" => {
                for part in child.children.iter().rev() {
                    if part.native.node_kind == "as_pattern_target" {
                        stack.push((part, WalkMode::Def));
                    } else {
                        stack.push((part, WalkMode::Use));
                    }
                }
            }
            _ => {
                // JS/TS `catch (e)` or `catch ({ message })`: direct Identifier or Pattern.
                if node.lang == "python" {
                    // Bare `except ValueError:` without `as e` — exception type is a use, not a def.
                    stack.push((child, WalkMode::Use));
                } else {
                    stack.push((child, WalkMode::Def));
                }
            }
        }
    }
}

fn push_try_stmt<'a>(node: &'a UASTNode, stack: &mut Vec<(&'a UASTNode, WalkMode)>) {
    // Only extract catch-clause bindings; try/catch/finally body statements live
    // in their own CFG blocks.
    for child in node.children.iter().rev() {
        if child.kind == "CatchClause" {
            push_catch_clause(child, stack);
        }
    }
}

fn push_control_header<'a>(node: &'a UASTNode, stack: &mut Vec<(&'a UASTNode, WalkMode)>) {
    // Skip branch/loop/match bodies (whose statements are separate CFG statements)
    // so only the predicate, discriminant, or init-clause contributes defs/uses.
    for child in node.children.iter().rev() {
        if is_block_container(child) || child.kind == "CaseClause" || child.kind == "Comment" {
            continue;
        }
        stack.push((child, WalkMode::Use));
    }
}

fn push_member_expr<'a>(
    node: &'a UASTNode,
    mode: WalkMode,
    stack: &mut Vec<(&'a UASTNode, WalkMode)>,
) {
    let is_subscript = matches!(
        node.native.node_kind.as_str(),
        "index_expression" | "subscript_expression" | "subscript"
    );
    let mut children = node.children.iter();
    let Some(receiver) = children.next() else {
        return;
    };
    if is_subscript {
        // `arr[i] = val` or `arr[i]`: index `i` is always a Use, never a Def.
        stack.extend(children.rev().map(|idx| (idx, WalkMode::Use)));
    }
    // For field access (`obj.field`), skip the field name child (it is a property,
    // not a local variable). Receiver inherits `mode` (Def/DefAndUse on LHS, Use on RHS).
    stack.push((receiver, mode));
}

fn push_pattern<'a>(node: &'a UASTNode, mode: WalkMode, stack: &mut Vec<(&'a UASTNode, WalkMode)>) {
    let native = node.native.node_kind.as_str();
    match native {
        "wildcard_pattern" | "remaining_field_pattern" => {}
        // Rust `let Some(x) = opt`: child 0 is pattern (Def), child 1 is value (Use).
        "let_condition" => {
            let mut children = node.children.iter();
            if let Some(pat) = children.next() {
                stack.extend(children.rev().map(|val| (val, WalkMode::Use)));
                stack.push((pat, WalkMode::Def));
            }
        }
        // JS/TS `{ a = defaultVal }` or `[a = defaultVal]`: left is Def, right is Use.
        "assignment_pattern" | "object_assignment_pattern" => {
            let mut children = node.children.iter();
            if let Some(left) = children.next() {
                stack.extend(children.rev().map(|right| (right, WalkMode::Use)));
                stack.push((left, mode));
            }
        }
        // JS/TS `{ key: localVar }`: key is property name (skip), value is bound pattern.
        "pair_pattern" => {
            if let Some(value) = node.children.get(1) {
                stack.push((value, mode));
            }
        }
        // Rust `Point(a, b)` / `Some(x)` / `Foo { x, y: z }`: child 0 is type/constructor path.
        "tuple_struct_pattern" | "struct_pattern" => {
            for child in node.children.iter().skip(1).rev() {
                stack.push((child, mode));
            }
        }
        // Rust `field_pattern`: either `[shorthand_field_identifier]` (def) or `[field_identifier, pattern]`.
        "field_pattern" => {
            if node.children.len() == 1 {
                stack.push((&node.children[0], mode));
            } else if let Some(pat) = node.children.get(1) {
                stack.push((pat, mode));
            }
        }
        _ => {
            stack.extend(node.children.iter().rev().map(|c| (c, mode)));
        }
    }
}

fn push_native_fallback<'a>(
    node: &'a UASTNode,
    mode: WalkMode,
    stack: &mut Vec<(&'a UASTNode, WalkMode)>,
) {
    let native = node.native.node_kind.as_str();
    match native {
        // C++ `update_expression` (mapped to Unknown until PR 5): `x++` / `++x` is DefAndUse.
        "update_expression" => {
            for child in node.children.iter().rev() {
                stack.push((child, WalkMode::DefAndUse));
            }
        }
        // Go `range_clause`: `_, x := range xs` -> [left (Def), right (Use)]; `range xs` -> [right (Use)].
        "range_clause" => {
            if node.children.len() >= 2 {
                stack.push((&node.children[1], WalkMode::Use));
                stack.push((&node.children[0], WalkMode::Def));
            } else if let Some(only) = node.children.first() {
                stack.push((only, WalkMode::Use));
            }
        }
        // Go `var_spec` / `const_spec`: `[Identifier(name)..., optional type, optional expression_list (RHS)]`.
        "var_spec" | "const_spec" => {
            for child in node.children.iter().rev() {
                if is_type_node(child) {
                    continue;
                }
                if child.native.node_kind == "expression_list" {
                    stack.push((child, WalkMode::Use));
                } else {
                    stack.push((child, WalkMode::Def));
                }
            }
        }
        // Python `attribute` (mapped to Unknown until PR 5): `[obj, field]` — skip field name.
        "attribute" => {
            if let Some(receiver) = node.children.first() {
                stack.push((receiver, mode));
            }
        }
        _ => {
            stack.extend(node.children.iter().rev().map(|child| (child, mode)));
        }
    }
}

fn is_type_node(node: &UASTNode) -> bool {
    if node.kind == "TypeRef" {
        return true;
    }
    matches!(
        node.native.node_kind.as_str(),
        "type_identifier"
            | "primitive_type"
            | "predefined_type"
            | "type_annotation"
            | "type_arguments"
            | "type_parameters"
            | "generic_type"
            | "qualified_type"
            | "pointer_type"
            | "slice_type"
            | "map_type"
            | "array_type"
            | "channel_type"
            | "struct_type"
            | "interface_type"
            | "function_type"
            | "template_type"
            | "sized_type_specifier"
            | "type_qualifier"
            | "storage_class_specifier"
            | "type"
            | "scoped_type_identifier"
            | "placeholder_type_specifier"
    )
}

fn is_block_container(node: &UASTNode) -> bool {
    node.kind == "BlockStmt"
        || matches!(
            node.native.node_kind.as_str(),
            "block"
                | "suite"
                | "compound_statement"
                | "statement_block"
                | "function_body"
                | "else_clause"
                | "elif_clause"
                | "statement_list"
                | "match_block"
                | "switch_body"
        )
}

fn record_identifier(
    node: &UASTNode,
    mode: WalkMode,
    source: &str,
    defs: &mut HashSet<String>,
    uses: &mut HashSet<String>,
) {
    let name = identifier_name(node, source);
    if name.is_empty() {
        return;
    }
    match mode {
        WalkMode::Def => {
            defs.insert(name);
        }
        WalkMode::Use => {
            uses.insert(name);
        }
        WalkMode::DefAndUse => {
            uses.insert(name.clone());
            defs.insert(name);
        }
    }
}

/// Best-effort recovery of an identifier's textual name.
fn identifier_name(node: &UASTNode, source: &str) -> String {
    if let Some(AttributeValue::Str(name)) = node.attributes.get("name") {
        if !name.is_empty() {
            return name.clone();
        }
    }
    if !source.is_empty() {
        let text = node_text(node, source);
        if !text.is_empty() {
            return text;
        }
    }
    node.id.clone()
}

/// Slice `source` by `node`'s byte span (best-effort).
fn node_text(node: &UASTNode, source: &str) -> String {
    let span = &node.span;
    let bytes = source.as_bytes();
    if span.end_byte > bytes.len() {
        return String::new();
    }
    String::from_utf8_lossy(&bytes[span.start_byte..span.end_byte])
        .trim()
        .to_string()
}
