//! Phase 2: name resolution and static type checking.
//!
//! `collect` gathers every module-level declaration first, so declaration order
//! does not matter. `check` then walks initializers and function bodies,
//! resolving names through `symbols` and typing expressions with `types`.
//! The rules are documented in `docs/phase2-semantics.md`.
mod builtins;
mod check;
mod collect;
mod symbols;
pub mod types;
pub use check::ResolvedIdentifier;

use crate::ast::Program;
use crate::diagnostic::Diagnostic;
use crate::diagnostic::Span;
use crate::{ast, semantic::types::Ty};
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct ParameterInfo {
    pub name: String,
    pub ty: Ty,
    pub span: Span,
}
#[derive(Debug, Clone, PartialEq)]
pub struct FunctionInfo {
    pub name: String,
    pub generics: Vec<String>,
    pub params: Vec<ParameterInfo>,
    pub result: Ty,
    pub span: Span,
}
#[derive(Debug, Clone, PartialEq)]
pub struct GlobalInfo {
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub span: Span,
}
#[derive(Debug, Clone, PartialEq)]
pub enum TypeShapeInfo {
    Struct(Vec<(String, Ty)>),
    Enum(Vec<(String, Vec<Ty>)>),
}
#[derive(Debug, Clone, PartialEq)]
pub struct TypeInfo {
    pub name: String,
    pub generics: Vec<String>,
    pub shape: TypeShapeInfo,
    pub span: Span,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphNodeKind {
    State,
    Derived,
}
#[derive(Debug, Clone, PartialEq)]
pub struct GraphNodeInfo {
    pub id: usize,
    pub name: String,
    pub kind: GraphNodeKind,
    pub ty: Ty,
    pub dependencies: Vec<usize>,
    pub span: Span,
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct AnalysisInfo {
    pub expression_types: HashMap<Span, Ty>,
    pub functions: Vec<FunctionInfo>,
    pub globals: Vec<GlobalInfo>,
    pub types: Vec<TypeInfo>,
    pub graph_nodes: Vec<GraphNodeInfo>,
    pub resolved_names: HashMap<Span, check::ResolvedIdentifier>,
}

const MAX_ERRORS: usize = 100;
/// Expression checking recurses, so it gets its own stack of a known size.
const STACK_BYTES: usize = 32 * 1024 * 1024;

/// Returns every semantic error in source order; empty means the program is valid.
pub fn analyze(program: &Program) -> Vec<Diagnostic> {
    analyze_with_info(program).0
}

/// Runs the same checker as [`analyze`] and returns its resolved semantic snapshot.
pub fn analyze_with_info(program: &Program) -> (Vec<Diagnostic>, AnalysisInfo) {
    let (mut errors, info) = std::thread::scope(|scope| {
        let worker = std::thread::Builder::new()
            .stack_size(STACK_BYTES)
            .spawn_scoped(scope, || {
                let mut errors = Vec::new();
                let mut env = collect::collect(program, &mut errors);
                let (expression_types, resolved_names) =
                    check::check_program(program, &mut env, &mut errors);
                errors.sort_by_key(|e| e.span.start);
                errors.truncate(MAX_ERRORS);
                let functions = env
                    .functions
                    .iter()
                    .enumerate()
                    .filter_map(|(i, sig)| {
                        let f = program
                            .items
                            .iter()
                            .filter_map(|item| match &item.kind {
                                ast::ItemKind::Function(f) => Some(f),
                                _ => None,
                            })
                            .nth(i)?;
                        let parameter_info = f
                            .params
                            .iter()
                            .zip(&sig.params)
                            .map(|(p, ty)| ParameterInfo {
                                name: p.name.name.clone(),
                                ty: ty.clone(),
                                span: p.name.span,
                            })
                            .collect();
                        Some(FunctionInfo {
                            name: f.name.name.clone(),
                            generics: sig.generics.clone(),
                            params: parameter_info,
                            result: sig.result.clone(),
                            span: f.name.span,
                        })
                    })
                    .collect();
                let globals = env
                    .values
                    .iter()
                    .enumerate()
                    .filter_map(|(i, value)| {
                        let b = program
                            .items
                            .iter()
                            .filter_map(|item| match &item.kind {
                                ast::ItemKind::Binding(b) => Some(b),
                                _ => None,
                            })
                            .nth(i)?;
                        Some(GlobalInfo {
                            name: b.name.name.clone(),
                            ty: value.ty.clone()?,
                            mutable: b.kind == ast::BindingKind::Var,
                            span: b.name.span,
                        })
                    })
                    .collect();
                let types = env
                    .types
                    .iter()
                    .filter_map(|def| {
                        let span = env.spans.get(&def.name).copied()?;
                        let shape = match &def.shape {
                            collect::Shape::Struct(fields) => TypeShapeInfo::Struct(fields.clone()),
                            collect::Shape::Enum(variants) => TypeShapeInfo::Enum(variants.clone()),
                        };
                        Some(TypeInfo {
                            name: def.name.clone(),
                            generics: def.generics.clone(),
                            shape,
                            span,
                        })
                    })
                    .collect();
                let graph_nodes = env
                    .graph_nodes
                    .iter()
                    .enumerate()
                    .filter_map(|(id, node)| {
                        Some(GraphNodeInfo {
                            id,
                            name: node.name.clone(),
                            kind: node.kind,
                            ty: node.ty.clone()?,
                            dependencies: node.dependencies.clone(),
                            span: node.span,
                        })
                    })
                    .collect();
                (
                    errors,
                    AnalysisInfo {
                        expression_types,
                        functions,
                        globals,
                        types,
                        graph_nodes,
                        resolved_names,
                    },
                )
            })
            .expect("cannot start the analysis thread");
        match worker.join() {
            Ok(result) => result,
            Err(panic) => std::panic::resume_unwind(panic),
        }
    });
    if errors.is_empty() {
        let ownership_errors = std::thread::scope(|scope| {
            let worker = std::thread::Builder::new()
                .stack_size(STACK_BYTES)
                .spawn_scoped(scope, || crate::ownership::analyze(program, &info))
                .expect("cannot start the ownership analysis thread");
            match worker.join() {
                Ok(found) => found,
                Err(panic) => std::panic::resume_unwind(panic),
            }
        });
        errors.extend(ownership_errors);
    }
    errors.sort_by_key(|e| e.span.start);
    errors.truncate(MAX_ERRORS);
    (errors, info)
}
