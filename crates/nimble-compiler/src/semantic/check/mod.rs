//! Second pass: resolve names and check types in initializers and bodies.
mod expr;
mod globals;
mod stmt;

use super::collect::Env;
use super::symbols::{closest, Scopes};
use super::types::{Infer, Ty};
use crate::ast::{ItemKind, Program};
use crate::diagnostic::{Diagnostic, Span};
use std::collections::HashSet;

/// Bounds the checker's recursion on very long operator or postfix chains.
const MAX_EXPR_DEPTH: usize = 2000;

pub fn check_program(
    program: &Program,
    env: &mut Env,
    errors: &mut Vec<Diagnostic>,
) -> (
    std::collections::HashMap<Span, Ty>,
    std::collections::HashMap<Span, ResolvedIdentifier>,
) {
    let (values, mut expression_types, mut resolved_names) =
        globals::check_globals(program, env, errors);
    let (graph_expression_types, graph_resolved_names, graph_calls) =
        globals::check_graph_nodes(program, env, errors);
    expression_types.extend(graph_expression_types);
    resolved_names.extend(graph_resolved_names);
    let mut bodies = Vec::new();
    let mut function_purity = Vec::new();
    let functions = program.items.iter().filter_map(|item| match &item.kind {
        ItemKind::Function(f) => Some(f),
        _ => None,
    });
    for (index, function) in functions.enumerate() {
        let mut checker = Checker::new(env, errors);
        checker.function(index, function);
        expression_types.extend(checker.resolved_expression_types());
        resolved_names.extend(checker.resolved_names().iter().map(|(k, v)| (*k, *v)));
        function_purity.push(checker.purity_facts());
        bodies.push(checker.uses);
    }
    let pure_functions = transitive_pure_functions(&function_purity);
    for (callee, span) in graph_calls {
        if !pure_functions.contains(&callee) {
            let name = env
                .globals
                .iter()
                .find_map(|(name, global)| match global {
                    super::symbols::Global::Function(index) if *index == callee => {
                        Some(name.as_str())
                    }
                    _ => None,
                })
                .unwrap_or("<unknown>");
            errors.push(
                Diagnostic::typing(
                    format!("derived expression calls function `{name}` that is not proven pure"),
                    span,
                )
                .help("use a function without mutation, global or graph access, borrowing, or I/O"),
            );
        }
    }
    globals::check_cycles_through_functions(program, &values, &bodies, errors);
    (expression_types, resolved_names)
}

fn transitive_pure_functions(facts: &[(bool, Vec<usize>)]) -> HashSet<usize> {
    let mut pure: HashSet<usize> = facts
        .iter()
        .enumerate()
        .filter_map(|(index, (directly_pure, _))| directly_pure.then_some(index))
        .collect();
    loop {
        let impure: Vec<usize> = pure
            .iter()
            .copied()
            .filter(|index| facts[*index].1.iter().any(|callee| !pure.contains(callee)))
            .collect();
        if impure.is_empty() {
            return pure;
        }
        for index in impure {
            pure.remove(&index);
        }
    }
}

/// A module-level value or function, as a node in the reference graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Node {
    Value(usize),
    Function(usize),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedIdentifier {
    Local(Span),
    Function(usize),
    Global(usize),
    GraphNode(usize),
    Type(usize),
    Module,
}
pub(super) type ExpressionMap = std::collections::HashMap<Span, Ty>;
pub(super) type ResolutionMap = std::collections::HashMap<Span, ResolvedIdentifier>;

/// State for checking one function body or one module-level initializer.
struct Checker<'a> {
    env: &'a Env,
    errors: &'a mut Vec<Diagnostic>,
    infer: Infer,
    scopes: Scopes,
    generics: Vec<String>,
    /// Declared result, and whether it was written with `->`.
    result: (Ty, bool),
    function: String,
    /// Unknown names already reported here.
    reported: HashSet<String>,
    /// Types that must be fully inferred by the end.
    pending: Vec<(Ty, Span, &'static str)>,
    depth: usize,
    /// Module-level values and functions referred to.
    uses: Vec<Node>,
    /// Explicit dependency IDs when checking a derived expression.
    graph_dependencies: Option<HashSet<usize>>,
    /// Conservative source-level eligibility for a derived helper call.
    pure_candidate: bool,
    /// User functions directly called by derived expressions, with call spans.
    derived_calls: Vec<(usize, Span)>,
    expression_types: Vec<(Span, Ty)>,
    resolved_names: std::collections::HashMap<Span, ResolvedIdentifier>,
}

impl<'a> Checker<'a> {
    fn new(env: &'a Env, errors: &'a mut Vec<Diagnostic>) -> Self {
        Checker {
            env,
            errors,
            infer: Infer::default(),
            scopes: Scopes::default(),
            generics: Vec::new(),
            result: (Ty::Unit, false),
            function: String::new(),
            reported: HashSet::new(),
            pending: Vec::new(),
            depth: 0,
            uses: Vec::new(),
            graph_dependencies: None,
            pure_candidate: true,
            derived_calls: Vec::new(),
            expression_types: Vec::new(),
            resolved_names: std::collections::HashMap::new(),
        }
    }

    fn show(&self, ty: &Ty) -> String {
        self.env.show(&self.infer.resolve(ty))
    }

    pub(super) fn resolved_expression_types(&self) -> Vec<(Span, Ty)> {
        self.expression_types
            .iter()
            .map(|(span, ty)| (*span, self.infer.resolve(ty)))
            .collect()
    }

    pub(super) fn resolved_names(&self) -> &std::collections::HashMap<Span, ResolvedIdentifier> {
        &self.resolved_names
    }

    pub(super) fn purity_facts(&self) -> (bool, Vec<usize>) {
        let calls = self
            .uses
            .iter()
            .filter_map(|node| match node {
                Node::Function(index) => Some(*index),
                Node::Value(_) => None,
            })
            .collect();
        (self.pure_candidate && self.generics.is_empty(), calls)
    }

    pub(super) fn derived_calls(&self) -> &[(usize, Span)] {
        &self.derived_calls
    }

    fn type_error(&mut self, message: impl Into<String>, span: Span) {
        self.errors.push(Diagnostic::typing(message, span));
    }

    /// Requires `found` to be `expected`. There are no implicit conversions.
    fn require(&mut self, expected: &Ty, found: &Ty, span: Span, context: &str) {
        if self.infer.unify(expected, found) {
            return;
        }
        let (want, got) = (self.show(expected), self.show(found));
        // An unknown that cannot take the found type would have to contain itself.
        if matches!(self.infer.shallow(expected), Ty::Var(_))
            || matches!(self.infer.shallow(found), Ty::Var(_))
        {
            self.type_error(
                format!("{context}: this would make a type that contains itself"),
                span,
            );
            self.infer.poison(expected);
            self.infer.poison(found);
            return;
        }
        let mut error =
            Diagnostic::typing(format!("{context}: expected `{want}`, found `{got}`"), span);
        let help = match (self.infer.resolve(expected), self.infer.resolve(found)) {
            (Ty::Float, Ty::Integer) => {
                Some("write a Float literal such as `1.0`; Integer is never converted".into())
            }
            (Ty::Integer, Ty::Float) => {
                Some("use an Integer value; Float is never truncated".to_string())
            }
            (Ty::Text, t) if super::builtins::displayable(&t) => {
                Some("interpolate the value: `\"{value}\"`".into())
            }
            (Ty::Ref { mutable, inner }, t) if *inner == t => Some(format!(
                "borrow the value with `{}`",
                if mutable { "&mut " } else { "&" }
            )),
            (t, Ty::Ref { inner, .. }) if *inner == t => {
                Some("dereference the value with `*`".into())
            }
            _ => None,
        };
        error.help = help;
        self.errors.push(error);
        self.infer.poison(expected);
        self.infer.poison(found);
    }

    /// Reports an unknown name once per body.
    fn undefined(&mut self, what: &str, name: &str, span: Span) {
        if !self.reported.insert(name.to_string()) {
            return;
        }
        let mut error = Diagnostic::name(format!("undefined {what} `{name}`"), span);
        let visible = self
            .scopes
            .names()
            .chain(self.env.globals.keys().map(String::as_str));
        if self.scopes.was_closed(name) {
            error = error.help(format!(
                "`{name}` was declared in a block that has ended; declare it outside"
            ));
        } else if let Some(near) = closest(name, visible) {
            error = error.help(format!("did you mean `{near}`?"));
        } else {
            error = error.help(format!("declare `{name}` before using it"));
        }
        self.errors.push(error);
    }

    /// Reports anything that was never pinned to a concrete type, and map keys
    /// that inference settled on a type that cannot be one.
    fn finish(&mut self) {
        for (ty, span, what) in std::mem::take(&mut self.pending) {
            if let Ty::Map(key, _) = self.infer.resolve(&ty) {
                if !matches!(
                    *key,
                    Ty::Integer | Ty::Boolean | Ty::Text | Ty::Character | Ty::Var(_) | Ty::Error
                ) {
                    let shown = self.show(&key);
                    self.type_error(format!("`{shown}` cannot be a map key"), span);
                }
            }
            if !self.infer.is_known(&ty) {
                self.errors.push(
                    Diagnostic::typing(format!("cannot infer {what}"), span)
                        .help("add a type annotation"),
                );
                self.infer.poison(&ty);
            }
        }
    }
}
