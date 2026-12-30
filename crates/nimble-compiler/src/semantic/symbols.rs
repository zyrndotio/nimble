//! Symbol tables: one for the module, and a stack of lexical scopes for bodies.
use super::types::Ty;
use crate::diagnostic::Span;
use std::collections::hash_map::Entry;
use std::collections::{HashMap, HashSet};

/// A module-level name. Functions, types, values and modules share one namespace.
#[derive(Debug, Clone, Copy)]
pub enum Global {
    /// Index into `Env::functions`.
    Function(usize),
    /// Index into `Env::types`.
    Type(usize),
    /// Index into `Env::values`.
    Value(usize),
    /// Index into `Env::graph_nodes`.
    GraphNode(usize),
    /// `false` when the imported module does not exist.
    Module(bool),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalKind {
    Let,
    Var,
    Const,
    Parameter,
    LoopVariable,
}

impl LocalKind {
    pub fn describe(self) -> &'static str {
        match self {
            LocalKind::Let => "a `let` binding",
            LocalKind::Var => "a `var` binding",
            LocalKind::Const => "a constant",
            LocalKind::Parameter => "a parameter",
            LocalKind::LoopVariable => "a loop variable",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Local {
    pub kind: LocalKind,
    pub ty: Ty,
    pub span: Span,
}

#[derive(Default)]
pub struct Scopes {
    stack: Vec<HashMap<String, Local>>,
    /// Names whose scope has ended, to explain out-of-scope references.
    closed: HashSet<String>,
}

impl Scopes {
    pub fn push(&mut self) {
        self.stack.push(HashMap::new());
    }

    pub fn pop(&mut self) {
        if let Some(scope) = self.stack.pop() {
            self.closed.extend(scope.into_keys());
        }
    }

    /// Declares in the innermost scope. On a duplicate, the first declaration
    /// stays in force and its span is returned.
    pub fn declare(&mut self, name: &str, local: Local) -> Option<Span> {
        match self.stack.last_mut()?.entry(name.to_string()) {
            Entry::Occupied(first) => Some(first.get().span),
            Entry::Vacant(slot) => {
                slot.insert(local);
                None
            }
        }
    }

    pub fn lookup(&self, name: &str) -> Option<&Local> {
        self.stack.iter().rev().find_map(|scope| scope.get(name))
    }

    pub fn was_closed(&self, name: &str) -> bool {
        self.closed.contains(name)
    }

    pub fn names(&self) -> impl Iterator<Item = &str> {
        self.stack
            .iter()
            .flat_map(|scope| scope.keys().map(String::as_str))
    }
}

/// The closest candidate to a misspelled name, if any is close enough.
pub fn closest<'a>(name: &str, candidates: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    let limit = match name.chars().count() {
        0..=2 => return None,
        3..=4 => 1,
        _ => 2,
    };
    candidates
        .filter(|c| c.len().abs_diff(name.len()) <= limit)
        .map(|c| (distance(name, c), c))
        .filter(|(d, _)| *d <= limit)
        .min()
        .map(|(_, c)| c)
}

fn distance(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, ca) in a.chars().enumerate() {
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, cb) in b.iter().enumerate() {
            let next = (diagonal + usize::from(ca != *cb))
                .min(row[j] + 1)
                .min(row[j + 1] + 1);
            diagonal = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}
