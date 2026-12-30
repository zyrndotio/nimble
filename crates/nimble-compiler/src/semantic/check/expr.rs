//! Expression resolution and typing.
use super::{Checker, Node, MAX_EXPR_DEPTH};
use crate::ast::*;
use crate::diagnostic::{Diagnostic, Span};
use crate::semantic::builtins;
use crate::semantic::collect::Shape;
use crate::semantic::symbols::{closest, Global, LocalKind};
use crate::semantic::types::Ty;

/// Whether an expression names storage that may be written.
#[derive(Debug, Clone)]
pub(super) enum Place {
    Mutable,
    /// A binding that may not be written, with the reason.
    ReadOnly(String),
    /// Behind a `&` reference. Unlike `ReadOnly`, this survives a later `&mut`.
    Shared,
    /// A temporary value.
    None,
    /// Already reported.
    Error,
}

const SHARED: &str = "it is behind a `&` reference";

pub(super) struct Typed {
    pub ty: Ty,
    pub place: Place,
}

fn value(ty: Ty) -> Typed {
    Typed {
        ty,
        place: Place::None,
    }
}

fn error() -> Typed {
    Typed {
        ty: Ty::Error,
        place: Place::Error,
    }
}

fn symbol(op: BinaryOp) -> &'static str {
    use BinaryOp::*;
    match op {
        Or => "||",
        And => "&&",
        Eq => "==",
        Ne => "!=",
        Lt => "<",
        Le => "<=",
        Gt => ">",
        Ge => ">=",
        Add => "+",
        Sub => "-",
        Mul => "*",
        Div => "/",
        Rem => "%",
    }
}

/// A callable signature: a function or an enum variant constructor.
struct Callable {
    name: String,
    generics: Vec<String>,
    params: Vec<Ty>,
    result: Ty,
}

impl Checker<'_> {
    /// Types `expr`. `hint` is the type the context wants; it guides inference
    /// but the caller is still responsible for requiring it.
    pub(super) fn expr(&mut self, expr: &Expr, hint: Option<&Ty>) -> Typed {
        if self.depth >= MAX_EXPR_DEPTH {
            if self.reported.insert(String::new()) {
                self.type_error("expression is too complex to check; split it up", expr.span);
            }
            return error();
        }
        self.depth += 1;
        let mut typed = self.expr_kind(expr, hint);
        self.depth -= 1;
        if self.infer.try_resolve(&typed.ty).is_none() {
            self.type_error("the type of this expression is too complex", expr.span);
            typed = error();
        }
        self.expression_types.push((expr.span, typed.ty.clone()));
        typed
    }

    fn expr_kind(&mut self, expr: &Expr, hint: Option<&Ty>) -> Typed {
        let span = expr.span;
        match &expr.kind {
            ExprKind::Int(n) => {
                if *n > i64::MAX as u64 {
                    self.type_error("integer literal does not fit in `Integer`", span);
                }
                value(Ty::Integer)
            }
            ExprKind::Float(_) => value(Ty::Float),
            ExprKind::Bool(_) => value(Ty::Boolean),
            ExprKind::Char(_) => value(Ty::Character),
            ExprKind::Str(parts) => {
                for part in parts {
                    if let StringPart::Expr(inner) = part {
                        let ty = self.expr(inner, None).ty;
                        self.require_displayable(&ty, inner.span);
                    }
                }
                value(Ty::Text)
            }
            ExprKind::Name(name) => self.name(name),
            ExprKind::List(items) => value(self.list(items, hint, span)),
            ExprKind::Map(entries) => value(self.map(entries, hint, span)),
            ExprKind::Struct { path, fields } => value(self.structure(path, fields, hint, span)),
            ExprKind::Unary { op, operand } => self.unary(*op, operand, hint, span),
            ExprKind::Binary { op, left, right } => {
                value(self.binary(*op, left, right, hint, span))
            }
            ExprKind::Range { start, end } => {
                for bound in [start, end] {
                    let ty = self.expr(bound, Some(&Ty::Integer)).ty;
                    self.require(&Ty::Integer, &ty, bound.span, "range bound");
                }
                value(Ty::Range(Box::new(Ty::Integer)))
            }
            ExprKind::Call {
                callee,
                type_args,
                args,
            } => value(self.call(callee, type_args, args, hint, span)),
            ExprKind::Field { object, field } => self.field(object, field, hint),
            ExprKind::Index { object, index } => self.index(object, index),
            ExprKind::Try(inner) => {
                let ty = self.expr(inner, None).ty;
                self.infer.poison(&ty);
                self.type_error("`?` is not supported by the type checker yet", span);
                error()
            }
        }
    }

    fn require_displayable(&mut self, ty: &Ty, span: Span) {
        let resolved = self.infer.resolve(ty);
        if matches!(resolved, Ty::Var(_)) {
            self.type_error("cannot infer this type yet; add an annotation", span);
            self.infer.poison(&resolved);
        } else if !builtins::displayable(&resolved) {
            let shown = self.show(&resolved);
            let mut e = Diagnostic::typing(
                format!("a value of type `{shown}` cannot be displayed"),
                span,
            );
            if matches!(resolved, Ty::Ref { .. }) {
                e = e.help("dereference it with `*`");
            }
            self.errors.push(e);
            self.infer.poison(&resolved);
        }
    }

    fn name(&mut self, name: &Ident) -> Typed {
        if let Some(local) = self.scopes.lookup(&name.name) {
            self.resolved_names
                .insert(name.span, super::ResolvedIdentifier::Local(local.span));
            let place = match local.kind {
                LocalKind::Var => Place::Mutable,
                kind => Place::ReadOnly(format!("`{}` is {}", name.name, kind.describe())),
            };
            return Typed {
                ty: local.ty.clone(),
                place,
            };
        }
        let what = match self.env.globals.get(&name.name) {
            Some(Global::Value(index)) => {
                if !self.function.is_empty() {
                    self.pure_candidate = false;
                }
                self.resolved_names
                    .insert(name.span, super::ResolvedIdentifier::Global(*index));
                self.uses.push(Node::Value(*index));
                let global = &self.env.values[*index];
                if self.graph_dependencies.is_some() && global.kind == BindingKind::Var {
                    self.type_error(
                        format!(
                            "derived expressions cannot read mutable global `{}`",
                            name.name
                        ),
                        name.span,
                    );
                }
                let place = match global.kind {
                    BindingKind::Var => Place::Mutable,
                    BindingKind::Let => {
                        Place::ReadOnly(format!("`{}` is a `let` binding", name.name))
                    }
                    BindingKind::Const => Place::ReadOnly(format!("`{}` is a constant", name.name)),
                };
                // Unset only inside a dependency cycle, which is already reported.
                return Typed {
                    ty: global.ty.clone().unwrap_or(Ty::Error),
                    place,
                };
            }
            Some(Global::GraphNode(index)) => {
                if !self.function.is_empty() && self.graph_dependencies.is_none() {
                    self.pure_candidate = false;
                }
                let node = &self.env.graph_nodes[*index];
                self.resolved_names
                    .insert(name.span, super::ResolvedIdentifier::GraphNode(*index));
                if self
                    .graph_dependencies
                    .as_ref()
                    .is_some_and(|dependencies| !dependencies.contains(index))
                {
                    self.errors.push(
                        Diagnostic::typing(
                            format!(
                                "derived expression reads undeclared dependency `{}`",
                                name.name
                            ),
                            name.span,
                        )
                        .help("add this graph cell to the `depends (...)` list"),
                    );
                }
                return Typed {
                    ty: node.ty.clone().unwrap_or(Ty::Error),
                    place: Place::ReadOnly(
                        "graph cells are not borrowable places; use `update` for state".to_string(),
                    ),
                };
            }
            Some(Global::Function(index)) => {
                self.resolved_names
                    .insert(name.span, super::ResolvedIdentifier::Function(*index));
                "a function; call it with `(...)`"
            }
            Some(Global::Type(index)) => {
                self.resolved_names
                    .insert(name.span, super::ResolvedIdentifier::Type(*index));
                "a type, not a value"
            }
            Some(Global::Module(true)) => {
                self.resolved_names
                    .insert(name.span, super::ResolvedIdentifier::Module);
                "a module, not a value"
            }
            Some(Global::Module(false)) => return error(),
            None => {
                self.undefined("variable", &name.name, name.span);
                return error();
            }
        };
        self.errors.push(Diagnostic::name(
            format!("`{}` is {what}", name.name),
            name.span,
        ));
        error()
    }

    fn list(&mut self, items: &[Expr], hint: Option<&Ty>, span: Span) -> Ty {
        let hint = hint.map(|t| self.infer.shallow(t));
        let (element, length) = match hint {
            Some(Ty::List(e)) => (*e, None),
            Some(Ty::Array(e, n)) => (*e, Some(n)),
            _ => {
                let element = self.infer.fresh();
                self.pending
                    .push((element.clone(), span, "the element type of this list"));
                (element, None)
            }
        };
        for item in items {
            let ty = self.expr(item, Some(&element)).ty;
            self.require(&element, &ty, item.span, "list element");
        }
        match length {
            Some(n) => {
                if n != items.len() as u64 {
                    self.type_error(
                        format!("expected an array of {n} element(s), found {}", items.len()),
                        span,
                    );
                }
                Ty::Array(Box::new(element), n)
            }
            None => Ty::List(Box::new(element)),
        }
    }

    fn map(&mut self, entries: &[(Expr, Expr)], hint: Option<&Ty>, span: Span) -> Ty {
        let (key, val) = match hint.map(|t| self.infer.shallow(t)) {
            Some(Ty::Map(k, v)) => (*k, *v),
            _ => {
                let (k, v) = (self.infer.fresh(), self.infer.fresh());
                self.pending.push((
                    Ty::Map(Box::new(k.clone()), Box::new(v.clone())),
                    span,
                    "the type of this map",
                ));
                (k, v)
            }
        };
        for (k, v) in entries {
            let ty = self.expr(k, Some(&key)).ty;
            self.require(&key, &ty, k.span, "map key");
            let ty = self.expr(v, Some(&val)).ty;
            self.require(&val, &ty, v.span, "map value");
        }
        Ty::Map(Box::new(key), Box::new(val))
    }

    fn structure(
        &mut self,
        path: &[Ident],
        fields: &[(Ident, Expr)],
        hint: Option<&Ty>,
        span: Span,
    ) -> Ty {
        let env = self.env;
        let name = path
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(".");
        let found = match env.globals.get(&name) {
            Some(Global::Type(id)) => match &env.types[*id].shape {
                Shape::Struct(declared) => Some((*id, declared)),
                Shape::Enum(_) => None,
            },
            _ => None,
        };
        let Some((id, declared)) = found else {
            if matches!(env.globals.get(&path[0].name), Some(Global::Module(false))) {
                // The import is already reported.
            } else if env.globals.contains_key(&name) || builtins::arity(&name).is_some() {
                self.errors.push(Diagnostic::name(
                    format!("`{name}` is not a struct type"),
                    span,
                ));
            } else {
                self.undefined("type", &name, path[0].span.to(path[path.len() - 1].span));
            }
            for (_, e) in fields {
                let ty = self.expr(e, None).ty;
                self.infer.poison(&ty);
            }
            return Ty::Error;
        };

        let generics = &env.types[id].generics;
        let map: Vec<(String, Ty)> = generics
            .iter()
            .map(|g| (g.clone(), self.infer.fresh()))
            .collect();
        let args: Vec<Ty> = map.iter().map(|(_, t)| t.clone()).collect();
        let result = Ty::Named(id, args);
        if let Some(hint) = hint {
            self.infer.unify(hint, &result);
        }
        self.pending
            .push((result.clone(), span, "the type arguments of this struct"));

        let mut seen: Vec<&str> = Vec::new();
        for (field, e) in fields {
            let expected = declared
                .iter()
                .find(|(n, _)| *n == field.name)
                .map(|(_, t)| t.substitute(&map));
            if seen.contains(&field.name.as_str()) {
                self.errors.push(Diagnostic::name(
                    format!("duplicate field `{}`", field.name),
                    field.span,
                ));
            } else if expected.is_none() {
                self.unknown_member("field", &name, field, declared.iter().map(|d| d.0.as_str()));
            }
            seen.push(&field.name);
            let ty = self.expr(e, expected.as_ref()).ty;
            match expected {
                Some(expected) => {
                    let context = format!("field `{}`", field.name);
                    self.require(&expected, &ty, e.span, &context);
                }
                None => self.infer.poison(&ty),
            }
        }
        let missing: Vec<String> = declared
            .iter()
            .filter(|(n, _)| !seen.contains(&n.as_str()))
            .map(|(n, _)| format!("`{n}`"))
            .collect();
        let unknown = fields
            .iter()
            .any(|(f, _)| declared.iter().all(|d| d.0 != f.name));
        if !missing.is_empty() && !unknown {
            self.type_error(
                format!("missing field(s) {} in `{name}`", missing.join(", ")),
                span,
            );
            self.infer.poison(&result);
        }
        if unknown {
            self.infer.poison(&result);
        }
        result
    }

    fn unknown_member<'n>(
        &mut self,
        what: &str,
        owner: &str,
        member: &Ident,
        known: impl Iterator<Item = &'n str>,
    ) {
        let mut e = Diagnostic::name(
            format!("`{owner}` has no {what} `{}`", member.name),
            member.span,
        );
        if let Some(near) = closest(&member.name, known) {
            e = e.help(format!("did you mean `{near}`?"));
        }
        self.errors.push(e);
    }

    fn unary(&mut self, op: UnaryOp, operand: &Expr, hint: Option<&Ty>, span: Span) -> Typed {
        if matches!(op, UnaryOp::Borrow | UnaryOp::BorrowMut)
            && !self.function.is_empty()
            && self.graph_dependencies.is_none()
        {
            self.pure_candidate = false;
        }
        if self.graph_dependencies.is_some() && matches!(op, UnaryOp::Borrow | UnaryOp::BorrowMut) {
            self.type_error("derived expressions cannot borrow storage", span);
            let found = self.expr(operand, None).ty;
            self.infer.poison(&found);
            return error();
        }
        match op {
            UnaryOp::Negate => {
                // `-9223372036854775808` is valid although the literal alone is not.
                if matches!(operand.kind, ExprKind::Int(n) if n == 1 << 63) {
                    return value(Ty::Integer);
                }
                let ty = self.expr(operand, hint).ty;
                match self.infer.shallow(&ty) {
                    Ty::Integer | Ty::Float | Ty::Error => value(ty),
                    Ty::Var(_) => {
                        self.type_error(
                            "cannot infer this type yet; add an annotation",
                            operand.span,
                        );
                        self.infer.poison(&ty);
                        error()
                    }
                    _ => {
                        let shown = self.show(&ty);
                        self.type_error(
                            format!("operator `-` cannot be applied to `{shown}`"),
                            span,
                        );
                        self.infer.poison(&ty);
                        error()
                    }
                }
            }
            UnaryOp::Not => {
                let ty = self.expr(operand, Some(&Ty::Boolean)).ty;
                self.require(&Ty::Boolean, &ty, operand.span, "operator `!`");
                value(Ty::Boolean)
            }
            UnaryOp::Deref => {
                let typed = self.expr(operand, None);
                match self.infer.shallow(&typed.ty) {
                    Ty::Ref { mutable, inner } => {
                        let shared = !mutable || matches!(typed.place, Place::Shared);
                        let place = if shared {
                            Place::Shared
                        } else {
                            Place::Mutable
                        };
                        Typed { ty: *inner, place }
                    }
                    other => {
                        if other != Ty::Error {
                            let shown = self.show(&other);
                            self.type_error(
                                format!("cannot dereference `{shown}`; it is not a reference"),
                                span,
                            );
                        }
                        self.infer.poison(&other);
                        error()
                    }
                }
            }
            UnaryOp::Borrow | UnaryOp::BorrowMut => {
                let mutable = op == UnaryOp::BorrowMut;
                let inner = match hint.map(|t| self.infer.shallow(t)) {
                    Some(Ty::Ref { inner, .. }) => Some(*inner),
                    _ => None,
                };
                let typed = self.expr(operand, inner.as_ref());
                if mutable {
                    let reason = match typed.place {
                        Place::ReadOnly(reason) => Some(reason),
                        Place::Shared => Some(SHARED.to_string()),
                        Place::None => Some("it is a temporary value".to_string()),
                        Place::Mutable | Place::Error => None,
                    };
                    if let Some(reason) = reason {
                        self.errors.push(
                            Diagnostic::typing(format!("cannot borrow as mutable: {reason}"), span)
                                .help("borrow a `var` binding"),
                        );
                    }
                }
                value(Ty::Ref {
                    mutable,
                    inner: Box::new(typed.ty),
                })
            }
        }
    }

    fn binary(
        &mut self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        hint: Option<&Ty>,
        span: Span,
    ) -> Ty {
        use BinaryOp::*;
        if matches!(op, And | Or) {
            for side in [left, right] {
                let ty = self.expr(side, Some(&Ty::Boolean)).ty;
                let context = format!("operand of `{}`", symbol(op));
                self.require(&Ty::Boolean, &ty, side.span, &context);
            }
            return Ty::Boolean;
        }
        let arithmetic = matches!(op, Add | Sub | Mul | Div | Rem);
        let l = self.expr(left, hint.filter(|_| arithmetic)).ty;
        let r = self.expr(right, Some(&l)).ty;
        let (lt, rt) = (self.infer.resolve(&l), self.infer.resolve(&r));
        let failed = if arithmetic { Ty::Error } else { Ty::Boolean };
        if lt == Ty::Error || rt == Ty::Error {
            self.infer.poison(&lt);
            self.infer.poison(&rt);
            return failed;
        }
        let same = self.infer.unify(&l, &r);
        let operand = self.infer.resolve(&l);
        if same && matches!(operand, Ty::Var(_)) {
            self.type_error(
                format!("cannot infer the operand types of `{}`", symbol(op)),
                span,
            );
            self.infer.poison(&operand);
            return failed;
        }
        let allowed = match op {
            Add | Sub | Mul | Div | Rem => matches!(operand, Ty::Integer | Ty::Float),
            Lt | Le | Gt | Ge => matches!(operand, Ty::Integer | Ty::Float | Ty::Character),
            _ => self.comparable(&operand),
        };
        if same && allowed {
            return if arithmetic { operand } else { Ty::Boolean };
        }
        let (a, b) = (self.show(&lt), self.show(&rt));
        let mut e = Diagnostic::typing(
            format!(
                "operator `{}` cannot be applied to `{a}` and `{b}`",
                symbol(op)
            ),
            span,
        );
        if matches!(
            (&lt, &rt),
            (Ty::Integer, Ty::Float) | (Ty::Float, Ty::Integer)
        ) {
            e = e.help("both operands must have the same numeric type");
        } else if op == Add && lt == Ty::Text {
            e = e.help("join text with interpolation: `\"{a}{b}\"`");
        } else if matches!(lt, Ty::Ref { .. }) || matches!(rt, Ty::Ref { .. }) {
            e = e.help("dereference the reference with `*`");
        }
        self.errors.push(e);
        self.infer.poison(&lt);
        self.infer.poison(&rt);
        failed
    }

    /// `==` works on primitives and on enums whose variants carry no data.
    fn comparable(&self, ty: &Ty) -> bool {
        match ty {
            Ty::Integer | Ty::Float | Ty::Boolean | Ty::Text | Ty::Character => true,
            Ty::Named(id, _) => match &self.env.types[*id].shape {
                Shape::Enum(variants) => variants.iter().all(|v| v.1.is_empty()),
                Shape::Struct(_) => false,
            },
            _ => false,
        }
    }

    /// The global that `object` names, if it is a module or type not hidden by a local.
    fn namespace(&self, object: &Expr) -> Option<(Ident, Global)> {
        let ExprKind::Name(name) = &object.kind else {
            return None;
        };
        if self.scopes.lookup(&name.name).is_some() {
            return None;
        }
        match self.env.globals.get(&name.name) {
            Some(global @ (Global::Module(_) | Global::Type(_))) => Some((name.clone(), *global)),
            _ => None,
        }
    }

    /// The constructor for `Enum.Variant`, or `None` after reporting why not.
    fn variant(&mut self, id: usize, owner: &Ident, variant: &Ident) -> Option<Callable> {
        let env = self.env;
        let def = &env.types[id];
        let Shape::Enum(variants) = &def.shape else {
            let message = format!(
                "`{}` is a struct; it has no variant `{}`",
                owner.name, variant.name
            );
            self.errors.push(Diagnostic::name(message, variant.span));
            return None;
        };
        let Some((_, payload)) = variants.iter().find(|v| v.0 == variant.name) else {
            self.unknown_member(
                "variant",
                &owner.name,
                variant,
                variants.iter().map(|v| v.0.as_str()),
            );
            return None;
        };
        let args = def.generics.iter().map(|g| Ty::Param(g.clone())).collect();
        Some(Callable {
            name: format!("{}.{}", owner.name, variant.name),
            generics: def.generics.clone(),
            params: payload.clone(),
            result: Ty::Named(id, args),
        })
    }

    /// Field or index access looks through references. Returns the value type and
    /// how the access may be written.
    fn auto_deref(&mut self, typed: Typed) -> (Ty, Place) {
        let mut ty = self.infer.shallow(&typed.ty);
        let mut place = typed.place;
        let mut shared = matches!(place, Place::Shared);
        while let Ty::Ref { mutable, inner } = ty {
            shared |= !mutable;
            place = if shared {
                Place::Shared
            } else {
                Place::Mutable
            };
            ty = self.infer.shallow(&inner);
        }
        (ty, place)
    }

    fn field(&mut self, object: &Expr, field: &Ident, hint: Option<&Ty>) -> Typed {
        match self.namespace(object) {
            Some((owner, Global::Type(id))) => {
                let Some(callable) = self.variant(id, &owner, field) else {
                    return error();
                };
                if !callable.params.is_empty() {
                    let message = format!("`{}` needs arguments", callable.name);
                    self.type_error(message, field.span);
                    return error();
                }
                return value(self.apply(&callable, &[], &[], hint, owner.span.to(field.span)));
            }
            Some((owner, Global::Module(known))) => {
                if known {
                    let message = format!("`{}.{}` is not a value", owner.name, field.name);
                    self.errors.push(Diagnostic::name(message, field.span));
                }
                return error();
            }
            _ => {}
        }
        let typed = self.expr(object, None);
        let (ty, place) = self.auto_deref(typed);
        let env = self.env;
        match ty {
            Ty::Named(id, args) => {
                let def = &env.types[id];
                let Shape::Struct(fields) = &def.shape else {
                    self.type_error(format!("enum `{}` has no fields", def.name), field.span);
                    return error();
                };
                let map: Vec<(String, Ty)> = def.generics.iter().cloned().zip(args).collect();
                match fields.iter().find(|f| f.0 == field.name) {
                    Some((_, ty)) => Typed {
                        ty: ty.substitute(&map),
                        place,
                    },
                    None => {
                        self.unknown_member(
                            "field",
                            &def.name,
                            field,
                            fields.iter().map(|f| f.0.as_str()),
                        );
                        error()
                    }
                }
            }
            Ty::Error => error(),
            other => {
                let message = if matches!(other, Ty::Var(_)) {
                    format!(
                        "cannot infer the type before `.{}`; add an annotation",
                        field.name
                    )
                } else {
                    format!("`{}` has no field `{}`", self.show(&other), field.name)
                };
                self.type_error(message, field.span);
                self.infer.poison(&other);
                error()
            }
        }
    }

    fn index(&mut self, object: &Expr, index: &Expr) -> Typed {
        let typed = self.expr(object, None);
        let (ty, place) = self.auto_deref(typed);
        let (key, element) = match ty {
            Ty::List(e) | Ty::Array(e, _) => (Ty::Integer, *e),
            Ty::Map(k, v) => (*k, *v),
            other => {
                if other != Ty::Error {
                    let message = if matches!(other, Ty::Var(_)) {
                        "cannot infer the type being indexed; add an annotation".to_string()
                    } else {
                        format!("`{}` cannot be indexed", self.show(&other))
                    };
                    self.type_error(message, object.span);
                }
                self.infer.poison(&other);
                let ty = self.expr(index, None).ty;
                self.infer.poison(&ty);
                return error();
            }
        };
        let found = self.expr(index, Some(&key)).ty;
        self.require(&key, &found, index.span, "index");
        Typed { ty: element, place }
    }

    /// Checks arguments without a signature, after the callee has failed.
    fn abandon(&mut self, args: &[Expr]) -> Ty {
        for arg in args {
            let ty = self.expr(arg, None).ty;
            self.infer.poison(&ty);
        }
        Ty::Error
    }

    fn call(
        &mut self,
        callee: &Expr,
        type_args: &[Type],
        args: &[Expr],
        hint: Option<&Ty>,
        span: Span,
    ) -> Ty {
        let env = self.env;
        match &callee.kind {
            ExprKind::Name(name) if self.scopes.lookup(&name.name).is_none() => {
                match env.globals.get(&name.name) {
                    Some(Global::Function(index)) => {
                        self.resolved_names
                            .insert(name.span, super::ResolvedIdentifier::Function(*index));
                        self.uses.push(Node::Function(*index));
                        if self.graph_dependencies.is_some() {
                            self.derived_calls.push((*index, span));
                        }
                        let s = &env.functions[*index];
                        let callable = Callable {
                            name: name.name.clone(),
                            generics: s.generics.clone(),
                            params: s.params.clone(),
                            result: s.result.clone(),
                        };
                        return self.apply(&callable, type_args, args, hint, span);
                    }
                    Some(Global::Module(false)) => return self.abandon(args),
                    Some(_) => {
                        let message = format!("`{}` is not a function", name.name);
                        self.errors.push(Diagnostic::name(message, name.span));
                    }
                    None => self.undefined("function", &name.name, name.span),
                }
                return self.abandon(args);
            }
            ExprKind::Field { object, field } => match self.namespace(object) {
                Some((owner, Global::Type(id))) => {
                    return match self.variant(id, &owner, field) {
                        Some(callable) if callable.params.is_empty() && args.is_empty() => {
                            let message =
                                format!("`{}` takes no arguments; remove the `()`", callable.name);
                            self.type_error(message, span);
                            Ty::Error
                        }
                        Some(callable) => self.apply(&callable, type_args, args, hint, span),
                        None => self.abandon(args),
                    };
                }
                Some((owner, Global::Module(known))) => {
                    if !known {
                        return self.abandon(args);
                    }
                    if field.name != "write" {
                        self.unknown_member("function", &owner.name, field, ["write"].into_iter());
                        return self.abandon(args);
                    }
                    if !self.function.is_empty() {
                        self.pure_candidate = false;
                    }
                    if self.graph_dependencies.is_some() {
                        self.type_error("builtins are not allowed in derived expressions", span);
                    }
                    return self.write(type_args, args, span);
                }
                _ => {}
            },
            _ => {}
        }
        let ty = self.expr(callee, None).ty;
        if self.infer.shallow(&ty) != Ty::Error {
            let shown = self.show(&ty);
            self.type_error(
                format!("a value of type `{shown}` cannot be called"),
                callee.span,
            );
        }
        self.infer.poison(&ty);
        self.abandon(args)
    }

    /// `standard.console.write`: one displayable value.
    fn write(&mut self, type_args: &[Type], args: &[Expr], span: Span) -> Ty {
        if !type_args.is_empty() || args.len() != 1 {
            self.type_error(
                format!(
                    "`write` expects 1 argument and no type arguments, found {}",
                    args.len()
                ),
                span,
            );
            self.abandon(args);
        } else {
            let ty = self.expr(&args[0], None).ty;
            self.require_displayable(&ty, args[0].span);
        }
        Ty::Unit
    }

    fn apply(
        &mut self,
        f: &Callable,
        type_args: &[Type],
        args: &[Expr],
        hint: Option<&Ty>,
        span: Span,
    ) -> Ty {
        let mut map: Vec<(String, Ty)> = f
            .generics
            .iter()
            .map(|g| (g.clone(), self.infer.fresh()))
            .collect();
        if !type_args.is_empty() {
            if type_args.len() == f.generics.len() {
                let generics = self.generics.clone();
                for (slot, written) in map.iter_mut().zip(type_args) {
                    let ty = self.env.resolve_type(written, &generics, span, self.errors);
                    self.infer.unify(&slot.1, &ty);
                }
            } else {
                let message = format!(
                    "`{}` takes {} type argument(s), found {}",
                    f.name,
                    f.generics.len(),
                    type_args.len()
                );
                self.type_error(message, span);
                for (_, ty) in &map {
                    self.infer.poison(ty);
                }
            }
        }
        for (_, ty) in &map {
            self.pending
                .push((ty.clone(), span, "the type arguments of this call"));
        }
        let result = f.result.substitute(&map);
        if let Some(hint) = hint {
            self.infer.unify(hint, &result);
        }

        let count_matches = args.len() == f.params.len();
        if !count_matches {
            let message = format!(
                "`{}` expects {} argument(s), found {}",
                f.name,
                f.params.len(),
                args.len()
            );
            self.type_error(message, span);
        }
        for (i, arg) in args.iter().enumerate() {
            let expected = f.params.get(i).map(|t| t.substitute(&map));
            let ty = self.expr(arg, expected.as_ref()).ty;
            match expected {
                Some(expected) => {
                    let context = format!("argument {} of `{}`", i + 1, f.name);
                    self.require(&expected, &ty, arg.span, &context);
                }
                None => self.infer.poison(&ty),
            }
        }
        if !count_matches {
            for (_, ty) in &map {
                self.infer.poison(ty);
            }
        }
        result
    }

    pub(super) fn assign(&mut self, target: &Expr, new: &Expr) {
        let typed = self.expr(target, None);
        let reason = match typed.place {
            Place::ReadOnly(reason) => Some(reason),
            Place::Shared => Some(SHARED.to_string()),
            Place::None => Some("it is not a storage location".to_string()),
            Place::Mutable | Place::Error => None,
        };
        if let Some(reason) = reason {
            self.errors.push(
                Diagnostic::typing(format!("cannot assign: {reason}"), target.span)
                    .help("only `var` bindings and `&mut` references can be written"),
            );
        }
        let found = self.expr(new, Some(&typed.ty)).ty;
        self.require(&typed.ty, &found, new.span, "invalid assignment");
    }
}
