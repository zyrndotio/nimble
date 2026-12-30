//! Module-level `const`, `let` and `var`, checked in dependency order.
use super::{Checker, Node};
use crate::ast::*;
use crate::diagnostic::Diagnostic;
use crate::semantic::collect::Env;
use crate::semantic::symbols::Global;
use crate::semantic::types::Ty;
use crate::semantic::GraphNodeKind;
use std::collections::HashSet;

type GlobalCheckResult = (Vec<Vec<Node>>, super::ExpressionMap, super::ResolutionMap);
type OneGlobalResult = (
    Vec<Node>,
    Vec<(crate::diagnostic::Span, Ty)>,
    Vec<(crate::diagnostic::Span, super::ResolvedIdentifier)>,
);

/// Checks every initializer and returns what each one refers to.
pub fn check_globals(
    program: &Program,
    env: &mut Env,
    errors: &mut Vec<Diagnostic>,
) -> GlobalCheckResult {
    let bindings: Vec<&Binding> = program
        .items
        .iter()
        .filter_map(|item| match &item.kind {
            ItemKind::Binding(b) => Some(b),
            _ => None,
        })
        .collect();
    let needs: Vec<Vec<usize>> = bindings
        .iter()
        .map(|b| dependencies(&b.value, env))
        .collect();

    // Depth-first ordering with an explicit stack, so long chains cannot overflow.
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        New,
        Open,
        Done,
    }
    let mut state = vec![State::New; bindings.len()];
    let mut uses = vec![Vec::new(); bindings.len()];
    let mut expression_types = std::collections::HashMap::new();
    let mut resolved_names = std::collections::HashMap::new();
    for root in 0..bindings.len() {
        let mut stack = vec![(root, 0)];
        while let Some((index, next)) = stack.pop() {
            if state[index] == State::Done || (next == 0 && state[index] == State::Open) {
                continue;
            }
            state[index] = State::Open;
            if let Some(&dependency) = needs[index].get(next) {
                stack.push((index, next + 1));
                match state[dependency] {
                    State::New => stack.push((dependency, 0)),
                    State::Open => {
                        let name = &bindings[dependency].name;
                        errors.push(
                            Diagnostic::name(
                                format!("cyclic definition of `{}`", name.name),
                                name.span,
                            )
                            .help("a value cannot depend on itself"),
                        );
                        env.values[dependency].ty.get_or_insert(Ty::Error);
                    }
                    State::Done => {}
                }
            } else {
                let (found_uses, found_types, found_resolved) =
                    check_one(index, bindings[index], env, errors);
                uses[index] = found_uses;
                expression_types.extend(found_types);
                resolved_names.extend(found_resolved);
                state[index] = State::Done;
            }
        }
    }
    (uses, expression_types, resolved_names)
}

/// Checks graph-owned state constants and pure derived expressions.
pub fn check_graph_nodes(
    program: &Program,
    env: &Env,
    errors: &mut Vec<Diagnostic>,
) -> (
    super::ExpressionMap,
    super::ResolutionMap,
    Vec<(usize, crate::diagnostic::Span)>,
) {
    let mut expression_types = std::collections::HashMap::new();
    let mut resolved_names = std::collections::HashMap::new();
    let mut derived_calls = Vec::new();
    let mut id = 0;
    for item in &program.items {
        let (kind, name, expression) = match &item.kind {
            ItemKind::State(state) => (GraphNodeKind::State, &state.name, &state.value),
            ItemKind::Derive(derived) => (GraphNodeKind::Derived, &derived.name, &derived.value),
            _ => continue,
        };
        let Some(node) = env.graph_nodes.get(id) else {
            id += 1;
            continue;
        };
        let expected = node.ty.clone().unwrap_or(Ty::Error);
        if kind == GraphNodeKind::State && !is_constant_initializer(expression) {
            errors.push(
                Diagnostic::typing(
                    "state initializer must be a literal constant",
                    expression.span,
                )
                .help("initialize state with a literal supported by the constant model"),
            );
        }
        if contains_reference(&expected, env, &mut HashSet::new()) {
            errors.push(
                Diagnostic::typing(
                    "graph cells cannot store reference-containing values",
                    name.span,
                )
                .help("store an owned value instead of a reference"),
            );
        }
        let mut checker = Checker::new(env, errors);
        checker.function = format!(
            "{} `{}`",
            if kind == GraphNodeKind::State {
                "state"
            } else {
                "derived"
            },
            name.name
        );
        if kind == GraphNodeKind::Derived {
            checker.graph_dependencies = Some(node.dependencies.iter().copied().collect());
        }
        let found = checker.expr(expression, Some(&expected)).ty;
        checker.require(
            &expected,
            &found,
            expression.span,
            if kind == GraphNodeKind::State {
                "state initializer"
            } else {
                "derived expression"
            },
        );
        if contains_reference(&checker.infer.resolve(&found), env, &mut HashSet::new()) {
            checker.type_error(
                "graph expressions cannot produce reference-containing values",
                expression.span,
            );
        }
        checker.finish();
        derived_calls.extend_from_slice(checker.derived_calls());
        expression_types.extend(checker.resolved_expression_types());
        resolved_names.extend(
            checker
                .resolved_names()
                .iter()
                .map(|(span, value)| (*span, *value)),
        );
        id += 1;
    }
    (expression_types, resolved_names, derived_calls)
}

fn is_constant_initializer(expression: &Expr) -> bool {
    match &expression.kind {
        ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Bool(_) | ExprKind::Char(_) => true,
        ExprKind::Str(parts) => parts.iter().all(|part| matches!(part, StringPart::Text(_))),
        _ => false,
    }
}

fn contains_reference(ty: &Ty, env: &Env, seen: &mut HashSet<usize>) -> bool {
    match ty {
        Ty::Ref { .. } => true,
        Ty::List(inner) | Ty::Range(inner) => contains_reference(inner, env, seen),
        Ty::Array(inner, _) => contains_reference(inner, env, seen),
        Ty::Map(key, value) => {
            contains_reference(key, env, seen) || contains_reference(value, env, seen)
        }
        Ty::Named(id, args) => {
            if args.iter().any(|arg| contains_reference(arg, env, seen)) {
                return true;
            }
            if !seen.insert(*id) {
                return false;
            }
            let definition = &env.types[*id];
            let substitutions: Vec<_> = definition
                .generics
                .iter()
                .cloned()
                .zip(args.iter().cloned())
                .collect();
            let found = match &definition.shape {
                crate::semantic::collect::Shape::Struct(fields) => {
                    fields.iter().any(|(_, field)| {
                        contains_reference(&field.substitute(&substitutions), env, seen)
                    })
                }
                crate::semantic::collect::Shape::Enum(variants) => {
                    variants.iter().any(|(_, fields)| {
                        fields.iter().any(|field| {
                            contains_reference(&field.substitute(&substitutions), env, seen)
                        })
                    })
                }
            };
            seen.remove(id);
            found
        }
        Ty::Integer
        | Ty::Float
        | Ty::Boolean
        | Ty::Character
        | Ty::Text
        | Ty::Unit
        | Ty::Param(_)
        | Ty::Var(_)
        | Ty::Error => false,
    }
}

/// Rejects `let a = g()` where `g` reads `a`. Direct cycles between values are
/// found while ordering them; functions that only call each other are fine.
pub fn check_cycles_through_functions(
    program: &Program,
    values: &[Vec<Node>],
    functions: &[Vec<Node>],
    errors: &mut Vec<Diagnostic>,
) {
    let names = program.items.iter().filter_map(|item| match &item.kind {
        ItemKind::Binding(b) => Some(&b.name),
        _ => None,
    });
    for (root, name) in names.enumerate() {
        let mut seen = HashSet::new();
        let mut pending: Vec<(Node, bool)> = values[root].iter().map(|n| (*n, false)).collect();
        while let Some((node, called)) = pending.pop() {
            if node == Node::Value(root) && called {
                errors.push(
                    Diagnostic::name(format!("cyclic definition of `{}`", name.name), name.span)
                        .help("its initializer calls a function that reads it"),
                );
                break;
            }
            // Only the first value of a cycle reports it.
            if matches!(node, Node::Value(i) if i <= root) || !seen.insert((node, called)) {
                continue;
            }
            match node {
                Node::Value(i) => pending.extend(values[i].iter().map(|n| (*n, called))),
                Node::Function(i) => pending.extend(functions[i].iter().map(|n| (*n, true))),
            }
        }
    }
}

fn check_one(
    index: usize,
    binding: &Binding,
    env: &mut Env,
    errors: &mut Vec<Diagnostic>,
) -> OneGlobalResult {
    let mut checker = Checker::new(env, errors);
    let annotation = env.values[index].ty.clone();
    let inferred = checker.initializer(binding, annotation.as_ref());
    checker.finish();
    let ty = checker.infer.resolve(&inferred);
    let uses = std::mem::take(&mut checker.uses);
    let types = checker.resolved_expression_types();
    let resolved = checker
        .resolved_names()
        .iter()
        .map(|(k, v)| (*k, *v))
        .collect();
    env.values[index].ty = Some(annotation.unwrap_or(ty));
    (uses, types, resolved)
}

/// The module-level values named anywhere in an initializer.
fn dependencies(root: &Expr, env: &Env) -> Vec<usize> {
    let mut found = Vec::new();
    let mut pending = vec![root];
    while let Some(expr) = pending.pop() {
        match &expr.kind {
            ExprKind::Name(name) => {
                if let Some(Global::Value(index)) = env.globals.get(&name.name) {
                    found.push(*index);
                }
            }
            ExprKind::Str(parts) => pending.extend(parts.iter().filter_map(|p| match p {
                StringPart::Expr(e) => Some(e),
                StringPart::Text(_) => None,
            })),
            ExprKind::List(items) => pending.extend(items),
            ExprKind::Map(entries) => pending.extend(entries.iter().flat_map(|(k, v)| [k, v])),
            ExprKind::Struct { fields, .. } => pending.extend(fields.iter().map(|f| &f.1)),
            ExprKind::Unary { operand, .. } | ExprKind::Try(operand) => pending.push(operand),
            ExprKind::Binary { left, right, .. } => pending.extend([&**left, &**right]),
            ExprKind::Range { start, end } => pending.extend([&**start, &**end]),
            ExprKind::Call { callee, args, .. } => {
                pending.push(callee);
                pending.extend(args);
            }
            ExprKind::Field { object, .. } => pending.push(object),
            ExprKind::Index { object, index } => pending.extend([&**object, &**index]),
            ExprKind::Int(_) | ExprKind::Float(_) | ExprKind::Bool(_) | ExprKind::Char(_) => {}
        }
    }
    found
}
