//! Static ownership and borrowing checks over resolved Nimble syntax.
//!
//! Name identity and expression types come from semantic analysis. This pass
//! never performs name lookup or type inference itself.
use crate::{
    ast::{self, Expr, ExprKind, Stmt, UnaryOp},
    diagnostic::{Diagnostic, Span},
    semantic::types::Ty,
    semantic::{AnalysisInfo, ResolvedIdentifier},
};
use std::collections::{HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
enum Life {
    Live,
    Moved(Span),
    MaybeMoved(Span),
}

#[derive(Debug, Clone)]
struct Slot {
    name: String,
    ty: Ty,
    life: Life,
    reference_origin: Option<Span>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Loan {
    origin: Span,
    mutable: bool,
    at: Span,
    holder: Option<Span>,
    parent: Option<Span>,
}

#[derive(Debug, Clone, Default)]
struct State {
    slots: HashMap<Span, Slot>,
    loans: Vec<Loan>,
}

#[derive(Debug, Clone)]
struct Eval {
    ty: Ty,
    reference_origin: Option<Span>,
    pending_loan: Option<Loan>,
}

impl Eval {
    fn new(ty: Ty) -> Self {
        Self {
            ty,
            reference_origin: None,
            pending_loan: None,
        }
    }
}

/// Check ownership for a semantically valid program.
pub fn analyze(program: &ast::Program, info: &AnalysisInfo) -> Vec<Diagnostic> {
    let mut all = Vec::new();
    let summaries: HashMap<String, Option<usize>> = program
        .items
        .iter()
        .filter_map(|item| {
            let ast::ItemKind::Function(function) = &item.kind else {
                return None;
            };
            let signature = info
                .functions
                .iter()
                .find(|signature| signature.name == function.name.name)?;
            Some((
                function.name.name.clone(),
                returned_parameter(function, signature, info),
            ))
        })
        .collect();
    for global in &info.globals {
        if type_contains_reference(&global.ty, &info.types) {
            all.push(
                Diagnostic::typing(
                    "global values containing references are not supported by ownership analysis",
                    global.span,
                )
                .help("keep references inside function and block scopes"),
            );
        }
    }
    for item in &program.items {
        let ast::ItemKind::Function(function) = &item.kind else {
            continue;
        };
        let Some(signature) = info
            .functions
            .iter()
            .find(|sig| sig.name == function.name.name)
        else {
            continue;
        };
        for parameter in &signature.params {
            if !matches!(parameter.ty, Ty::Ref { .. })
                && contains_nested_reference(&parameter.ty, &info.types)
            {
                all.push(
                    Diagnostic::typing(
                        "function parameters containing nested references are not supported",
                        parameter.span,
                    )
                    .help("pass a direct reference parameter instead"),
                );
            }
        }
        if !matches!(signature.result, Ty::Ref { .. })
            && contains_nested_reference(&signature.result, &info.types)
        {
            all.push(
                Diagnostic::typing(
                    "function results containing nested references are not supported",
                    signature.span,
                )
                .help("return an owned value or one direct reference parameter"),
            );
        }
        let mut checker = FunctionChecker {
            info,
            diagnostics: Vec::new(),
            scopes: vec![Vec::new()],
            function_result: signature.result.clone(),
            parameter_spans: signature
                .params
                .iter()
                .filter(|p| matches!(p.ty, Ty::Ref { .. }))
                .map(|p| p.span)
                .collect(),
            borrow_context: 0,
            return_origins: &summaries,
        };
        let mut state = State::default();
        for parameter in &signature.params {
            state.slots.insert(
                parameter.span,
                Slot {
                    name: parameter.name.clone(),
                    ty: parameter.ty.clone(),
                    life: Life::Live,
                    reference_origin: if matches!(parameter.ty, Ty::Ref { .. }) {
                        Some(parameter.span)
                    } else {
                        None
                    },
                },
            );
            checker.scopes[0].push(parameter.span);
        }
        checker.block(&function.body, &mut state, false);
        checker.end_scope(&mut state, 0, function.name.span);
        all.extend(checker.diagnostics);
    }
    all.sort_by_key(|d| d.span.start);
    all.dedup_by(|a, b| a.span == b.span && a.message == b.message);
    all
}

struct FunctionChecker<'a> {
    info: &'a AnalysisInfo,
    diagnostics: Vec<Diagnostic>,
    scopes: Vec<Vec<Span>>,
    function_result: Ty,
    parameter_spans: Vec<Span>,
    borrow_context: usize,
    return_origins: &'a HashMap<String, Option<usize>>,
}

impl FunctionChecker<'_> {
    fn ty(&self, expr: &Expr) -> Ty {
        self.info
            .expression_types
            .get(&expr.span)
            .cloned()
            .unwrap_or(Ty::Error)
    }

    fn local_id(&self, name: &ast::Ident) -> Option<Span> {
        match self.info.resolved_names.get(&name.span) {
            Some(ResolvedIdentifier::Local(declaration)) => Some(*declaration),
            _ => None,
        }
    }

    fn report(
        &mut self,
        message: impl Into<String>,
        span: Span,
        note: Option<(String, Span)>,
        help: Option<&str>,
    ) {
        let mut diagnostic = Diagnostic::typing(message, span);
        if let Some((message, span)) = note {
            diagnostic = diagnostic.note(message, span);
        }
        if let Some(help) = help {
            diagnostic = diagnostic.help(help);
        }
        self.diagnostics.push(diagnostic);
    }

    fn block(&mut self, statements: &[Stmt], state: &mut State, nested: bool) -> bool {
        if nested {
            self.scopes.push(Vec::new());
        }
        let scope_index = self.scopes.len() - 1;
        let mut terminates = false;
        for statement in statements {
            if !terminates {
                terminates = self.statement(statement, state);
            }
        }
        if nested {
            self.end_scope(
                state,
                scope_index,
                statements.last().map_or(Span::new(0, 0), stmt_span),
            );
            self.scopes.pop();
        }
        terminates
    }

    fn statement(&mut self, statement: &Stmt, state: &mut State) -> bool {
        match statement {
            Stmt::Binding(binding) => {
                let evaluated = self.expr(&binding.value, state);
                if matches!(evaluated.ty, Ty::Ref { .. }) && evaluated.pending_loan.is_none() {
                    if let Some(origin) = evaluated.reference_origin {
                        state.loans.push(Loan {
                            origin,
                            mutable: matches!(evaluated.ty, Ty::Ref { mutable: true, .. }),
                            at: binding.value.span,
                            holder: Some(binding.name.span),
                            parent: reference_owner(&binding.value, self.info),
                        });
                    }
                }
                if let Some(mut loan) = evaluated.pending_loan {
                    state.loans.retain(|current| current != &loan);
                    loan.holder = Some(binding.name.span);
                    state.loans.push(loan);
                }
                let origin = evaluated.reference_origin.or_else(|| {
                    state
                        .loans
                        .iter()
                        .find(|l| l.holder == Some(binding.name.span))
                        .map(|l| l.origin)
                });
                state.slots.insert(
                    binding.name.span,
                    Slot {
                        name: binding.name.name.clone(),
                        ty: evaluated.ty,
                        life: Life::Live,
                        reference_origin: origin,
                    },
                );
                self.scopes.last_mut().unwrap().push(binding.name.span);
                false
            }
            Stmt::Assign { target, value } => {
                let evaluated = self.expr(value, state);
                match &target.kind {
                    ExprKind::Name(name) => {
                        if let Some(id) = self.local_id(name) {
                            self.check_direct_access(
                                id,
                                target.span,
                                Access::Reinitialize,
                                None,
                                state,
                            );
                            if let Some(slot) = state.slots.get_mut(&id) {
                                slot.life = Life::Live;
                                if matches!(slot.ty, Ty::Ref { .. }) {
                                    state.loans.retain(|loan| loan.holder != Some(id));
                                    if let Some(pending) = &evaluated.pending_loan {
                                        state.loans.retain(|loan| loan != pending);
                                    }
                                    slot.reference_origin = evaluated.reference_origin;
                                    if let Some(mut loan) = evaluated.pending_loan.clone() {
                                        loan.holder = Some(id);
                                        state.loans.push(loan);
                                    } else if let Some(origin) = evaluated.reference_origin {
                                        state.loans.push(Loan {
                                            origin,
                                            mutable: matches!(
                                                slot.ty,
                                                Ty::Ref { mutable: true, .. }
                                            ),
                                            at: value.span,
                                            holder: Some(id),
                                            parent: reference_owner(value, self.info),
                                        });
                                    }
                                }
                            }
                        } else if let Some(ResolvedIdentifier::Global(index)) =
                            self.info.resolved_names.get(&name.span)
                        {
                            if self.info.globals.get(*index).is_some_and(|global| {
                                type_contains_reference(&global.ty, &self.info.types)
                            }) {
                                self.report("assigning references to global storage is not supported", value.span, None, Some("references cannot be stored beyond their checked local scope"));
                            }
                        }
                    }
                    ExprKind::Unary {
                        op: UnaryOp::Deref,
                        operand,
                    } => {
                        let owner = reference_owner(operand, self.info);
                        if let Some(owner) = owner {
                            self.check_direct_access(owner, target.span, Access::Read, None, state);
                        }
                        let origin = self.reference_origin(operand, state);
                        if let Some(origin) = origin {
                            self.check_direct_access(
                                origin,
                                target.span,
                                Access::Write,
                                owner,
                                state,
                            );
                        }
                    }
                    ExprKind::Field { object, .. } | ExprKind::Index { object, .. } => {
                        let object_is_reference = matches!(self.ty(object), Ty::Ref { .. });
                        let reference_value =
                            object_is_reference.then(|| self.borrowed_expr(object, state));
                        let origin = reference_value
                            .as_ref()
                            .and_then(|value| value.reference_origin)
                            .or_else(|| self.place_root(object, state));
                        let through = reference_owner(object, self.info).or_else(|| {
                            reference_value
                                .as_ref()
                                .and_then(|value| value.pending_loan.as_ref().map(|loan| loan.at))
                        });
                        if let Some(origin) = origin {
                            self.check_direct_access(
                                origin,
                                target.span,
                                Access::Write,
                                through,
                                state,
                            );
                        }
                        if let Some(loan) = reference_value.and_then(|value| value.pending_loan) {
                            state.loans.retain(|current| current != &loan);
                        }
                    }
                    _ => {}
                }
                false
            }
            Stmt::Give(value, span) => {
                if let Some(value) = value {
                    let evaluated = self.expr(value, state);
                    if matches!(self.function_result, Ty::Ref { .. }) {
                        let origin = evaluated
                            .reference_origin
                            .or_else(|| evaluated.pending_loan.as_ref().map(|loan| loan.origin));
                        let valid_parameter = evaluated.pending_loan.is_none()
                            && origin.is_some_and(|origin| self.parameter_spans.contains(&origin));
                        if !valid_parameter {
                            let (message, note) = origin.and_then(|id| state.slots.get(&id).map(|_| (format!("reference to `{}` cannot escape this function", id.start), Some(("referenced value is local to this function".to_string(), id))))).unwrap_or_else(|| ("cannot prove that the returned reference outlives its referent".into(), None));
                            self.report(message, value.span, note, Some("return a reference parameter; references to local values cannot escape"));
                        }
                    }
                } else if !matches!(self.function_result, Ty::Unit) {
                }
                let _ = span;
                true
            }
            Stmt::When {
                condition,
                then,
                otherwise,
            } => {
                self.expr(condition, state);
                let incoming = state.clone();
                let mut yes = incoming.clone();
                let yes_returns = self.block(then, &mut yes, true);
                let mut no = incoming.clone();
                let no_returns = if let Some(otherwise) = otherwise {
                    self.block(otherwise, &mut no, true)
                } else {
                    false
                };
                match (yes_returns, no_returns) {
                    (true, true) => true,
                    (true, false) => {
                        *state = no;
                        false
                    }
                    (false, true) => {
                        *state = yes;
                        false
                    }
                    (false, false) => {
                        *state = join(incoming, yes, no);
                        false
                    }
                }
            }
            Stmt::While { condition, body } => {
                if matches!(condition.kind, ExprKind::Bool(false)) {
                    self.expr(condition, state);
                    return false;
                }
                let entry = state.clone();
                let mut head = entry.clone();
                for _ in 0..=state.slots.len() {
                    self.expr(condition, &mut head);
                    let mut back = head.clone();
                    self.block(body, &mut back, true);
                    let next = join(entry.clone(), head.clone(), back);
                    if states_equivalent(&next, &head) {
                        head = next;
                        break;
                    }
                    head = next;
                }
                *state = head;
                matches!(condition.kind, ExprKind::Bool(true))
            }
            Stmt::Each {
                name,
                iterable,
                body,
            } => {
                let value = self.expr(iterable, state);
                let loop_id = name.span;
                let element_ty = match value.ty {
                    Ty::Range(inner) | Ty::List(inner) | Ty::Array(inner, _) => *inner,
                    _ => Ty::Error,
                };
                let before = state.clone();
                self.scopes.push(vec![loop_id]);
                state.slots.insert(
                    loop_id,
                    Slot {
                        name: name.name.clone(),
                        ty: element_ty,
                        life: Life::Live,
                        reference_origin: None,
                    },
                );
                self.block(body, state, true);
                self.end_scope(state, self.scopes.len() - 1, name.span);
                self.scopes.pop();
                *state = join(before.clone(), before, state.clone());
                false
            }
            Stmt::Expr(expr) => {
                self.expr(expr, state);
                false
            }
        }
    }

    fn expr(&mut self, expr: &Expr, state: &mut State) -> Eval {
        match &expr.kind {
            ExprKind::Name(name) => {
                let ty = self.ty(expr);
                if let Some(id) = self.local_id(name) {
                    let ref_origin = state.slots.get(&id).and_then(|slot| slot.reference_origin);
                    if !is_copy(&ty) {
                        if let Some(origin) = ref_origin {
                            self.check_direct_access(
                                origin,
                                expr.span,
                                Access::Move,
                                Some(id),
                                state,
                            );
                        }
                    }
                    self.check_direct_access(
                        id,
                        expr.span,
                        if is_copy(&ty) || self.borrow_context > 0 {
                            Access::Read
                        } else {
                            Access::Move
                        },
                        None,
                        state,
                    );
                    if !is_copy(&ty) && self.borrow_context == 0 {
                        if let Some(slot) = state.slots.get_mut(&id) {
                            slot.life = Life::Moved(expr.span);
                        }
                        state.loans.retain(|loan| loan.holder != Some(id));
                    }
                    let mut out = Eval::new(ty);
                    out.reference_origin = ref_origin;
                    out
                } else {
                    if let Some(ResolvedIdentifier::Global(index)) =
                        self.info.resolved_names.get(&name.span)
                    {
                        if !is_copy(&ty) && self.borrow_context == 0 {
                            let global = &self.info.globals[*index];
                            self.report(
                                "moving a non-Copy global value is not supported",
                                expr.span,
                                Some(("global is declared here".into(), global.span)),
                                Some("use an explicit borrow within a checked function scope"),
                            );
                        }
                    }
                    Eval::new(ty)
                }
            }
            ExprKind::Unary {
                op: UnaryOp::Borrow | UnaryOp::BorrowMut,
                operand,
            } => {
                let mutable = matches!(
                    expr.kind,
                    ExprKind::Unary {
                        op: UnaryOp::BorrowMut,
                        ..
                    }
                );
                let Some(origin) = self.place_root(operand, state) else {
                    if let ExprKind::Name(name) = &operand.kind {
                        if matches!(
                            self.info.resolved_names.get(&name.span),
                            Some(ResolvedIdentifier::Global(_))
                        ) {
                            self.report(
                                "borrowing global storage is not supported yet",
                                expr.span,
                                None,
                                Some("borrow a local or parameter instead"),
                            );
                        }
                    }
                    return Eval::new(self.ty(expr));
                };
                let through = reference_owner(operand, self.info);
                self.check_direct_access(
                    origin,
                    expr.span,
                    if mutable {
                        Access::BorrowMut
                    } else {
                        Access::BorrowShared
                    },
                    through,
                    state,
                );
                let loan = Loan {
                    origin,
                    mutable,
                    at: expr.span,
                    holder: None,
                    parent: through,
                };
                state.loans.push(loan.clone());
                let mut out = Eval::new(self.ty(expr));
                out.reference_origin = Some(origin);
                out.pending_loan = Some(loan);
                out
            }
            ExprKind::Unary {
                op: UnaryOp::Deref,
                operand,
            } => {
                let evaluated_reference = self.borrowed_expr(operand, state);
                let origin = self
                    .reference_origin(operand, state)
                    .or(evaluated_reference.reference_origin);
                let owner = reference_owner(operand, self.info).or_else(|| {
                    evaluated_reference
                        .pending_loan
                        .as_ref()
                        .map(|loan| loan.at)
                });
                if let Some(origin) = origin {
                    self.check_direct_access(origin, expr.span, Access::Read, owner, state);
                    let ty = self.ty(expr);
                    if !is_copy(&ty) {
                        self.report(
                            "cannot move a non-Copy value out through a reference",
                            expr.span,
                            None,
                            Some("use a Copy field or keep the value behind the reference"),
                        );
                    }
                }
                if let Some(loan) = evaluated_reference.pending_loan {
                    state.loans.retain(|current| current != &loan);
                }
                Eval::new(self.ty(expr))
            }
            ExprKind::Unary { operand, .. } => {
                let value = self.expr(operand, state);
                Eval::new(self.ty(expr)).with_pending(value.pending_loan)
            }
            ExprKind::Binary { left, right, .. } => {
                self.expr(left, state);
                self.expr(right, state);
                Eval::new(self.ty(expr))
            }
            ExprKind::List(items) => {
                for item in items {
                    self.reject_nested_ref(item, state);
                }
                if type_contains_reference(&self.ty(expr), &self.info.types) {
                    self.report(
                        "collections containing references are not supported",
                        expr.span,
                        None,
                        Some("keep references in local bindings"),
                    );
                }
                Eval::new(self.ty(expr))
            }
            ExprKind::Map(entries) => {
                for (key, value) in entries {
                    self.reject_nested_ref(key, state);
                    self.reject_nested_ref(value, state);
                }
                if type_contains_reference(&self.ty(expr), &self.info.types) {
                    self.report(
                        "collections containing references are not supported",
                        expr.span,
                        None,
                        Some("keep references in local bindings"),
                    );
                }
                Eval::new(self.ty(expr))
            }
            ExprKind::Struct { fields, .. } => {
                for (_, value) in fields {
                    self.reject_nested_ref(value, state);
                }
                if type_contains_reference(&self.ty(expr), &self.info.types) {
                    self.report(
                        "aggregates containing references are not supported",
                        expr.span,
                        None,
                        Some("keep references in local bindings"),
                    );
                }
                Eval::new(self.ty(expr))
            }
            ExprKind::Range { start, end } => {
                self.expr(start, state);
                self.expr(end, state);
                Eval::new(self.ty(expr))
            }
            ExprKind::Call { callee, args, .. } => {
                let mut pending = Vec::new();
                let borrowed_call =
                    matches!(&callee.kind, ExprKind::Field { field, .. } if field.name == "write");
                let resolved_function = match &callee.kind {
                    ExprKind::Name(name) => match self.info.resolved_names.get(&name.span) {
                        Some(ResolvedIdentifier::Function(index)) => {
                            self.info.functions.get(*index)
                        }
                        _ => None,
                    },
                    _ => None,
                };
                let function_name = match &callee.kind {
                    ExprKind::Name(name) => Some(name.name.as_str()),
                    _ => None,
                };
                let enum_constructor = matches!(&callee.kind, ExprKind::Field { .. })
                    && matches!(self.ty(callee), Ty::Named(_, _));
                let mut argument_values = Vec::with_capacity(args.len());
                for (index, arg) in args.iter().enumerate() {
                    if let Some(parameter) = resolved_function.and_then(|f| f.params.get(index)) {
                        if matches!(parameter.ty, Ty::Ref { .. })
                            && !matches!(
                                arg.kind,
                                ExprKind::Unary {
                                    op: UnaryOp::Borrow | UnaryOp::BorrowMut,
                                    ..
                                } | ExprKind::Name(_)
                            )
                        {
                            self.report(
                                "reference argument must be an explicit borrow or reference",
                                arg.span,
                                None,
                                Some("use `&value` or pass an existing reference"),
                            );
                        }
                    }
                    let expects_reference = resolved_function
                        .and_then(|function| function.params.get(index))
                        .is_some_and(|parameter| matches!(parameter.ty, Ty::Ref { .. }));
                    let mut value = if borrowed_call || expects_reference {
                        self.borrowed_expr(arg, state)
                    } else {
                        self.expr(arg, state)
                    };
                    if let Some(parameter) = resolved_function.and_then(|f| f.params.get(index)) {
                        if let Ty::Ref { mutable, .. } = parameter.ty {
                            if value.pending_loan.is_none() {
                                if let Some(origin) = value.reference_origin {
                                    let owner = reference_owner(arg, self.info);
                                    self.check_direct_access(
                                        origin,
                                        arg.span,
                                        if mutable {
                                            Access::BorrowMut
                                        } else {
                                            Access::BorrowShared
                                        },
                                        owner,
                                        state,
                                    );
                                    let loan = Loan {
                                        origin,
                                        mutable,
                                        at: arg.span,
                                        holder: None,
                                        parent: owner,
                                    };
                                    state.loans.push(loan.clone());
                                    value.pending_loan = Some(loan);
                                }
                            }
                        }
                    }
                    if let Some(loan) = value.pending_loan.clone() {
                        pending.push(loan);
                    }
                    if enum_constructor && matches!(value.ty, Ty::Ref { .. }) {
                        self.report(
                            "references in enum payloads are not supported by ownership checking",
                            arg.span,
                            None,
                            None,
                        );
                    }
                    argument_values.push(value);
                }
                let result = self.ty(expr);
                if enum_constructor && type_contains_reference(&result, &self.info.types) {
                    self.report(
                        "enum values containing references are not supported",
                        expr.span,
                        None,
                        Some("keep references in local bindings"),
                    );
                }
                let return_origin =
                    function_name.and_then(|name| self.return_origins.get(name).copied().flatten());
                let mut returned_loan = None;
                let mut returned_reference_origin = None;
                if matches!(result, Ty::Ref { .. }) {
                    if let Some(argument) =
                        return_origin.and_then(|index| argument_values.get(index))
                    {
                        returned_reference_origin = argument
                            .reference_origin
                            .or_else(|| argument.pending_loan.as_ref().map(|loan| loan.origin));
                        returned_loan = argument.pending_loan.clone();
                    }
                    if returned_reference_origin.is_none() {
                        self.report(
                            "cannot prove the lifetime of this returned reference",
                            expr.span,
                            None,
                            Some("return references directly from a reference parameter"),
                        );
                    }
                    if matches!(result, Ty::Ref { mutable: true, .. }) {
                        if let Some(argument) = return_origin.and_then(|index| args.get(index)) {
                            if let ExprKind::Name(name) = &argument.kind {
                                if let Some(id) = self.local_id(name) {
                                    if let Some(slot) = state.slots.get_mut(&id) {
                                        slot.life = Life::Moved(argument.span);
                                    }
                                    state.loans.retain(|loan| loan.holder != Some(id));
                                }
                            }
                        }
                    }
                }
                state
                    .loans
                    .retain(|loan| !pending.contains(loan) || returned_loan.as_ref() == Some(loan));
                let mut output = Eval::new(result);
                output.reference_origin = returned_reference_origin;
                output.pending_loan = returned_loan;
                output
            }
            ExprKind::Field { object, .. } => {
                let field_ty = self.ty(expr);
                let through_reference = matches!(self.ty(object), Ty::Ref { .. });
                let reference_value = through_reference.then(|| self.borrowed_expr(object, state));
                let root = reference_value
                    .as_ref()
                    .and_then(|value| value.reference_origin)
                    .or_else(|| self.place_root(object, state));
                let through = reference_owner(object, self.info).or_else(|| {
                    reference_value
                        .as_ref()
                        .and_then(|value| value.pending_loan.as_ref().map(|loan| loan.at))
                });
                if let Some(root) = root {
                    self.check_direct_access(
                        root,
                        expr.span,
                        if is_copy(&field_ty) || self.borrow_context > 0 || through_reference {
                            Access::Read
                        } else {
                            Access::Move
                        },
                        through,
                        state,
                    );
                    if !is_copy(&field_ty) && self.borrow_context == 0 && through_reference {
                        self.report(
                            "cannot move a non-Copy field out through a reference",
                            expr.span,
                            None,
                            Some("use the field through the reference without storing it"),
                        );
                    } else if !is_copy(&field_ty) && self.borrow_context == 0 {
                        self.consume(root, expr.span, state);
                    }
                } else {
                    self.expr(object, state);
                }
                if let Some(loan) = reference_value.and_then(|value| value.pending_loan) {
                    state.loans.retain(|current| current != &loan);
                }
                let mut result = Eval::new(field_ty.clone());
                if matches!(field_ty, Ty::Ref { .. }) {
                    result.reference_origin = self.reference_origin(object, state);
                }
                result
            }
            ExprKind::Index { object, index } => {
                self.expr(index, state);
                let item_ty = self.ty(expr);
                let through_reference = matches!(self.ty(object), Ty::Ref { .. });
                let reference_value = through_reference.then(|| self.borrowed_expr(object, state));
                let root = reference_value
                    .as_ref()
                    .and_then(|value| value.reference_origin)
                    .or_else(|| self.place_root(object, state));
                let through = reference_owner(object, self.info).or_else(|| {
                    reference_value
                        .as_ref()
                        .and_then(|value| value.pending_loan.as_ref().map(|loan| loan.at))
                });
                if let Some(root) = root {
                    self.check_direct_access(
                        root,
                        expr.span,
                        if is_copy(&item_ty) || self.borrow_context > 0 || through_reference {
                            Access::Read
                        } else {
                            Access::Move
                        },
                        through,
                        state,
                    );
                    if !is_copy(&item_ty) && self.borrow_context == 0 && through_reference {
                        self.report(
                            "cannot move a non-Copy element out through a reference",
                            expr.span,
                            None,
                            Some("use a Copy element or keep access through the reference"),
                        );
                    } else if !is_copy(&item_ty) && self.borrow_context == 0 {
                        self.consume(root, expr.span, state);
                    }
                } else {
                    self.expr(object, state);
                }
                if let Some(loan) = reference_value.and_then(|value| value.pending_loan) {
                    state.loans.retain(|current| current != &loan);
                }
                Eval::new(item_ty)
            }
            ExprKind::Str(parts) => {
                for part in parts {
                    if let ast::StringPart::Expr(inner) = part {
                        self.borrowed_expr(inner, state);
                    }
                }
                Eval::new(self.ty(expr))
            }
            ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Bool(_) | ExprKind::Char(_) => {
                Eval::new(self.ty(expr))
            }
            ExprKind::Try(inner) => {
                self.expr(inner, state);
                Eval::new(self.ty(expr))
            }
        }
    }

    fn reject_nested_ref(&mut self, expr: &Expr, state: &mut State) {
        let value = self.expr(expr, state);
        if type_contains_reference(&value.ty, &self.info.types) {
            self.report(
                "references stored inside aggregates are not supported yet",
                expr.span,
                None,
                Some("bind the reference to a local instead"),
            );
        }
        if let Some(loan) = value.pending_loan {
            state.loans.retain(|current| current != &loan);
        }
    }

    fn borrowed_expr(&mut self, expr: &Expr, state: &mut State) -> Eval {
        self.borrow_context += 1;
        let value = self.expr(expr, state);
        self.borrow_context -= 1;
        value
    }

    fn place_root(&self, expr: &Expr, state: &State) -> Option<Span> {
        match &expr.kind {
            ExprKind::Name(name) => self.local_id(name),
            ExprKind::Unary {
                op: UnaryOp::Deref,
                operand,
            } => self
                .reference_origin(operand, state)
                .or_else(|| reference_owner(operand, self.info)),
            ExprKind::Field { object, .. } | ExprKind::Index { object, .. } => {
                if matches!(self.ty(object), Ty::Ref { .. }) {
                    self.reference_origin(object, state)
                        .or_else(|| self.place_root(object, state))
                } else {
                    self.place_root(object, state)
                }
            }
            _ => None,
        }
    }

    fn reference_origin(&self, expr: &Expr, state: &State) -> Option<Span> {
        match &expr.kind {
            ExprKind::Unary {
                op: UnaryOp::Borrow | UnaryOp::BorrowMut,
                operand,
            } => self.place_root(operand, state),
            ExprKind::Name(name) => self
                .local_id(name)
                .and_then(|id| state.slots.get(&id).and_then(|slot| slot.reference_origin))
                .or_else(|| reference_owner(expr, self.info)),
            ExprKind::Field { object, .. } => self.reference_origin(object, state),
            _ => None,
        }
    }

    fn check_direct_access(
        &mut self,
        id: Span,
        at: Span,
        access: Access,
        through: Option<Span>,
        state: &State,
    ) {
        let Some(slot) = state.slots.get(&id) else {
            return;
        };
        match &slot.life {
            Life::Moved(move_at) if !matches!(access, Access::Reinitialize) => self.report(
                format!("use of moved value `{}`", slot.name),
                at,
                Some(("value was moved here".into(), *move_at)),
                Some("reinitialize the binding before using it"),
            ),
            Life::MaybeMoved(move_at) if !matches!(access, Access::Reinitialize) => self.report(
                format!(
                    "value `{}` may have been moved on another control-flow path",
                    slot.name
                ),
                at,
                Some(("move occurs on this path".into(), *move_at)),
                Some("reinitialize the value on every path before using it"),
            ),
            _ => {}
        }
        let mut permitted = HashSet::new();
        let mut pending = through.into_iter().collect::<Vec<_>>();
        while let Some(reference) = pending.pop() {
            if permitted.insert(reference) {
                pending.extend(
                    state
                        .loans
                        .iter()
                        .filter(|loan| loan.holder == Some(reference) || loan.at == reference)
                        .filter_map(|loan| loan.parent),
                );
            }
        }
        let relevant: Vec<_> = state
            .loans
            .iter()
            .filter(|loan| {
                loan.origin == id && !permitted.contains(&loan.holder.unwrap_or(loan.at))
            })
            .collect();
        let conflict = match access {
            Access::Read => relevant.iter().find(|loan| loan.mutable),
            Access::Move | Access::Write | Access::Reinitialize | Access::BorrowMut => {
                relevant.first()
            }
            Access::BorrowShared => relevant.iter().find(|loan| loan.mutable),
        };
        if let Some(loan) = conflict {
            let message = match access {
                Access::Move => "cannot move a value while it is borrowed",
                Access::Write | Access::Reinitialize => {
                    "cannot mutate a value while it is borrowed"
                }
                Access::BorrowMut => {
                    "cannot create a mutable borrow while another borrow is active"
                }
                Access::Read => "cannot access a value while it is mutably borrowed",
                Access::BorrowShared => {
                    "cannot create a shared borrow while a mutable borrow is active"
                }
            };
            self.report(
                message,
                at,
                Some((
                    if loan.mutable {
                        "mutable borrow is active here"
                    } else {
                        "borrow is active here"
                    }
                    .into(),
                    loan.at,
                )),
                Some("end the borrow's scope before accessing the value"),
            );
        }
    }

    fn consume(&mut self, id: Span, at: Span, state: &mut State) {
        if let Some(slot) = state.slots.get_mut(&id) {
            slot.life = Life::Moved(at);
        }
        state.loans.retain(|loan| loan.holder != Some(id));
    }

    fn end_scope(&mut self, state: &mut State, scope: usize, at: Span) {
        if scope >= self.scopes.len() {
            return;
        }
        let locals = self.scopes[scope].clone();
        for loan in &state.loans {
            if locals.contains(&loan.origin)
                && loan.holder.is_some_and(|holder| !locals.contains(&holder))
            {
                self.report(
                    "reference escapes the scope of its referent",
                    at,
                    Some(("referent is declared here".into(), loan.origin)),
                    Some("keep the reference inside the referent's scope"),
                );
            }
        }
        state.loans.retain(|loan| {
            !loan.holder.is_some_and(|holder| locals.contains(&holder))
                && !locals.contains(&loan.origin)
        });
        for local in locals {
            state.slots.remove(&local);
        }
        self.scopes[scope].clear();
    }
}

#[derive(Debug, Clone, Copy)]
enum Access {
    Read,
    Move,
    Write,
    Reinitialize,
    BorrowShared,
    BorrowMut,
}

impl Eval {
    fn with_pending(mut self, loan: Option<Loan>) -> Self {
        self.pending_loan = loan;
        self
    }
}

fn reference_owner(expr: &Expr, info: &AnalysisInfo) -> Option<Span> {
    match &expr.kind {
        ExprKind::Name(name) => match info.resolved_names.get(&name.span) {
            Some(ResolvedIdentifier::Local(id)) => Some(*id),
            _ => None,
        },
        ExprKind::Field { object, .. } | ExprKind::Index { object, .. } => {
            reference_owner(object, info)
        }
        ExprKind::Unary {
            op: UnaryOp::Deref,
            operand,
        } => reference_owner(operand, info),
        _ => None,
    }
}

fn is_copy(ty: &Ty) -> bool {
    matches!(
        ty,
        Ty::Integer | Ty::Float | Ty::Boolean | Ty::Character | Ty::Unit
    ) || matches!(ty, Ty::Ref { mutable: false, .. })
        || matches!(ty, Ty::Range(inner) if is_copy(inner))
}

fn type_contains_reference(ty: &Ty, types: &[crate::semantic::TypeInfo]) -> bool {
    type_contains_reference_inner(ty, types, &mut HashSet::new())
}

fn contains_nested_reference(ty: &Ty, types: &[crate::semantic::TypeInfo]) -> bool {
    match ty {
        Ty::Ref { inner, .. } => type_contains_reference(inner, types),
        _ => type_contains_reference(ty, types),
    }
}

fn type_contains_reference_inner(
    ty: &Ty,
    types: &[crate::semantic::TypeInfo],
    seen: &mut HashSet<usize>,
) -> bool {
    match ty {
        Ty::Ref { .. } => true,
        Ty::List(inner) | Ty::Array(inner, _) | Ty::Range(inner) => {
            type_contains_reference_inner(inner, types, seen)
        }
        Ty::Map(key, value) => {
            type_contains_reference_inner(key, types, seen)
                || type_contains_reference_inner(value, types, seen)
        }
        Ty::Named(id, arguments) => {
            if arguments
                .iter()
                .any(|argument| type_contains_reference_inner(argument, types, seen))
            {
                return true;
            }
            if !seen.insert(*id) {
                return false;
            }
            let Some(declaration) = types.get(*id) else {
                return false;
            };
            match &declaration.shape {
                crate::semantic::TypeShapeInfo::Struct(fields) => fields
                    .iter()
                    .any(|(_, field)| type_contains_reference_inner(field, types, seen)),
                crate::semantic::TypeShapeInfo::Enum(variants) => variants
                    .iter()
                    .flat_map(|(_, payload)| payload)
                    .any(|field| type_contains_reference_inner(field, types, seen)),
            }
        }
        _ => false,
    }
}

fn returned_parameter(
    function: &ast::Function,
    signature: &crate::semantic::FunctionInfo,
    info: &AnalysisInfo,
) -> Option<usize> {
    fn collect<'a>(block: &'a [Stmt], out: &mut Vec<&'a Expr>) {
        for statement in block {
            match statement {
                Stmt::Give(Some(value), _) => out.push(value),
                Stmt::When {
                    then, otherwise, ..
                } => {
                    collect(then, out);
                    if let Some(otherwise) = otherwise {
                        collect(otherwise, out);
                    }
                }
                Stmt::While { body, .. } | Stmt::Each { body, .. } => collect(body, out),
                _ => {}
            }
        }
    }
    if !matches!(signature.result, Ty::Ref { .. }) {
        return None;
    }
    let mut returns = Vec::new();
    collect(&function.body, &mut returns);
    let mut origin = None;
    for value in returns {
        let ExprKind::Name(name) = &value.kind else {
            return None;
        };
        let Some(ResolvedIdentifier::Local(declaration)) = info.resolved_names.get(&name.span)
        else {
            return None;
        };
        let index = signature.params.iter().position(|parameter| {
            parameter.span == *declaration && matches!(parameter.ty, Ty::Ref { .. })
        })?;
        if origin.is_some_and(|existing| existing != index) {
            return None;
        }
        origin = Some(index);
    }
    origin
}

fn join(base: State, left: State, right: State) -> State {
    let mut out = base;
    for (id, slot) in &mut out.slots {
        let l = left.slots.get(id).map(|s| &s.life).unwrap_or(&Life::Live);
        let r = right.slots.get(id).map(|s| &s.life).unwrap_or(&Life::Live);
        slot.life = match (l, r) {
            (Life::Live, Life::Live) => Life::Live,
            (Life::Moved(a), Life::Moved(b)) => {
                Life::Moved(if a.start <= b.start { *a } else { *b })
            }
            (Life::Moved(a), _)
            | (_, Life::Moved(a))
            | (Life::MaybeMoved(a), _)
            | (_, Life::MaybeMoved(a)) => Life::MaybeMoved(*a),
        };
        if slot.reference_origin.is_none() {
            slot.reference_origin = left
                .slots
                .get(id)
                .and_then(|s| s.reference_origin)
                .or_else(|| right.slots.get(id).and_then(|s| s.reference_origin));
        }
    }
    out.loans = left
        .loans
        .into_iter()
        .chain(right.loans)
        .collect::<HashSet<_>>()
        .into_iter()
        .collect();
    out
}

fn states_equivalent(left: &State, right: &State) -> bool {
    left.slots.len() == right.slots.len()
        && left.slots.iter().all(|(id, slot)| {
            right
                .slots
                .get(id)
                .is_some_and(|other| slot.life == other.life)
        })
        && left.loans.len() == right.loans.len()
}

fn stmt_span(stmt: &Stmt) -> Span {
    match stmt {
        Stmt::Binding(binding) => binding.name.span,
        Stmt::Assign { target, .. } => target.span,
        Stmt::Give(_, span) => *span,
        Stmt::When { condition, .. } | Stmt::While { condition, .. } => condition.span,
        Stmt::Each { name, .. } => name.span,
        Stmt::Expr(expr) => expr.span,
    }
}
