//! First pass: record imports, types, signatures and module-level values.
use super::builtins;
use super::symbols::{closest, Global};
use super::types::Ty;
use super::GraphNodeKind;
use crate::ast::*;
use crate::diagnostic::{Diagnostic, Span};
use crate::validate::unique;
use std::collections::HashMap;
use std::collections::HashSet;

pub struct TypeDef {
    pub name: String,
    pub generics: Vec<String>,
    pub shape: Shape,
}

pub enum Shape {
    Struct(Vec<(String, Ty)>),
    Enum(Vec<(String, Vec<Ty>)>),
}

pub struct Signature {
    pub generics: Vec<String>,
    pub params: Vec<Ty>,
    pub result: Ty,
}

pub struct Value {
    pub kind: BindingKind,
    /// The annotation, or the inferred type once the initializer is checked.
    pub ty: Option<Ty>,
}

pub struct GraphNode {
    pub name: String,
    pub kind: GraphNodeKind,
    pub ty: Option<Ty>,
    pub dependencies: Vec<usize>,
    pub span: Span,
}

#[derive(Default)]
pub struct Env {
    pub globals: HashMap<String, Global>,
    pub spans: HashMap<String, Span>,
    pub types: Vec<TypeDef>,
    /// In the order the functions appear in the program.
    pub functions: Vec<Signature>,
    /// In the order the bindings appear in the program.
    pub values: Vec<Value>,
    /// In the order graph cells appear in the program.
    pub graph_nodes: Vec<GraphNode>,
}

impl Env {
    pub fn show(&self, ty: &Ty) -> String {
        let list = |args: &[Ty]| {
            args.iter()
                .map(|a| self.show(a))
                .collect::<Vec<_>>()
                .join(", ")
        };
        match ty {
            Ty::List(a) => format!("List<{}>", self.show(a)),
            Ty::Array(a, n) => format!("Array<{}, {n}>", self.show(a)),
            Ty::Map(k, v) => format!("Map<{}, {}>", self.show(k), self.show(v)),
            Ty::Range(a) => format!("Range<{}>", self.show(a)),
            Ty::Ref {
                mutable: true,
                inner,
            } => format!("&mut {}", self.show(inner)),
            Ty::Ref {
                mutable: false,
                inner,
            } => format!("&{}", self.show(inner)),
            Ty::Named(id, args) if args.is_empty() => self.types[*id].name.clone(),
            Ty::Named(id, args) => format!("{}<{}>", self.types[*id].name, list(args)),
            Ty::Param(name) => name.clone(),
            Ty::Var(_) | Ty::Error => "_".to_string(),
            primitive => format!("{primitive:?}"),
        }
    }

    /// Converts a written type, reporting unknown names and wrong arity.
    pub fn resolve_type(
        &self,
        ty: &Type,
        generics: &[String],
        anchor: Span,
        errors: &mut Vec<Diagnostic>,
    ) -> Ty {
        match ty {
            Type::Ref { mutable, inner } => Ty::Ref {
                mutable: *mutable,
                inner: Box::new(self.resolve_type(inner, generics, anchor, errors)),
            },
            Type::Length(n) => {
                errors.push(Diagnostic::typing(
                    format!("expected a type, found the number `{n}`"),
                    anchor,
                ));
                Ty::Error
            }
            Type::Named { path, args } => self.resolve_named(path, args, generics, errors),
        }
    }

    fn resolve_named(
        &self,
        path: &[Ident],
        args: &[Type],
        generics: &[String],
        errors: &mut Vec<Diagnostic>,
    ) -> Ty {
        let span = path[0].span.to(path[path.len() - 1].span);
        let name = path
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(".");
        if matches!(self.globals.get(&path[0].name), Some(Global::Module(false))) {
            return Ty::Error;
        }
        let is_param = generics.contains(&name);
        let global = self.globals.get(&name);
        let expected = if is_param {
            0
        } else if let Some(n) = builtins::arity(&name) {
            n
        } else if let Some(Global::Type(id)) = global {
            self.types[*id].generics.len()
        } else {
            let mut error = if global.is_some() {
                Diagnostic::name(format!("`{name}` is not a type"), span)
            } else {
                Diagnostic::name(format!("undefined type `{name}`"), span)
            };
            let known = builtins::TYPES
                .iter()
                .map(|t| t.0)
                .chain(self.types.iter().map(|t| t.name.as_str()));
            if let Some(near) = closest(&name, known.chain(generics.iter().map(String::as_str))) {
                error = error.help(format!("did you mean `{near}`?"));
            }
            errors.push(error);
            return Ty::Error;
        };
        if args.len() != expected {
            errors.push(Diagnostic::typing(
                format!(
                    "type `{name}` takes {expected} type argument(s), found {}",
                    args.len()
                ),
                span,
            ));
            return Ty::Error;
        }
        if name == "Array" && !is_param {
            let element = self.resolve_type(&args[0], generics, span, errors);
            let Type::Length(length) = args[1] else {
                errors.push(
                    Diagnostic::typing("the second argument of `Array` must be a length", span)
                        .help("write `Array<Float, 10>`, or use `List<T>` for any length"),
                );
                return Ty::Error;
            };
            return Ty::Array(Box::new(element), length);
        }
        let mut args: Vec<Ty> = args
            .iter()
            .map(|a| self.resolve_type(a, generics, span, errors))
            .collect();
        if is_param {
            return Ty::Param(name);
        }
        if let Some(Global::Type(id)) = global {
            return Ty::Named(*id, args);
        }
        match name.as_str() {
            "List" => Ty::List(Box::new(args.remove(0))),
            "Map" => {
                let (mut key, value) = (args.remove(0), args.remove(0));
                if !matches!(
                    key,
                    Ty::Integer | Ty::Boolean | Ty::Text | Ty::Character | Ty::Error
                ) {
                    errors.push(Diagnostic::typing(
                        format!("`{}` cannot be a map key", self.show(&key)),
                        span,
                    ));
                    key = Ty::Error;
                }
                Ty::Map(Box::new(key), Box::new(value))
            }
            other => builtins::primitive(other).unwrap_or(Ty::Error),
        }
    }
}

fn names(idents: &[Ident]) -> Vec<String> {
    idents.iter().map(|i| i.name.clone()).collect()
}

fn declare(env: &mut Env, ident: &Ident, global: Global, errors: &mut Vec<Diagnostic>) {
    if builtins::arity(&ident.name).is_some() {
        errors.push(Diagnostic::name(
            format!("`{}` is a built-in type name", ident.name),
            ident.span,
        ));
    } else if let Some(first) = env.spans.get(&ident.name) {
        errors.push(
            Diagnostic::name(
                format!("duplicate declaration `{}`", ident.name),
                ident.span,
            )
            .note("first declared here", *first)
            .help("rename one of the declarations"),
        );
    } else {
        env.globals.insert(ident.name.clone(), global);
        env.spans.insert(ident.name.clone(), ident.span);
    }
}

pub fn collect(program: &Program, errors: &mut Vec<Diagnostic>) -> Env {
    let mut env = Env::default();

    for import in &program.uses {
        let path = import
            .path
            .iter()
            .map(|p| p.name.as_str())
            .collect::<Vec<_>>()
            .join(".");
        let known = path == builtins::CONSOLE;
        let span = import.path[0]
            .span
            .to(import.path[import.path.len() - 1].span);
        if !known {
            errors.push(
                Diagnostic::name(format!("unknown module `{path}`"), span)
                    .help(format!("only `{}` is available so far", builtins::CONSOLE)),
            );
        }
        let alias = import
            .alias
            .as_ref()
            .unwrap_or(&import.path[import.path.len() - 1]);
        declare(&mut env, alias, Global::Module(known), errors);
    }

    // Register every name before resolving any type, so order does not matter.
    let (mut functions, mut values, mut graph_nodes) = (0, 0, 0);
    for item in &program.items {
        let (name, global) = match &item.kind {
            ItemKind::Function(f) => {
                functions += 1;
                (&f.name, Global::Function(functions - 1))
            }
            ItemKind::Binding(b) => {
                values += 1;
                (&b.name, Global::Value(values - 1))
            }
            ItemKind::State(state) => {
                let id = graph_nodes;
                graph_nodes += 1;
                env.graph_nodes.push(GraphNode {
                    name: state.name.name.clone(),
                    kind: GraphNodeKind::State,
                    ty: None,
                    dependencies: Vec::new(),
                    span: state.name.span,
                });
                (&state.name, Global::GraphNode(id))
            }
            ItemKind::Derive(derived) => {
                let id = graph_nodes;
                graph_nodes += 1;
                env.graph_nodes.push(GraphNode {
                    name: derived.name.name.clone(),
                    kind: GraphNodeKind::Derived,
                    ty: None,
                    dependencies: Vec::new(),
                    span: derived.name.span,
                });
                (&derived.name, Global::GraphNode(id))
            }
            ItemKind::Struct { name, generics, .. } | ItemKind::Enum { name, generics, .. } => {
                env.types.push(TypeDef {
                    name: name.name.clone(),
                    generics: names(generics),
                    shape: Shape::Struct(Vec::new()),
                });
                (name, Global::Type(env.types.len() - 1))
            }
        };
        declare(&mut env, name, global, errors);
    }

    let (mut next_type, mut next_graph_node) = (0, 0);
    for item in &program.items {
        match &item.kind {
            ItemKind::Struct {
                generics, fields, ..
            } => {
                unique("type parameter", generics.iter(), errors);
                unique("field", fields.iter().map(|p| &p.name), errors);
                let params = names(generics);
                let fields = fields
                    .iter()
                    .map(|p| {
                        (
                            p.name.name.clone(),
                            env.resolve_type(&p.ty, &params, p.name.span, errors),
                        )
                    })
                    .collect();
                env.types[next_type].shape = Shape::Struct(fields);
                next_type += 1;
            }
            ItemKind::Enum {
                generics, variants, ..
            } => {
                unique("type parameter", generics.iter(), errors);
                unique("variant", variants.iter().map(|v| &v.name), errors);
                let params = names(generics);
                let variants = variants
                    .iter()
                    .map(|v| {
                        let payload = v
                            .payload
                            .iter()
                            .map(|t| env.resolve_type(t, &params, v.name.span, errors))
                            .collect();
                        (v.name.name.clone(), payload)
                    })
                    .collect();
                env.types[next_type].shape = Shape::Enum(variants);
                next_type += 1;
            }
            ItemKind::Function(f) => {
                unique("type parameter", f.generics.iter(), errors);
                unique("parameter", f.params.iter().map(|p| &p.name), errors);
                let generics = names(&f.generics);
                let params = f
                    .params
                    .iter()
                    .map(|p| env.resolve_type(&p.ty, &generics, p.name.span, errors))
                    .collect();
                let result = f.return_type.as_ref().map_or(Ty::Unit, |t| {
                    env.resolve_type(t, &generics, f.name.span, errors)
                });
                env.functions.push(Signature {
                    generics,
                    params,
                    result,
                });
            }
            ItemKind::Binding(b) => {
                let ty =
                    b.ty.as_ref()
                        .map(|t| env.resolve_type(t, &[], b.name.span, errors));
                env.values.push(Value { kind: b.kind, ty });
            }
            ItemKind::State(state) => {
                let ty = env.resolve_type(&state.ty, &[], state.name.span, errors);
                env.graph_nodes[next_graph_node].ty = Some(ty);
                next_graph_node += 1;
            }
            ItemKind::Derive(derived) => {
                let ty = env.resolve_type(&derived.ty, &[], derived.name.span, errors);
                let mut dependencies = Vec::new();
                let mut seen = HashSet::new();
                for dependency in &derived.dependencies {
                    if !seen.insert(dependency.name.as_str()) {
                        errors.push(Diagnostic::name(
                            format!("duplicate dependency `{}`", dependency.name),
                            dependency.span,
                        ));
                        continue;
                    }
                    match env.globals.get(&dependency.name) {
                        Some(Global::GraphNode(id)) => dependencies.push(*id),
                        Some(_) => errors.push(Diagnostic::name(
                            format!("`{}` is not a graph cell", dependency.name),
                            dependency.span,
                        )),
                        None => errors.push(Diagnostic::name(
                            format!("undefined graph dependency `{}`", dependency.name),
                            dependency.span,
                        )),
                    }
                }
                let node = &mut env.graph_nodes[next_graph_node];
                node.ty = Some(ty);
                node.dependencies = dependencies;
                next_graph_node += 1;
            }
        }
    }
    reject_graph_cycles(&env, errors);
    reject_endless_types(&mut env, errors);
    env
}

fn reject_graph_cycles(env: &Env, errors: &mut Vec<Diagnostic>) {
    #[derive(Clone, Copy, PartialEq)]
    enum State {
        New,
        Open,
        Done,
    }
    let mut states = vec![State::New; env.graph_nodes.len()];
    for root in 0..env.graph_nodes.len() {
        if env.graph_nodes[root].kind != GraphNodeKind::Derived || states[root] == State::Done {
            continue;
        }
        let mut stack = vec![(root, 0)];
        while let Some((index, next)) = stack.pop() {
            if states[index] == State::Done || (next == 0 && states[index] == State::Open) {
                continue;
            }
            states[index] = State::Open;
            if let Some(&dependency) = env.graph_nodes[index].dependencies.get(next) {
                stack.push((index, next + 1));
                if env.graph_nodes[dependency].kind != GraphNodeKind::Derived {
                    continue;
                }
                match states[dependency] {
                    State::New => stack.push((dependency, 0)),
                    State::Open => {
                        let node = &env.graph_nodes[dependency];
                        errors.push(
                            Diagnostic::name(
                                format!("cyclic relationship dependency involving `{}`", node.name),
                                node.span,
                            )
                            .help("break the derived-cell dependency cycle"),
                        );
                    }
                    State::Done => {}
                }
            } else {
                states[index] = State::Done;
            }
        }
    }
}

/// Reports types that always contain themselves, so no value could be built.
/// Lists, maps and references break the cycle, as does a non-recursive variant.
fn reject_endless_types(env: &mut Env, errors: &mut Vec<Diagnostic>) {
    fn finite(ty: &Ty, done: &[bool]) -> bool {
        match ty {
            Ty::Named(id, _) => done[*id],
            Ty::Array(element, length) => *length == 0 || finite(element, done),
            _ => true,
        }
    }
    let mut done = vec![false; env.types.len()];
    loop {
        let mut changed = false;
        for (id, def) in env.types.iter().enumerate() {
            let buildable = match &def.shape {
                Shape::Struct(fields) => fields.iter().all(|f| finite(&f.1, &done)),
                Shape::Enum(variants) => {
                    variants.is_empty()
                        || variants
                            .iter()
                            .any(|v| v.1.iter().all(|t| finite(t, &done)))
                }
            };
            if buildable && !done[id] {
                done[id] = true;
                changed = true;
            }
        }
        if changed {
            continue;
        }
        // Report one type, assume it is fine, and see what is still endless.
        let Some(id) = done.iter().position(|d| !d) else {
            break;
        };
        let name = &env.types[id].name;
        if let Some(span) = env.spans.get(name) {
            errors.push(
                Diagnostic::typing(
                    format!("type `{name}` can never be constructed: it always contains itself"),
                    *span,
                )
                .help("put the recursive part in a `List`, or add a variant without it"),
            );
        }
        done[id] = true;
    }
}
