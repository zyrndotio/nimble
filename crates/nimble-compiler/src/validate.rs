//! Checks that need no type information: duplicate names in declarations.
use crate::ast::*;
use crate::diagnostic::Diagnostic;
use std::collections::HashMap;

pub fn validate(program: &Program) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    let declarations = program.items.iter().map(|item| match &item.kind {
        ItemKind::Function(f) => &f.name,
        ItemKind::Struct { name, .. } | ItemKind::Enum { name, .. } => name,
        ItemKind::Binding(b) => &b.name,
        ItemKind::State(state) => &state.name,
        ItemKind::Derive(derived) => &derived.name,
    });
    unique("declaration", declarations, &mut errors);

    for item in &program.items {
        match &item.kind {
            ItemKind::Function(f) => {
                unique("type parameter", f.generics.iter(), &mut errors);
                unique("parameter", f.params.iter().map(|p| &p.name), &mut errors);
            }
            ItemKind::Struct {
                generics, fields, ..
            } => {
                unique("type parameter", generics.iter(), &mut errors);
                unique("field", fields.iter().map(|p| &p.name), &mut errors);
            }
            ItemKind::Enum {
                generics, variants, ..
            } => {
                unique("type parameter", generics.iter(), &mut errors);
                unique("variant", variants.iter().map(|v| &v.name), &mut errors);
            }
            ItemKind::Binding(_) | ItemKind::State(_) | ItemKind::Derive(_) => {}
        }
    }
    errors
}

/// Reports repeated names within one declaration list.
pub(crate) fn unique<'a>(
    what: &str,
    names: impl Iterator<Item = &'a Ident>,
    errors: &mut Vec<Diagnostic>,
) {
    let mut seen = HashMap::new();
    for ident in names {
        if let Some(first) = seen.insert(ident.name.as_str(), ident.span) {
            errors.push(
                Diagnostic::name(format!("duplicate {what} `{}`", ident.name), ident.span)
                    .note("first declared here", first),
            );
        }
    }
}
