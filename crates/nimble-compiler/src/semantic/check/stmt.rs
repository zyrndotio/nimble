//! Functions, statements and return-path analysis.
use super::Checker;
use crate::ast::*;
use crate::diagnostic::{Diagnostic, Span};
use crate::semantic::symbols::{Local, LocalKind};
use crate::semantic::types::Ty;

impl Checker<'_> {
    pub(super) fn function(&mut self, index: usize, function: &Function) {
        let signature = &self.env.functions[index];
        self.generics = signature.generics.clone();
        self.result = (signature.result.clone(), function.return_type.is_some());
        self.function = function.name.name.clone();
        let params = signature.params.clone();

        // Parameters and the top level of the body share one scope.
        self.scopes.push();
        for (param, ty) in function.params.iter().zip(params) {
            // Repeated parameters are already reported by `collect`.
            self.scopes.declare(
                &param.name.name,
                Local {
                    kind: LocalKind::Parameter,
                    ty,
                    span: param.name.span,
                },
            );
        }
        let gives = self.statements(&function.body);
        self.scopes.pop();

        let result = self.result.0.clone();
        if !gives && !matches!(result, Ty::Unit | Ty::Error) {
            let shown = self.show(&result);
            self.errors.push(
                Diagnostic::typing(
                    format!("`{}` must give `{shown}` on every path", self.function),
                    function.name.span,
                )
                .help("end the body with `give <value>`"),
            );
        }
        self.finish();
    }

    /// Returns true if control can never reach the end of these statements.
    fn statements(&mut self, block: &[Stmt]) -> bool {
        let mut leaves = false;
        for statement in block {
            leaves |= self.statement(statement);
        }
        leaves
    }

    fn block(&mut self, block: &[Stmt]) -> bool {
        self.scopes.push();
        let leaves = self.statements(block);
        self.scopes.pop();
        leaves
    }

    fn condition(&mut self, condition: &Expr) {
        let ty = self.expr(condition, Some(&Ty::Boolean)).ty;
        self.require(&Ty::Boolean, &ty, condition.span, "condition");
    }

    fn declare(&mut self, name: &Ident, kind: LocalKind, ty: Ty) {
        let local = Local {
            kind,
            ty,
            span: name.span,
        };
        if let Some(first) = self.scopes.declare(&name.name, local) {
            self.errors.push(
                Diagnostic::name(format!("duplicate variable `{}`", name.name), name.span)
                    .note("first declared here", first)
                    .help("assign to the existing `var`, or choose another name"),
            );
        }
    }

    /// Checks a binding's value and returns the type the name should have.
    pub(super) fn initializer(&mut self, binding: &Binding, annotation: Option<&Ty>) -> Ty {
        let found = self.expr(&binding.value, annotation).ty;
        match annotation {
            Some(expected) => {
                let context = format!("cannot initialize `{}`", binding.name.name);
                self.require(expected, &found, binding.value.span, &context);
                expected.clone()
            }
            None => found,
        }
    }

    fn statement(&mut self, statement: &Stmt) -> bool {
        match statement {
            Stmt::Binding(b) => {
                let generics = self.generics.clone();
                let annotation = b.ty.as_ref().map(|t| {
                    self.env
                        .resolve_type(t, &generics, b.name.span, self.errors)
                });
                let ty = self.initializer(b, annotation.as_ref());
                let kind = match b.kind {
                    BindingKind::Let => LocalKind::Let,
                    BindingKind::Var => LocalKind::Var,
                    BindingKind::Const => LocalKind::Const,
                };
                self.declare(&b.name, kind, ty);
                false
            }
            Stmt::Assign { target, value } => {
                self.assign(target, value);
                false
            }
            Stmt::Give(value, span) => {
                self.give(value.as_ref(), *span);
                true
            }
            Stmt::When {
                condition,
                then,
                otherwise,
            } => {
                self.condition(condition);
                let first = self.block(then);
                let second = otherwise.as_ref().is_some_and(|b| self.block(b));
                first && second
            }
            Stmt::While { condition, body } => {
                self.condition(condition);
                self.block(body);
                // There is no `break`, so `while true` never falls through.
                matches!(condition.kind, ExprKind::Bool(true))
            }
            Stmt::Each {
                name,
                iterable,
                body,
            } => {
                let ty = self.expr(iterable, None).ty;
                let element = match self.infer.shallow(&ty) {
                    Ty::Range(e) | Ty::List(e) | Ty::Array(e, _) => *e,
                    other => {
                        if other != Ty::Error {
                            let shown = self.show(&other);
                            self.type_error(
                                format!("cannot iterate over `{shown}`"),
                                iterable.span,
                            );
                        }
                        self.infer.poison(&other);
                        Ty::Error
                    }
                };
                self.scopes.push();
                self.declare(name, LocalKind::LoopVariable, element);
                self.block(body);
                self.scopes.pop();
                false
            }
            Stmt::Expr(e) => {
                self.expr(e, None);
                false
            }
        }
    }

    fn give(&mut self, value: Option<&Expr>, span: Span) {
        let (result, declared) = self.result.clone();
        match value {
            Some(value) if !declared => {
                self.expr(value, None);
                let message = format!(
                    "`{}` gives a value but declares no return type",
                    self.function
                );
                self.errors.push(
                    Diagnostic::typing(message, value.span).help("add `-> Type` to the function"),
                );
            }
            Some(value) => {
                let found = self.expr(value, Some(&result)).ty;
                self.require(&result, &found, value.span, "return type mismatch");
            }
            None => {
                if !matches!(result, Ty::Unit | Ty::Error) {
                    let shown = self.show(&result);
                    self.type_error(format!("`give` needs a value of type `{shown}`"), span);
                }
            }
        }
    }
}
