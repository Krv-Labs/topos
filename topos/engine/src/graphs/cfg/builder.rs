//! CFG builder — construct a [`ControlFlowGraph`](super::object::ControlFlowGraph)
//! from a UAST root.
//!
//! The builder walks the language-independent UAST kind set (`IfStmt`,
//! `ForStmt`, `WhileStmt`, `MatchStmt`, `ReturnStmt`, `BreakStmt`,
//! `ContinueStmt`, `ThrowStmt`, `TryStmt`, …) and produces a single CFG
//! that contains the union of every callable's intra-procedural flow.
//!
//! # Design choices
//! - One synthetic entry block; one synthetic exit block. All
//!   `ReturnStmt` nodes wire into the exit block. This keeps the
//!   connected-component count `P = 1` so cyclomatic complexity is
//!   `E - N + 2`.
//! - Each callable (`FunctionDecl` / `MethodDecl`) is built independently
//!   and appended; module-level top-level statements are treated as one
//!   additional implicit callable.
//! - Decision nodes (the loop test, the if condition, the switch
//!   discriminant) are *part* of the basic block that ends in the
//!   branch. Branch successors are wired with labeled edges (`True` /
//!   `False` / `SwitchCase`).
//! - `break` / `continue` are resolved against the innermost enclosing
//!   loop or switch via a stack maintained during the walk.
//!
//! This is intentionally a *structural* CFG — it does not unfold
//! short-circuit operators, ternary expressions, or generator
//! expressions. Those would inflate cyclomatic complexity in ways the
//! README's policy doesn't currently price.

use std::collections::HashMap;

use super::models::{BasicBlock, Blocks, CFGEdge, EdgeKind};
use crate::graphs::uast::models::{node_key, UASTNode};

/// Pending control-flow destinations after a `finally` block completes.
struct FinallyExit {
    fall_through_target: usize,
    returns: bool,
    throws: bool,
}

/// Mutable state threaded through the iterative builder.
struct CFGBuildState {
    blocks: Blocks,
    edges: Vec<CFGEdge>,
    next_id: usize,
    /// Innermost `continue` target — the loop header.
    continue_stack: Vec<usize>,
    /// Innermost `break` target — loop `after` or switch/match join.
    break_stack: Vec<usize>,
    /// Active `finally` blocks and where each resumes afterward.
    finally_stack: Vec<(usize, FinallyExit)>,
    exit_id: usize,
}

impl CFGBuildState {
    fn new() -> Self {
        CFGBuildState {
            blocks: Blocks::new(),
            edges: Vec::new(),
            next_id: 0,
            continue_stack: Vec::new(),
            break_stack: Vec::new(),
            finally_stack: Vec::new(),
            exit_id: 0,
        }
    }

    fn new_block(&mut self, label: &str) -> usize {
        let id = self.next_id;
        self.blocks.insert(id, BasicBlock::new(id, label));
        self.next_id += 1;
        id
    }

    fn add_edge(&mut self, source: usize, target: usize, kind: EdgeKind) {
        self.edges.push(CFGEdge::new(source, target, kind));
    }

    fn push_statement(&mut self, block_id: usize, stmt: &UASTNode) {
        let mut owned = stmt.clone();
        if owned.id.is_empty() {
            // Bake the original node's identity key into the clone so
            // CPG/PDG edges built from block statements resolve to the
            // same key the CPG node map derives from the original tree.
            owned.id = node_key(stmt);
        }
        self.blocks
            .get_mut(&block_id)
            .expect("block_id was returned by new_block earlier in this build")
            .statements
            .push(owned);
    }
}

/// Build a CFG covering every callable reachable from `uast_root`.
///
/// Returns `(blocks, edges, entry_id, exit_id)`.
///
/// The entry block dispatches by unconditional edges into each callable's
/// individual entry; all callables share the single synthetic exit
/// block. Module-level top-level statements (those not inside any
/// callable) form one additional implicit callable.
pub fn build_cfg_from_uast(uast_root: &UASTNode) -> (Blocks, Vec<CFGEdge>, usize, usize) {
    let (blocks, edges, entry_id, exit_id, _) = build_cfg_with_params(uast_root);
    (blocks, edges, entry_id, exit_id)
}

/// Build a CFG along with per-procedure parameter UAST nodes keyed by each
/// callable's entry block id.
pub(super) fn build_cfg_with_params(
    uast_root: &UASTNode,
) -> (
    Blocks,
    Vec<CFGEdge>,
    usize,
    usize,
    HashMap<usize, Vec<UASTNode>>,
) {
    let mut state = CFGBuildState::new();
    let mut procedure_params: HashMap<usize, Vec<UASTNode>> = HashMap::new();

    let entry_id = state.new_block("entry");
    let exit_id = state.new_block("exit");
    state.exit_id = exit_id;

    let callables = collect_callable_bodies(uast_root);
    if callables.is_empty() {
        // An empty / declaration-only file — wire entry directly to exit
        // so the CFG remains connected and cyclomatic = E - N + 2 = 1.
        state.add_edge(entry_id, exit_id, EdgeKind::Unconditional);
        return (
            state.blocks,
            state.edges,
            entry_id,
            state.exit_id,
            procedure_params,
        );
    }

    for callable in callables {
        let callable_entry = state.new_block(&format!("call_{}", callable.label));
        if !callable.params.is_empty() {
            let owned_params = callable
                .params
                .into_iter()
                .map(|param| {
                    let mut owned = param.clone();
                    if owned.id.is_empty() {
                        owned.id = node_key(param);
                    }
                    owned
                })
                .collect();
            procedure_params.insert(callable_entry, owned_params);
        }
        state.add_edge(entry_id, callable_entry, EdgeKind::Unconditional);
        if let Some(tail_id) = build_block_sequence(&mut state, callable.statements, callable_entry)
        {
            state.add_edge(tail_id, state.exit_id, EdgeKind::Unconditional);
        }
    }

    (
        state.blocks,
        state.edges,
        entry_id,
        state.exit_id,
        procedure_params,
    )
}

// --- Iterative walker --------------------------------------------------

/// Wire the CFG edge for a flow-terminating statement: `return`/`throw`
/// edge to the exit block, `break`/`continue` edge to the innermost loop
/// context (silently dropped when no loop is active, e.g. a stray
/// `break` in malformed source — flow still terminates).
fn handle_terminal_stmt(state: &mut CFGBuildState, stmt: &UASTNode, current_id: usize) {
    match stmt.kind.as_str() {
        "ReturnStmt" => {
            state.push_statement(current_id, stmt);
            if let Some(finally_id) = state.finally_stack.last().map(|(id, _)| *id) {
                if let Some(entry) = state.finally_stack.last_mut() {
                    entry.1.returns = true;
                }
                state.add_edge(current_id, finally_id, EdgeKind::Unconditional);
            } else {
                state.add_edge(current_id, state.exit_id, EdgeKind::Return);
            }
        }
        "ThrowStmt" => {
            state.push_statement(current_id, stmt);
            if let Some(finally_id) = state.finally_stack.last().map(|(id, _)| *id) {
                if let Some(entry) = state.finally_stack.last_mut() {
                    entry.1.throws = true;
                }
                state.add_edge(current_id, finally_id, EdgeKind::Unconditional);
            } else {
                state.add_edge(current_id, state.exit_id, EdgeKind::Exception);
            }
        }
        "BreakStmt" => {
            if let Some(target) = state.break_stack.last().copied() {
                state.add_edge(current_id, target, EdgeKind::Break);
            }
        }
        "ContinueStmt" => {
            if let Some(target) = state.continue_stack.last().copied() {
                state.add_edge(current_id, target, EdgeKind::Continue);
            }
        }
        _ => {}
    }
}

enum BuildTask<'a> {
    Sequence(SequenceTask<'a>),
    Statement {
        stmt: &'a UASTNode,
        current_id: usize,
        output: usize,
    },
    Continuation(ContinuationTask<'a>),
}

enum SequenceTask<'a> {
    Next {
        statements: Vec<&'a UASTNode>,
        index: usize,
        current_id: usize,
        output: usize,
    },
    Resume {
        statements: Vec<&'a UASTNode>,
        index: usize,
        statement_output: usize,
        output: usize,
    },
}

struct MatchCursor<'a> {
    arms: Vec<&'a UASTNode>,
    index: usize,
    current_id: usize,
    join_block: usize,
    output: usize,
}

enum ContinuationTask<'a> {
    Nested {
        nested_output: usize,
        fallback_id: usize,
        output: usize,
    },
    If {
        then_output: usize,
        else_branch: Vec<&'a UASTNode>,
        current_id: usize,
        join_block: usize,
        output: usize,
    },
    Else {
        else_output: usize,
        join_block: usize,
        output: usize,
    },
    Loop {
        body_output: usize,
        header: usize,
        after: usize,
        output: usize,
    },
    MatchArm(MatchCursor<'a>),
    MatchArmDone {
        cursor: MatchCursor<'a>,
        arm_output: usize,
    },
    TryBodyDone(TryBodyCursor<'a>),
    TryCatchArm(TryCatchCursor<'a>),
    TryCatchArmDone {
        cursor: TryCatchCursor<'a>,
        catch_output: usize,
        post_handler_target: usize,
    },
    TryFinallyDone {
        finally_output: usize,
        exit: FinallyExit,
        output: usize,
        any_normal_path: bool,
    },
}

struct TryBodyCursor<'a> {
    body_output: usize,
    try_body_block: usize,
    catches: Vec<&'a UASTNode>,
    finally_clause: Option<&'a UASTNode>,
    finally_block: Option<usize>,
    join_block: usize,
    output: usize,
}

struct TryCatchCursor<'a> {
    catches: Vec<&'a UASTNode>,
    index: usize,
    try_body_block: usize,
    post_handler_target: usize,
    finally_clause: Option<&'a UASTNode>,
    join_block: usize,
    body_had_normal: bool,
    any_handler_normal: bool,
    output: usize,
}

struct BuildMachine<'state, 'a> {
    state: &'state mut CFGBuildState,
    outputs: Vec<Option<usize>>,
    tasks: Vec<BuildTask<'a>>,
}

impl<'state, 'a> BuildMachine<'state, 'a> {
    fn new(state: &'state mut CFGBuildState) -> Self {
        Self {
            state,
            outputs: vec![None],
            tasks: Vec::new(),
        }
    }

    fn new_output(&mut self) -> usize {
        self.outputs.push(None);
        self.outputs.len() - 1
    }

    fn push_sequence(
        &mut self,
        statements: Vec<&'a UASTNode>,
        index: usize,
        current_id: usize,
        output: usize,
    ) {
        self.tasks.push(BuildTask::Sequence(SequenceTask::Next {
            statements,
            index,
            current_id,
            output,
        }));
    }

    fn run(&mut self) {
        while let Some(task) = self.tasks.pop() {
            self.execute(task);
        }
    }

    fn execute(&mut self, task: BuildTask<'a>) {
        match task {
            BuildTask::Sequence(task) => self.execute_sequence(task),
            BuildTask::Statement {
                stmt,
                current_id,
                output,
            } => self.execute_statement(stmt, current_id, output),
            BuildTask::Continuation(task) => self.execute_continuation(task),
        }
    }

    fn execute_sequence(&mut self, task: SequenceTask<'a>) {
        match task {
            SequenceTask::Next {
                statements,
                index,
                current_id,
                output,
            } => self.next_statement(statements, index, current_id, output),
            SequenceTask::Resume {
                statements,
                index,
                statement_output,
                output,
            } => self.resume_sequence(statements, index, statement_output, output),
        }
    }

    fn next_statement(
        &mut self,
        statements: Vec<&'a UASTNode>,
        index: usize,
        current_id: usize,
        output: usize,
    ) {
        let Some(&stmt) = statements.get(index) else {
            self.outputs[output] = Some(current_id);
            return;
        };
        let statement_output = self.new_output();
        self.tasks.push(BuildTask::Sequence(SequenceTask::Resume {
            statements,
            index: index + 1,
            statement_output,
            output,
        }));
        self.tasks.push(BuildTask::Statement {
            stmt,
            current_id,
            output: statement_output,
        });
    }

    fn resume_sequence(
        &mut self,
        statements: Vec<&'a UASTNode>,
        index: usize,
        statement_output: usize,
        output: usize,
    ) {
        match self.outputs[statement_output] {
            Some(current_id) => self.push_sequence(statements, index, current_id, output),
            None => self.outputs[output] = None,
        }
    }

    fn execute_statement(&mut self, stmt: &'a UASTNode, current_id: usize, output: usize) {
        match stmt.kind.as_str() {
            "IfStmt" => self.start_if(stmt, current_id, output),
            "ForStmt" | "WhileStmt" => self.start_loop(stmt, current_id, output),
            "MatchStmt" => self.start_match(stmt, current_id, output),
            "CaseClause" => self.start_case_clause(stmt, current_id, output),
            "TryStmt" => self.start_try(stmt, current_id, output),
            "ReturnStmt" | "ThrowStmt" | "BreakStmt" | "ContinueStmt" => {
                self.finish_terminal(stmt, current_id, output)
            }
            _ => self.start_nested(stmt, current_id, output),
        }
    }

    fn start_if(&mut self, stmt: &'a UASTNode, current_id: usize, output: usize) {
        self.state.push_statement(current_id, stmt);
        let join_block = self.state.new_block("if_join");
        let (then_branch, else_branch) = if_branches(stmt);
        let then_block = self.state.new_block("if_then");
        self.state.add_edge(current_id, then_block, EdgeKind::True);
        let then_output = self.new_output();
        self.tasks
            .push(BuildTask::Continuation(ContinuationTask::If {
                then_output,
                else_branch,
                current_id,
                join_block,
                output,
            }));
        self.push_sequence(then_branch, 0, then_block, then_output);
    }

    fn start_loop(&mut self, stmt: &'a UASTNode, current_id: usize, output: usize) {
        let header = self.state.new_block("loop_header");
        self.state
            .add_edge(current_id, header, EdgeKind::Unconditional);
        self.state.push_statement(header, stmt);
        let body_entry = self.state.new_block("loop_body");
        let after = self.state.new_block("loop_after");
        self.state.add_edge(header, body_entry, EdgeKind::True);
        self.state.add_edge(header, after, EdgeKind::False);
        self.state.continue_stack.push(header);
        self.state.break_stack.push(after);
        let body_output = self.new_output();
        self.tasks
            .push(BuildTask::Continuation(ContinuationTask::Loop {
                body_output,
                header,
                after,
                output,
            }));
        self.push_sequence(loop_body(stmt), 0, body_entry, body_output);
    }

    fn start_match(&mut self, stmt: &'a UASTNode, current_id: usize, output: usize) {
        self.state.push_statement(current_id, stmt);
        let join_block = self.state.new_block("match_join");
        self.state.break_stack.push(join_block);
        let arms = match_arms(stmt);
        if arms.is_empty() {
            self.state.break_stack.pop();
            self.state
                .add_edge(current_id, join_block, EdgeKind::Unconditional);
            self.outputs[output] = Some(join_block);
            return;
        }
        self.tasks
            .push(BuildTask::Continuation(ContinuationTask::MatchArm(
                MatchCursor {
                    arms,
                    index: 0,
                    current_id,
                    join_block,
                    output,
                },
            )));
    }

    fn start_try(&mut self, stmt: &'a UASTNode, current_id: usize, output: usize) {
        self.state.push_statement(current_id, stmt);
        let join_block = self.state.new_block("try_join");
        let body_block = self.state.new_block("try_body");
        self.state
            .add_edge(current_id, body_block, EdgeKind::Unconditional);
        let parts = try_parts(stmt);
        let finally_block = parts.finally_clause.map(|_| {
            let fb = self.state.new_block("try_finally");
            self.state.finally_stack.push((
                fb,
                FinallyExit {
                    fall_through_target: join_block,
                    returns: false,
                    throws: false,
                },
            ));
            fb
        });
        let body_output = self.new_output();
        self.tasks
            .push(BuildTask::Continuation(ContinuationTask::TryBodyDone(
                TryBodyCursor {
                    body_output,
                    try_body_block: body_block,
                    catches: parts.catches,
                    finally_clause: parts.finally_clause,
                    finally_block,
                    join_block,
                    output,
                },
            )));
        self.push_sequence(parts.body, 0, body_block, body_output);
    }

    fn finish_terminal(&mut self, stmt: &UASTNode, current_id: usize, output: usize) {
        handle_terminal_stmt(self.state, stmt, current_id);
        self.outputs[output] = None;
    }

    fn start_nested(&mut self, stmt: &'a UASTNode, current_id: usize, output: usize) {
        let inner = children_with_control_flow(stmt);
        if inner.is_empty() {
            self.state.push_statement(current_id, stmt);
            self.outputs[output] = Some(current_id);
            return;
        }
        if matches!(stmt.kind.as_str(), "VarDecl" | "AssignExpr") {
            self.state.push_statement(current_id, stmt);
        }
        let nested_entry = self.state.new_block("nested");
        self.state
            .add_edge(current_id, nested_entry, EdgeKind::Unconditional);
        let nested_output = self.new_output();
        self.tasks
            .push(BuildTask::Continuation(ContinuationTask::Nested {
                nested_output,
                fallback_id: current_id,
                output,
            }));
        self.push_sequence(inner, 0, nested_entry, nested_output);
    }

    fn start_case_clause(&mut self, stmt: &'a UASTNode, current_id: usize, output: usize) {
        let stmts: Vec<&'a UASTNode> = stmt
            .children
            .iter()
            .filter(|c| STATEMENT_KINDS.contains(&c.kind.as_str()))
            .collect();
        if stmts.len() > 1 {
            self.push_sequence(stmts, 0, current_id, output);
        } else {
            self.start_nested(stmt, current_id, output);
        }
    }

    fn execute_continuation(&mut self, task: ContinuationTask<'a>) {
        match task {
            ContinuationTask::Nested {
                nested_output,
                fallback_id,
                output,
            } => self.finish_nested(nested_output, fallback_id, output),
            ContinuationTask::If {
                then_output,
                else_branch,
                current_id,
                join_block,
                output,
            } => self.finish_if(then_output, else_branch, current_id, join_block, output),
            ContinuationTask::Else {
                else_output,
                join_block,
                output,
            } => {
                if let Some(else_tail) = self.outputs[else_output] {
                    self.state
                        .add_edge(else_tail, join_block, EdgeKind::Unconditional);
                }
                self.outputs[output] = Some(join_block);
            }
            ContinuationTask::Loop {
                body_output,
                header,
                after,
                output,
            } => self.finish_loop(body_output, header, after, output),
            ContinuationTask::MatchArm(cursor) => self.start_match_arm(cursor),
            ContinuationTask::MatchArmDone { cursor, arm_output } => {
                self.finish_match_arm(cursor, arm_output)
            }
            ContinuationTask::TryBodyDone(cursor) => self.finish_try_body(cursor),
            ContinuationTask::TryCatchArm(cursor) => self.start_try_catch_arm(cursor),
            ContinuationTask::TryCatchArmDone {
                cursor,
                catch_output,
                post_handler_target,
            } => self.finish_try_catch_arm(catch_output, cursor, post_handler_target),
            ContinuationTask::TryFinallyDone {
                finally_output,
                exit,
                output,
                any_normal_path,
            } => self.finish_try_finally(finally_output, exit, output, any_normal_path),
        }
    }

    fn finish_nested(&mut self, nested_output: usize, fallback_id: usize, output: usize) {
        self.outputs[output] = Some(self.outputs[nested_output].unwrap_or(fallback_id));
    }

    fn finish_if(
        &mut self,
        then_output: usize,
        else_branch: Vec<&'a UASTNode>,
        current_id: usize,
        join_block: usize,
        output: usize,
    ) {
        if let Some(then_tail) = self.outputs[then_output] {
            self.state
                .add_edge(then_tail, join_block, EdgeKind::Unconditional);
        }
        if else_branch.is_empty() {
            self.state.add_edge(current_id, join_block, EdgeKind::False);
            self.outputs[output] = Some(join_block);
            return;
        }
        let else_block = self.state.new_block("if_else");
        self.state.add_edge(current_id, else_block, EdgeKind::False);
        let else_output = self.new_output();
        self.tasks
            .push(BuildTask::Continuation(ContinuationTask::Else {
                else_output,
                join_block,
                output,
            }));
        self.push_sequence(else_branch, 0, else_block, else_output);
    }

    fn finish_loop(&mut self, body_output: usize, header: usize, after: usize, output: usize) {
        self.state.continue_stack.pop();
        self.state.break_stack.pop();
        if let Some(body_tail) = self.outputs[body_output] {
            self.state.add_edge(body_tail, header, EdgeKind::Loopback);
        }
        self.outputs[output] = Some(after);
    }

    fn start_match_arm(&mut self, cursor: MatchCursor<'a>) {
        let Some(&arm) = cursor.arms.get(cursor.index) else {
            self.state.break_stack.pop();
            self.outputs[cursor.output] = Some(cursor.join_block);
            return;
        };
        let arm_block = self.state.new_block("match_arm");
        self.state
            .add_edge(cursor.current_id, arm_block, EdgeKind::SwitchCase);
        let arm_output = self.new_output();
        let next = MatchCursor {
            index: cursor.index + 1,
            ..cursor
        };
        self.tasks
            .push(BuildTask::Continuation(ContinuationTask::MatchArmDone {
                cursor: next,
                arm_output,
            }));
        self.push_sequence(vec![arm], 0, arm_block, arm_output);
    }

    fn finish_match_arm(&mut self, cursor: MatchCursor<'a>, arm_output: usize) {
        if let Some(arm_tail) = self.outputs[arm_output] {
            self.state
                .add_edge(arm_tail, cursor.join_block, EdgeKind::Unconditional);
        }
        self.tasks
            .push(BuildTask::Continuation(ContinuationTask::MatchArm(cursor)));
    }

    fn finish_try_body(&mut self, cursor: TryBodyCursor<'a>) {
        let body_had_normal = self.outputs[cursor.body_output].is_some();
        let post_handler_target = if let Some(finally_block) = cursor.finally_block {
            if let Some(body_tail) = self.outputs[cursor.body_output] {
                self.state
                    .add_edge(body_tail, finally_block, EdgeKind::Unconditional);
            }
            finally_block
        } else {
            if let Some(body_tail) = self.outputs[cursor.body_output] {
                self.state
                    .add_edge(body_tail, cursor.join_block, EdgeKind::Unconditional);
            }
            cursor.join_block
        };

        if cursor.catches.is_empty() {
            self.state.add_edge(
                cursor.try_body_block,
                cursor.join_block,
                EdgeKind::Exception,
            );
            if let Some(finally) = cursor.finally_clause {
                self.start_finally_build(finally, cursor.output, body_had_normal);
            } else {
                self.outputs[cursor.output] = if body_had_normal {
                    Some(cursor.join_block)
                } else {
                    None
                };
            }
            return;
        }

        self.tasks
            .push(BuildTask::Continuation(ContinuationTask::TryCatchArm(
                TryCatchCursor {
                    catches: cursor.catches,
                    index: 0,
                    try_body_block: cursor.try_body_block,
                    post_handler_target,
                    finally_clause: cursor.finally_clause,
                    join_block: cursor.join_block,
                    body_had_normal,
                    any_handler_normal: false,
                    output: cursor.output,
                },
            )));
    }

    fn start_try_catch_arm(&mut self, cursor: TryCatchCursor<'a>) {
        let Some(&catch) = cursor.catches.get(cursor.index) else {
            if let Some(finally) = cursor.finally_clause {
                self.start_finally_build(
                    finally,
                    cursor.output,
                    cursor.body_had_normal || cursor.any_handler_normal,
                );
            } else {
                self.outputs[cursor.output] = if cursor.body_had_normal || cursor.any_handler_normal
                {
                    Some(cursor.join_block)
                } else {
                    None
                };
            }
            return;
        };

        let catch_block = self.state.new_block("catch_handler");
        self.state
            .add_edge(cursor.try_body_block, catch_block, EdgeKind::Exception);
        let catch_output = self.new_output();
        let next = TryCatchCursor {
            index: cursor.index + 1,
            ..cursor
        };
        self.tasks
            .push(BuildTask::Continuation(ContinuationTask::TryCatchArmDone {
                cursor: next,
                catch_output,
                post_handler_target: cursor.post_handler_target,
            }));
        self.push_sequence(catch_body(catch), 0, catch_block, catch_output);
    }

    fn finish_try_catch_arm(
        &mut self,
        catch_output: usize,
        mut cursor: TryCatchCursor<'a>,
        post_handler_target: usize,
    ) {
        if let Some(tail) = self.outputs[catch_output] {
            self.state
                .add_edge(tail, post_handler_target, EdgeKind::Unconditional);
            cursor.any_handler_normal = true;
        }
        self.tasks
            .push(BuildTask::Continuation(ContinuationTask::TryCatchArm(
                cursor,
            )));
    }

    fn start_finally_build(&mut self, finally: &'a UASTNode, output: usize, any_normal_path: bool) {
        let (finally_block, exit) = self
            .state
            .finally_stack
            .pop()
            .expect("finally_stack pushed before building finally body");
        let finally_output = self.new_output();
        self.tasks
            .push(BuildTask::Continuation(ContinuationTask::TryFinallyDone {
                finally_output,
                exit,
                output,
                any_normal_path,
            }));
        self.push_sequence(finally_body(finally), 0, finally_block, finally_output);
    }

    fn finish_try_finally(
        &mut self,
        finally_output: usize,
        exit: FinallyExit,
        output: usize,
        any_normal_path: bool,
    ) {
        let finally_tail = self.outputs[finally_output];
        if let Some(tail) = finally_tail {
            let mut routed_to_outer = false;
            if exit.returns {
                if let Some((outer_finally, outer_exit)) = self.state.finally_stack.last_mut() {
                    let outer_finally = *outer_finally;
                    outer_exit.returns = true;
                    self.state
                        .add_edge(tail, outer_finally, EdgeKind::Unconditional);
                    routed_to_outer = true;
                } else {
                    self.state
                        .add_edge(tail, self.state.exit_id, EdgeKind::Return);
                }
            }
            if exit.throws {
                if let Some((outer_finally, outer_exit)) = self.state.finally_stack.last_mut() {
                    let outer_finally = *outer_finally;
                    outer_exit.throws = true;
                    if !routed_to_outer {
                        self.state
                            .add_edge(tail, outer_finally, EdgeKind::Unconditional);
                    }
                } else {
                    self.state
                        .add_edge(tail, self.state.exit_id, EdgeKind::Exception);
                }
            }
            if any_normal_path {
                self.state
                    .add_edge(tail, exit.fall_through_target, EdgeKind::Unconditional);
            }
        }
        self.outputs[output] = if finally_tail.is_some() && any_normal_path {
            Some(exit.fall_through_target)
        } else {
            None
        };
    }
}

/// Lay out a straight-line sequence of statements, branching out as
/// needed for control-flow primitives.
///
/// Returns the id of the block that fall-through reaches, or `None` if
/// flow is terminated by a return/break/continue/throw before the end of
/// the sequence.
fn build_block_sequence(
    state: &mut CFGBuildState,
    statements: Vec<&UASTNode>,
    current_id: usize,
) -> Option<usize> {
    let mut machine = BuildMachine::new(state);
    machine.push_sequence(statements, 0, current_id, 0);
    machine.run();
    machine.outputs[0]
}
// --- UAST-shape helpers -------------------------------------------------

/// Find every `FunctionDecl` / `MethodDecl` recursively.
///
/// The top-level module body is added as an implicit callable so
/// module-level control flow gets analyzed too. Bodies borrow the original
/// UAST nodes; CFG blocks clone statements only after preserving any
/// anonymous node's original key.
struct CallableBody<'a> {
    label: String,
    statements: Vec<&'a UASTNode>,
    params: Vec<&'a UASTNode>,
}

fn collect_callable_bodies(root: &UASTNode) -> Vec<CallableBody<'_>> {
    let mut found = Vec::new();
    let mut stack: Vec<&UASTNode> = vec![root];
    while let Some(node) = stack.pop() {
        if matches!(node.kind.as_str(), "FunctionDecl" | "MethodDecl") {
            found.push(CallableBody {
                label: node.kind.clone(),
                statements: function_body(node),
                params: callable_params(node),
            });
            continue; // don't descend into nested defs — nested counted separately
        }
        stack.extend(node.children.iter().rev());
    }

    if root.kind == "File" {
        // Module-level top: everything not nested inside a callable.
        //
        // Emptiness is tested on the *unwrapped statements*, not on the
        // raw children — issue #230. A file can have module-level
        // children that contain no statement at all (Go's `package`
        // clause, Go/JS `import`, Python bare `import`, a C++
        // `#include`), and gating on the raw list gave those files an
        // extra empty callable worth one block and two edges, inflating
        // `cfg.cyclomatic` by exactly 1 relative to the same program in
        // a language without a module preamble.
        let module_children = root
            .children
            .iter()
            .filter(|c| {
                !matches!(c.kind.as_str(), "FunctionDecl" | "MethodDecl" | "TypeDecl")
                    && !matches!(c.native.node_kind.as_str(), "const_item" | "static_item")
            })
            .collect::<Vec<_>>();
        let statements = unwrap_to_statements(module_children);
        if !statements.is_empty() {
            found.push(CallableBody {
                label: "FunctionDecl".to_string(),
                statements,
                params: Vec::new(),
            });
        }
    }

    found
}

/// Extract parameter UAST nodes from a `FunctionDecl` or `MethodDecl` across
/// all supported languages (Rust, TS, JS, Python, Go, C++).
fn callable_params(callable: &UASTNode) -> Vec<&UASTNode> {
    let mut params = Vec::new();
    let is_go_method = callable.native.node_kind == "method_declaration";
    let mut param_lists_seen = 0usize;
    let max_param_lists = if is_go_method { 2 } else { 1 };

    for child in &callable.children {
        if is_block_container(child) {
            break;
        }
        if is_param_list(child) {
            if param_lists_seen < max_param_lists {
                collect_params_from_list(child, &mut params);
                param_lists_seen += 1;
            }
            continue;
        }
        // C++ nests `parameter_list` inside `function_declarator` (possibly
        // wrapped in `pointer_declarator` / `reference_declarator`).
        if matches!(
            child.native.node_kind.as_str(),
            "function_declarator" | "pointer_declarator" | "reference_declarator"
        ) {
            if let Some(list) = find_nested_param_list(child) {
                collect_params_from_list(list, &mut params);
            }
            continue;
        }
        // JS/TS single-parameter arrow functions (`x => x + 1`) place the
        // parameter directly as a child before the body, with no ParamList.
        if callable.native.node_kind == "arrow_function"
            && matches!(child.kind.as_str(), "Identifier" | "Pattern" | "Param")
        {
            params.push(child);
        }
    }
    params
}

fn is_param_list(node: &UASTNode) -> bool {
    node.kind == "ParamList"
        || matches!(
            node.native.node_kind.as_str(),
            "parameters" | "formal_parameters" | "parameter_list"
        )
}

fn find_nested_param_list(node: &UASTNode) -> Option<&UASTNode> {
    let mut stack = vec![node];
    while let Some(current) = stack.pop() {
        if is_param_list(current) {
            return Some(current);
        }
        if matches!(
            current.native.node_kind.as_str(),
            "function_declarator" | "pointer_declarator" | "reference_declarator"
        ) {
            stack.extend(current.children.iter().rev());
        }
    }
    None
}

fn collect_params_from_list<'a>(list: &'a UASTNode, out: &mut Vec<&'a UASTNode>) {
    for child in &list.children {
        if child.kind == "Comment" {
            continue;
        }
        if child.kind == "Param"
            || matches!(child.kind.as_str(), "Identifier" | "Pattern")
            || matches!(
                child.native.node_kind.as_str(),
                "parameter"
                    | "self_parameter"
                    | "variadic_parameter"
                    | "required_parameter"
                    | "optional_parameter"
                    | "parameter_declaration"
                    | "variadic_parameter_declaration"
                    | "optional_parameter_declaration"
                    | "typed_parameter"
                    | "default_parameter"
                    | "typed_default_parameter"
                    | "list_splat_pattern"
                    | "dictionary_splat_pattern"
            )
        {
            out.push(child);
        }
    }
}

const STATEMENT_KINDS: &[&str] = &[
    "IfStmt",
    "ForStmt",
    "WhileStmt",
    "MatchStmt",
    "TryStmt",
    "CatchClause",
    "FinallyClause",
    "ReturnStmt",
    "BreakStmt",
    "ContinueStmt",
    "ThrowStmt",
    "ExprStmt",
    "AssignExpr",
    "CallExpr",
    "VarDecl",
];

/// Whether `node` is a switch/match case arm (canonical `CaseClause` across all
/// supported mappers).
fn is_case_arm(node: &UASTNode) -> bool {
    node.kind == "CaseClause"
}

/// Transparent wrapper containers that are not themselves `BlockStmt`
/// (e.g. `else_clause`/`elif_clause`, Go's `statement_list`, plus `"block"`/`"suite"`
/// fallback for manually constructed `Unknown` test nodes).
const BLOCK_WRAPPER_NATIVE_KINDS: &[&str] = &[
    "block",
    "suite",
    "else_clause",
    "elif_clause",
    "statement_list", // Go wraps a `block`'s statements one level deeper
];

fn is_block_container(node: &UASTNode) -> bool {
    node.kind == "BlockStmt"
        || (node.kind == "Unknown"
            && BLOCK_WRAPPER_NATIVE_KINDS.contains(&node.native.node_kind.as_str()))
}

/// Flatten a child list, descending into block-shaped `Unknown` nodes, to
/// yield the statement-level UAST nodes contained within.
///
/// A "statement" is any UAST node whose `kind` is in
/// [`STATEMENT_KINDS`]. Identifiers, parameters and similar
/// non-statement nodes are skipped.
fn rust_tail_expr(block: &UASTNode) -> Option<&UASTNode> {
    if block.lang != "rust" || block.kind != "BlockStmt" {
        return None;
    }
    let last = block.children.iter().rev().find(|c| c.kind != "Comment")?;
    if STATEMENT_KINDS.contains(&last.kind.as_str()) || is_block_container(last) {
        return None;
    }
    Some(last)
}

fn unwrap_to_statements<'a>(nodes: impl IntoIterator<Item = &'a UASTNode>) -> Vec<&'a UASTNode> {
    let mut out = Vec::new();
    let mut tail_exprs: std::collections::HashSet<*const UASTNode> =
        std::collections::HashSet::new();
    let mut stack: Vec<&UASTNode> = nodes.into_iter().collect();
    stack.reverse();
    while let Some(child) = stack.pop() {
        if STATEMENT_KINDS.contains(&child.kind.as_str())
            || tail_exprs.contains(&(child as *const UASTNode))
        {
            out.push(child);
        } else if is_block_container(child) {
            if let Some(tail) = rust_tail_expr(child) {
                tail_exprs.insert(tail as *const UASTNode);
            }
            stack.extend(child.children.iter().rev());
        }
    }
    out
}

/// Statements that constitute the body of a function/method.
fn function_body(callable_node: &UASTNode) -> Vec<&UASTNode> {
    unwrap_to_statements(&callable_node.children)
}

/// Return `(then_statements, else_statements)` for an `IfStmt`.
///
/// The then-block is located by *kind* (the first block-container
/// child), not by a fixed position — the children preceding it vary by
/// grammar and aren't otherwise meaningful here: a bare predicate (most
/// grammars), a predicate plus an init-clause (Go's `if x := f(); cond
/// {}`, C++17's `if (init; cond) {}`), or a predicate with an
/// intervening comment. Everything after the then-block is
/// else-content, one level of unwrapping happening via
/// [`unwrap_to_statements`] either way:
///
/// - Python / JS wrap it in an explicit `else_clause` / `elif_clause`
///   node, whose own children are the actual else statements (or, for
///   `elif`, another predicate + body — multiple `elif` clauses are
///   intentionally flattened into one else-body bucket rather than
///   nested; this is an existing, accepted structural approximation).
/// - Go / C++ / Rust have no such wrapper: the child *is* either a plain
///   block (`else { ... }`) or a nested `if_statement` (`else if`).
fn if_branches(stmt: &UASTNode) -> (Vec<&UASTNode>, Vec<&UASTNode>) {
    let then_idx = stmt.children.iter().position(is_block_container);
    let Some(then_idx) = then_idx else {
        return (Vec::new(), Vec::new());
    };

    let then_body = unwrap_to_statements(std::iter::once(&stmt.children[then_idx]));
    let else_body = unwrap_to_statements(stmt.children[then_idx + 1..].iter());
    (then_body, else_body)
}

/// Extract loop-body statements, skipping test/iterator clauses.
///
/// The body is located by kind (the first block-container child), not
/// by position — a condition-less Go `for { }` has no leading
/// test/clause child at all, so the body is the *first* child rather
/// than "everything after the first child".
fn loop_body(stmt: &UASTNode) -> Vec<&UASTNode> {
    match stmt.children.iter().find(|c| is_block_container(c)) {
        Some(body) => unwrap_to_statements(std::iter::once(body)),
        None => Vec::new(),
    }
}
/// Parsed pieces of a `TryStmt`: body statements, handlers, optional `finally`.
struct TryParts<'a> {
    body: Vec<&'a UASTNode>,
    catches: Vec<&'a UASTNode>,
    finally_clause: Option<&'a UASTNode>,
}

fn try_parts(stmt: &UASTNode) -> TryParts<'_> {
    let mut body = Vec::new();
    let mut catches = Vec::new();
    let mut finally_clause = None;
    for child in &stmt.children {
        match child.kind.as_str() {
            "CatchClause" => catches.push(child),
            "FinallyClause" => finally_clause = Some(child),
            _ if is_block_container(child) && body.is_empty() => {
                body = unwrap_to_statements(std::iter::once(child));
            }
            _ => {}
        }
    }
    TryParts {
        body,
        catches,
        finally_clause,
    }
}

fn catch_body(catch: &UASTNode) -> Vec<&UASTNode> {
    match catch.children.iter().find(|c| is_block_container(c)) {
        Some(body) => unwrap_to_statements(std::iter::once(body)),
        None => Vec::new(),
    }
}

fn finally_body(finally: &UASTNode) -> Vec<&UASTNode> {
    match finally.children.iter().find(|c| is_block_container(c)) {
        Some(body) => unwrap_to_statements(std::iter::once(body)),
        None => Vec::new(),
    }
}

/// Extract case arms from a `MatchStmt`, one entry per arm.
///
/// Arms live in one of two shapes, both checked here:
/// - **Direct children** of the switch node — Go's `switch`/`select`
///   (both discriminant-carrying and discriminant-less) list their
///   `expression_case`/`default_case`/… arms directly.
/// - **Nested one level** inside a body container — Rust `match_block`,
///   Python `block`, JS `switch_body`, C++ `compound_statement` — whose
///   direct children are the arm nodes. The subject/discriminant and any
///   condition wrapper are skipped because they carry no arms.
///
/// Arm nodes are returned verbatim (never unwrapped into their statement
/// bodies) so `build_match` emits exactly one branch per arm; each arm's
/// own body is walked separately for nested decisions.
fn match_arms(stmt: &UASTNode) -> Vec<&UASTNode> {
    let direct: Vec<&UASTNode> = stmt.children.iter().filter(|c| is_case_arm(c)).collect();
    if !direct.is_empty() {
        return direct;
    }
    for node in &stmt.children {
        if !matches!(node.kind.as_str(), "BlockStmt" | "Unknown") {
            continue;
        }
        let nested: Vec<&UASTNode> = node.children.iter().filter(|c| is_case_arm(c)).collect();
        if !nested.is_empty() {
            return nested;
        }
    }
    Vec::new()
}

/// Number of case arms in a `MatchStmt`. Shared with the AST complexity
/// probe (`ast.max_function_complexity`) so it counts arms the same way the
/// CFG does — a k-way switch contributes k branches.
pub(crate) fn match_arm_count(stmt: &UASTNode) -> usize {
    match_arms(stmt).len()
}

/// Return child statements whose kind affects control flow.
///
/// Used to recurse into block-ish nodes whose UAST kind is generic
/// (`ExprStmt`, `Unknown`) so that nested decisions inside aren't
/// missed.
fn children_with_control_flow(node: &UASTNode) -> Vec<&UASTNode> {
    const RELEVANT_KINDS: &[&str] = &[
        "IfStmt",
        "ForStmt",
        "WhileStmt",
        "MatchStmt",
        "TryStmt",
        "CatchClause",
        "FinallyClause",
        "ReturnStmt",
        "BreakStmt",
        "ContinueStmt",
        "ThrowStmt",
    ];
    let mut found = Vec::new();
    let mut stack: Vec<&UASTNode> = node.children.iter().rev().collect();
    while let Some(child) = stack.pop() {
        if RELEVANT_KINDS.contains(&child.kind.as_str()) {
            found.push(child);
        } else {
            stack.extend(child.children.iter().rev());
        }
    }
    found
}
