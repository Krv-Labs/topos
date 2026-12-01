//! Syntactic 1-hop symbol extraction (`CALLS` and `USES_TYPE`) over UAST trees.
//!
//! Shared between the CPG dangerous-API probe (`functors::probes::cpg::danger`)
//! and the pure-Rust 3-layer [`super::lite::LiteCpg`].

use serde::Serialize;

use crate::graphs::uast::models::{AttributeValue, SourceSpan, UASTNode};

const CALLEE_WRAPPERS: [&str; 5] = [
    "parenthesized_expression",
    "non_null_expression",
    "generic_function",
    "as_expression",
    "satisfies_expression",
];
const ARGUMENT_KINDS: [&str; 3] = ["arguments", "argument_list", "token_tree"];

const RUST_PRIMITIVES: &[&str] = &[
    "bool", "char", "str", "i8", "i16", "i32", "i64", "i128", "isize", "u8", "u16", "u32", "u64",
    "u128", "usize", "f32", "f64", "Self", "()", "!",
];

const TS_PRIMITIVES: &[&str] = &[
    "string",
    "number",
    "boolean",
    "void",
    "any",
    "unknown",
    "never",
    "null",
    "undefined",
    "object",
    "symbol",
    "bigint",
];

const OTHER_PRIMITIVES: &[&str] = &[
    "int",
    "float",
    "double",
    "long",
    "short",
    "byte",
    "rune",
    "uint",
    "uintptr",
    "int8",
    "int16",
    "int32",
    "int64",
    "uint8",
    "uint16",
    "uint32",
    "uint64",
    "float32",
    "float64",
    "error",
    "None",
    "bytes",
    "list",
    "dict",
    "set",
    "tuple",
    "size_t",
    "ssize_t",
    "ptrdiff_t",
    "char16_t",
    "char32_t",
    "wchar_t",
    "auto",
];

/// A 1-hop syntactic call reference extracted from a UAST subtree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CallRef {
    /// Normalized dotted callee name (e.g. `serde_json.from_value`, `bail!`, `useState`).
    pub callee: String,
    /// True for Rust `macro_invocation` calls.
    pub is_macro: bool,
    /// True for JS/TS `new_expression` constructor calls.
    pub is_new: bool,
    pub span: SourceSpan,
}

/// A 1-hop syntactic type reference extracted from a UAST subtree.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TypeUsage {
    /// Normalized type name (e.g. `OrderBatch`, `std.collections.HashMap`, `usize`).
    pub name: String,
    /// True for language built-in / primitive types so callers can down-weight or exclude them.
    pub is_primitive: bool,
    pub span: SourceSpan,
}

/// Extract the normalized dotted callee name of a call, macro, or `new` expression.
///
/// `resolve` maps a child [`UASTNode`] to its full node representation:
/// - Pass `|n| n` for a standard owned UAST tree (see [`extract_call_callee`]).
/// - Pass `|n| cpg.nodes.get(&n.id).map_or(n, |found| &found.uast)` for shallow
///   `CPGNode` maps whose direct `children` carry no grandchildren.
///
/// Parentheses, non-null assertions, casts, and Rust turbofish wrappers around
/// the callee are unwrapped. Whitespace is stripped and `?.`, `::`, and `->`
/// normalize to `.`. A name reached through a computed receiver (`a.b().eval`)
/// is prefixed with `?`. Rust `macro_invocation` callees retain a trailing `!`.
pub fn extract_call_callee_with<'a>(
    node: &'a UASTNode,
    source: &str,
    resolve: impl Fn(&'a UASTNode) -> &'a UASTNode,
) -> Option<String> {
    if node.kind != "CallExpr" && node.native.node_kind != "new_expression" {
        return None;
    }
    let is_macro = node.native.node_kind == "macro_invocation";
    let mut head = node.children.first()?;
    loop {
        let full = resolve(head);
        let kind = full.native.node_kind.as_str();
        head = if kind == "type_assertion" {
            full.children.last()?
        } else if CALLEE_WRAPPERS.contains(&kind) {
            full.children.first()?
        } else {
            break;
        };
    }
    if ARGUMENT_KINDS.contains(&head.native.node_kind.as_str()) {
        return None;
    }
    let raw = source.get(head.span.start_byte..head.span.end_byte)?;
    let mut name = dotted_name(raw);
    if name.is_empty() {
        return None;
    }
    if is_macro && !name.ends_with('!') {
        name.push('!');
    }
    Some(name)
}

/// Convenience wrapper around [`extract_call_callee_with`] for full UAST trees.
pub fn extract_call_callee(node: &UASTNode, source: &str) -> Option<String> {
    extract_call_callee_with(node, source, |n| n)
}

/// Normalize raw callee source text into a dotted symbol name.
pub(crate) fn dotted_name(text: &str) -> String {
    let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    let joined = compact
        .replace("?.", ".")
        .replace("::", ".")
        .replace("->", ".")
        .replace('!', "");
    let is_name = |c: char| c.is_alphanumeric() || matches!(c, '_' | '$' | '.');
    let start = joined
        .char_indices()
        .rev()
        .take_while(|(_, c)| is_name(*c))
        .last()
        .map_or(joined.len(), |(at, _)| at);
    let name = &joined[start..];
    if start > 0 && name.starts_with('.') {
        return format!("?{}", name.trim_end_matches('.'));
    }
    name.trim_matches('.').to_string()
}

/// Collect all 1-hop syntactic call references in `root`, sorted deterministically.
pub fn collect_calls(root: &UASTNode, source: &str) -> Vec<CallRef> {
    let mut calls = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind == "CallExpr" || node.native.node_kind == "new_expression" {
            if let Some(callee) = extract_call_callee(node, source) {
                let is_macro = node.native.node_kind == "macro_invocation";
                let is_new = node.native.node_kind == "new_expression"
                    || node.attributes.get("isNew") == Some(&AttributeValue::Bool(true));
                calls.push(CallRef {
                    callee,
                    is_macro,
                    is_new,
                    span: node.span.clone(),
                });
            }
        }
        stack.extend(node.children.iter().rev());
    }
    calls.sort_by(|a, b| {
        a.span
            .start_byte
            .cmp(&b.span.start_byte)
            .then(a.span.end_byte.cmp(&b.span.end_byte))
            .then(a.callee.cmp(&b.callee))
    });
    calls
}

/// Whether `name` (or its unqualified tail) is a primitive/built-in type for `lang`.
pub fn is_primitive_type(name: &str, lang: &str) -> bool {
    match lang {
        "rust" => RUST_PRIMITIVES.contains(&name),
        "typescript" | "javascript" => TS_PRIMITIVES.contains(&name),
        _ => {
            RUST_PRIMITIVES.contains(&name)
                || TS_PRIMITIVES.contains(&name)
                || OTHER_PRIMITIVES.contains(&name)
        }
    }
}

/// True for leaf/named `TypeRef` nodes rather than structural type wrappers
/// (like `generic_type`, `reference_type`, `union_type`) whose children hold
/// the actual referenced type names.
fn is_named_type_leaf(node: &UASTNode) -> bool {
    matches!(
        node.native.node_kind.as_str(),
        "type_identifier"
            | "scoped_type_identifier"
            | "primitive_type"
            | "predefined_type"
            | "nested_type_identifier"
            | "unit_type"
            | "never_type"
    ) || (node.kind == "TypeRef" && !node.children.iter().any(|c| c.kind == "TypeRef"))
}

fn normalize_type_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if matches!(trimmed, "()" | "!") {
        return trimmed.to_string();
    }
    let compact: String = trimmed.chars().filter(|c| !c.is_whitespace()).collect();
    compact.replace("::", ".")
}

/// Collect all 1-hop syntactic type references (`TypeRef`s) in `root`, sorted deterministically.
///
/// Composite wrappers (`generic_type`, `reference_type`, `union_type`, etc.) are
/// descended into so `Vec<OrderBatch>` emits `Vec` and `OrderBatch` individually
/// rather than duplicating the composite spelling.
pub fn collect_type_refs(root: &UASTNode, source: &str) -> Vec<TypeUsage> {
    let mut refs = Vec::new();
    let mut stack = vec![root];
    while let Some(node) = stack.pop() {
        if node.kind == "TypeRef" && is_named_type_leaf(node) {
            if let Some(raw) = source.get(node.span.start_byte..node.span.end_byte) {
                let name = normalize_type_name(raw);
                if !name.is_empty() {
                    refs.push(TypeUsage {
                        is_primitive: is_primitive_type(&name, &node.lang),
                        name,
                        span: node.span.clone(),
                    });
                }
            }
            // Do not descend into `scoped_type_identifier` / `nested_type_identifier`
            // children to avoid double-counting the tail identifier.
            continue;
        }
        stack.extend(node.children.iter().rev());
    }
    refs.sort_by(|a, b| {
        a.span
            .start_byte
            .cmp(&b.span.start_byte)
            .then(a.span.end_byte.cmp(&b.span.end_byte))
            .then(a.name.cmp(&b.name))
    });
    refs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphs::ast::dispatch::parse_source;

    #[test]
    fn collects_rust_calls_macros_turbofish_and_types() {
        let source = r#"
            fn process(batch: &OrderBatch, limit: usize) -> Result<Vec<Item>, AppError> {
                let n = "42".parse::<u32>()?;
                if n > limit as u32 {
                    bail!("too many");
                }
                let out = serde_json::from_value(batch.raw())?;
                Ok(out)
            }
        "#;
        let parsed = parse_source(source, "rust", None).unwrap();
        let calls = collect_calls(&parsed.uast_root, source);
        let names: Vec<&str> = calls.iter().map(|c| c.callee.as_str()).collect();
        assert!(names.contains(&"?.parse"), "got {names:?}");
        assert!(names.contains(&"bail!"), "got {names:?}");
        assert!(names.contains(&"serde_json.from_value"), "got {names:?}");
        assert!(names.contains(&"batch.raw"), "got {names:?}");
        assert!(names.contains(&"Ok"), "got {names:?}");
        assert!(calls.iter().any(|c| c.callee == "bail!" && c.is_macro));

        let types = collect_type_refs(&parsed.uast_root, source);
        let non_prim: Vec<&str> = types
            .iter()
            .filter(|t| !t.is_primitive)
            .map(|t| t.name.as_str())
            .collect();
        let prim: Vec<&str> = types
            .iter()
            .filter(|t| t.is_primitive)
            .map(|t| t.name.as_str())
            .collect();
        assert!(non_prim.contains(&"OrderBatch"), "got {non_prim:?}");
        assert!(non_prim.contains(&"Result"), "got {non_prim:?}");
        assert!(non_prim.contains(&"Vec"), "got {non_prim:?}");
        assert!(non_prim.contains(&"Item"), "got {non_prim:?}");
        assert!(non_prim.contains(&"AppError"), "got {non_prim:?}");
        assert!(prim.contains(&"usize"), "got {prim:?}");
        assert!(prim.contains(&"u32"), "got {prim:?}");
    }

    #[test]
    fn collects_typescript_calls_new_optional_chaining_and_types() {
        let source = r#"
            function render(state: CartState, count: number): Date {
                const x = (state as CartState)?.load();
                useState(x);
                return new Date(count);
            }
        "#;
        let parsed = parse_source(source, "typescript", None).unwrap();
        let calls = collect_calls(&parsed.uast_root, source);
        assert!(calls.iter().any(|c| c.callee == "?.load"));
        assert!(calls.iter().any(|c| c.callee == "useState" && !c.is_new));
        assert!(calls.iter().any(|c| c.callee == "Date" && c.is_new));

        let types = collect_type_refs(&parsed.uast_root, source);
        assert!(types
            .iter()
            .any(|t| t.name == "CartState" && !t.is_primitive));
        assert!(types.iter().any(|t| t.name == "number" && t.is_primitive));
    }
}
