//! The Code Property Graph — fuses AST, CFG, DDG, and CDG edge families
//! into one multigraph, feeding the SECURE generator.

pub mod boundary;
pub mod builder;
pub mod lite;
pub mod models;
pub mod object;
pub mod symbols;

pub use boundary::{BoundaryId, BoundaryResolver};
pub use lite::{
    block_statement_sequences, FunctionNode, LiteCpg, LiteCpgDiagnostic, LiteCpgEdge,
    LiteCpgEdgeKind, LiteCpgFile,
};
pub use symbols::{
    collect_calls, collect_type_refs, extract_call_callee, extract_call_callee_with, CallRef,
    TypeUsage,
};
