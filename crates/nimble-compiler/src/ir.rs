//! Typed, parser-independent Nimble intermediate representation.
pub use crate::semantic::types::Ty;
use crate::{
    ast,
    diagnostic::{Diagnostic, Span},
};
use std::collections::{HashMap, HashSet};
use std::fmt;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FunctionId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct BlockId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ValueId(pub u32);
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalId(pub u32);
#[derive(Debug, Clone, PartialEq)]
pub enum Constant {
    Integer(i64),
    Float(f64),
    Boolean(bool),
    Character(char),
    Text(String),
    Unit,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Operand {
    Constant(Constant),
    Local(LocalId),
    Parameter(u32),
    Value(ValueId),
    Global(String),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlaceRef {
    Local(LocalId),
    Parameter(u32),
}
/// A mutable storage location, independent of parser AST nodes.
#[derive(Debug, Clone, PartialEq)]
pub enum Place {
    Local(LocalId),
    Parameter(u32),
    Global(String),
    Deref(Operand),
    Field { base: Box<Place>, name: String },
    Index { base: Box<Place>, index: Operand },
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    Div,
    Rem,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    And,
    Or,
}
#[derive(Debug, Clone, PartialEq)]
pub enum InstructionKind {
    Load(Constant),
    Read(LocalId),
    GraphRead {
        node_id: usize,
    },
    GraphUpdate {
        node_id: usize,
        value: Operand,
    },
    Write(LocalId, Operand),
    WriteGlobal {
        name: String,
        value: Operand,
    },
    StoreThrough {
        reference: Operand,
        value: Operand,
    },
    StorePlace {
        place: Place,
        value: Operand,
    },
    Binary {
        op: BinOp,
        left: Operand,
        right: Operand,
    },
    Not(Operand),
    Negate(Operand),
    Convert {
        value: Operand,
        to: Ty,
    },
    Call {
        function: FunctionId,
        args: Vec<Operand>,
    },
    CallBuiltin {
        name: String,
        args: Vec<Operand>,
    },
    Construct {
        ty: Ty,
        fields: Vec<(String, Operand)>,
    },
    Field {
        object: Operand,
        name: String,
    },
    MakeList {
        elements: Vec<Operand>,
    },
    MakeMap {
        entries: Vec<(Operand, Operand)>,
    },
    Index {
        object: Operand,
        index: Operand,
    },
    BorrowPlace {
        place: PlaceRef,
        mutable: bool,
    },
    Deref {
        operand: Operand,
    },
    ConstructVariant {
        ty: Ty,
        variant: String,
        args: Vec<Operand>,
    },
    MakeRange {
        start: Operand,
        end: Operand,
    },
    IterHasNext {
        iterable: Operand,
        cursor: LocalId,
    },
    IterCurrent {
        iterable: Operand,
        cursor: LocalId,
    },
    IterAdvance {
        cursor: LocalId,
    },
}
#[derive(Debug, Clone, PartialEq)]
pub struct Instruction {
    pub result: Option<ValueId>,
    pub ty: Ty,
    pub kind: InstructionKind,
    pub span: Span,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Terminator {
    Branch(BlockId),
    Conditional {
        condition: Operand,
        then_block: BlockId,
        else_block: BlockId,
    },
    Return(Option<Operand>),
    Unreachable,
}
#[derive(Debug, Clone, PartialEq)]
pub struct BasicBlock {
    pub id: BlockId,
    pub instructions: Vec<Instruction>,
    pub terminator: Option<Terminator>,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: String,
    pub ty: Ty,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    pub id: LocalId,
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub id: FunctionId,
    pub name: String,
    pub span: Span,
    pub generics: Vec<String>,
    pub params: Vec<Parameter>,
    pub locals: Vec<Local>,
    pub return_type: Ty,
    pub blocks: Vec<BasicBlock>,
    pub entry: BlockId,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Global {
    pub name: String,
    pub ty: Ty,
    pub initializer: Option<Operand>,
    pub mutable: bool,
    pub span: Span,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GraphCellKind {
    State,
    Derived,
}
#[derive(Debug, Clone, PartialEq)]
pub struct GraphNode {
    pub id: usize,
    pub name: String,
    pub ty: Ty,
    pub kind: GraphCellKind,
    pub initializer: Option<Constant>,
    pub compute: Option<FunctionId>,
    pub dependencies: Vec<usize>,
    pub span: Span,
}
#[derive(Debug, Clone, PartialEq)]
pub struct TypeDecl {
    pub id: usize,
    pub name: String,
    pub generics: Vec<String>,
    pub shape: crate::semantic::TypeShapeInfo,
    pub span: Span,
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Module {
    pub functions: Vec<Function>,
    pub globals: Vec<Global>,
    pub graph_nodes: Vec<GraphNode>,
    pub types: Vec<TypeDecl>,
}

impl fmt::Display for Module {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "module {{")?;
        for global in &self.globals {
            writeln!(
                f,
                "  global {}: {:?}{}{}",
                global.name,
                global.ty,
                if global.mutable { " mut" } else { "" },
                global
                    .initializer
                    .as_ref()
                    .map_or(String::new(), |value| format!(" = {value:?}"))
            )?;
        }
        for ty in &self.types {
            writeln!(
                f,
                "  type {}{}",
                ty.name,
                match &ty.shape {
                    crate::semantic::TypeShapeInfo::Struct(fields) => format!(
                        " struct {}",
                        fields
                            .iter()
                            .map(|(n, t)| format!("{n}: {t:?}"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                    crate::semantic::TypeShapeInfo::Enum(variants) => format!(
                        " enum {}",
                        variants
                            .iter()
                            .map(|(n, p)| if p.is_empty() {
                                n.clone()
                            } else {
                                format!(
                                    "{n}({})",
                                    p.iter()
                                        .map(|t| format!("{t:?}"))
                                        .collect::<Vec<_>>()
                                        .join(", ")
                                )
                            })
                            .collect::<Vec<_>>()
                            .join(" | ")
                    ),
                }
            )?;
        }
        for node in &self.graph_nodes {
            writeln!(
                f,
                "  graph {} {}: {:?} deps={:?}{}{}",
                node.id,
                node.name,
                node.ty,
                node.dependencies,
                node.initializer
                    .as_ref()
                    .map_or(String::new(), |value| format!(" = {value:?}")),
                node.compute.map_or(String::new(), |function| format!(
                    " compute=#{}",
                    function.0
                ))
            )?;
        }
        for function in &self.functions {
            write!(
                f,
                "\n  fn {}{}#{}(",
                function.name,
                if function.generics.is_empty() {
                    String::new()
                } else {
                    format!("<{}>", function.generics.join(", "))
                },
                function.id.0
            )?;
            for (i, param) in function.params.iter().enumerate() {
                if i > 0 {
                    write!(f, ", ")?;
                }
                write!(f, "{}: {:?}", param.name, param.ty)?;
            }
            writeln!(f, ") -> {:?} {{", function.return_type)?;
            for local in &function.locals {
                writeln!(
                    f,
                    "    local %l{} {}: {:?}{}",
                    local.id.0,
                    local.name,
                    local.ty,
                    if local.mutable { " mut" } else { "" }
                )?;
            }
            for block in &function.blocks {
                writeln!(f, "    bb{}:", block.id.0)?;
                for instruction in &block.instructions {
                    if let Some(id) = instruction.result {
                        write!(f, "      %{}: {:?} = ", id.0, instruction.ty)?;
                    } else {
                        write!(f, "      ")?;
                    }
                    writeln!(f, "{:?}", instruction.kind)?;
                }
                match &block.terminator {
                    Some(Terminator::Branch(target)) => writeln!(f, "      br bb{}", target.0)?,
                    Some(Terminator::Conditional {
                        condition,
                        then_block,
                        else_block,
                    }) => writeln!(
                        f,
                        "      br_if {condition:?}, bb{}, bb{}",
                        then_block.0, else_block.0
                    )?,
                    Some(Terminator::Return(Some(value))) => writeln!(f, "      return {value:?}")?,
                    Some(Terminator::Return(None)) => writeln!(f, "      return")?,
                    Some(Terminator::Unreachable) => writeln!(f, "      unreachable")?,
                    None => writeln!(f, "      <missing terminator>")?,
                }
            }
            writeln!(f, "  }}")?;
        }
        writeln!(f, "}}")
    }
}

/// Validate references and structural invariants without panicking.
pub fn validate(module: &Module) -> Vec<Diagnostic> {
    let mut errors = Vec::new();
    let mut functions = std::collections::HashMap::new();
    let mut function_names = HashSet::new();
    for function in &module.functions {
        if functions.insert(function.id, function).is_some() {
            errors.push(Diagnostic::typing(
                format!("duplicate IR function id {}", function.id.0),
                function_span(function),
            ));
        }
        if !function_names.insert(function.name.as_str()) {
            errors.push(Diagnostic::typing(
                format!("duplicate IR function `{}`", function.name),
                function_span(function),
            ));
        }
    }
    let mut globals = std::collections::HashMap::new();
    for global in &module.globals {
        if globals.insert(global.name.as_str(), global).is_some() {
            errors.push(Diagnostic::typing(
                format!("duplicate IR global `{}`", global.name),
                global.span,
            ));
        }
    }
    for global in &module.globals {
        if let Some(initializer) = &global.initializer {
            if let Some(ty) = operand_type(initializer, &[], &[], &globals) {
                if !compatible(&global.ty, &ty) {
                    errors.push(Diagnostic::typing(
                        format!(
                            "global `{}` initializer has type {:?}, expected {:?}",
                            global.name, ty, global.ty
                        ),
                        global.span,
                    ));
                }
            } else {
                errors.push(Diagnostic::typing(
                    format!(
                        "global `{}` initializer references an invalid operand",
                        global.name
                    ),
                    global.span,
                ));
            }
        }
    }
    let pure_functions = ir_pure_functions(module, &globals);
    let compute_functions: HashSet<FunctionId> = module
        .graph_nodes
        .iter()
        .filter(|node| node.kind == GraphCellKind::Derived)
        .filter_map(|node| node.compute)
        .collect();
    let mut type_ids = HashSet::new();
    let mut type_names = HashSet::new();
    for ty in &module.types {
        if !type_ids.insert(ty.id) {
            errors.push(Diagnostic::typing(
                format!("duplicate type id {}", ty.id),
                ty.span,
            ));
        }
        if !type_names.insert(ty.name.as_str()) {
            errors.push(Diagnostic::typing(
                format!("duplicate IR type `{}`", ty.name),
                ty.span,
            ));
        }
    }

    for ty in &module.types {
        let declared: Vec<&Ty> = match &ty.shape {
            crate::semantic::TypeShapeInfo::Struct(fields) => {
                fields.iter().map(|(_, t)| t).collect()
            }
            crate::semantic::TypeShapeInfo::Enum(variants) => {
                variants.iter().flat_map(|(_, payload)| payload).collect()
            }
        };
        for field in declared {
            if !type_valid_for(field, &type_ids, &ty.generics) {
                errors.push(Diagnostic::typing(
                    format!("type `{}` contains an invalid field type", ty.name),
                    ty.span,
                ));
            }
        }
    }
    for global in &module.globals {
        if !type_is_valid(&global.ty, &type_ids) {
            errors.push(Diagnostic::typing(
                format!("global `{}` has an invalid type", global.name),
                global.span,
            ));
        }
    }

    let mut graph_nodes = HashMap::new();
    let mut graph_names = HashSet::new();
    for (position, node) in module.graph_nodes.iter().enumerate() {
        if node.id != position {
            errors.push(Diagnostic::typing(
                format!(
                    "graph node ID {} is not its deterministic position {position}",
                    node.id
                ),
                node.span,
            ));
        }
        if graph_nodes.insert(node.id, node).is_some() {
            errors.push(Diagnostic::typing(
                format!("duplicate graph node ID {}", node.id),
                node.span,
            ));
        }
        if !graph_names.insert(node.name.as_str())
            || function_names.contains(node.name.as_str())
            || globals.contains_key(node.name.as_str())
            || type_names.contains(node.name.as_str())
        {
            errors.push(Diagnostic::typing(
                format!("duplicate module declaration `{}`", node.name),
                node.span,
            ));
        }
        if !type_is_valid(&node.ty, &type_ids) {
            errors.push(Diagnostic::typing(
                format!("graph node `{}` has an invalid type", node.name),
                node.span,
            ));
        }
        if type_contains_reference(&node.ty, &module.types, &mut HashSet::new()) {
            errors.push(Diagnostic::typing(
                format!("graph node `{}` contains a reference type", node.name),
                node.span,
            ));
        }
        match node.kind {
            GraphCellKind::State => {
                if node.initializer.is_none()
                    || node.compute.is_some()
                    || !node.dependencies.is_empty()
                {
                    errors.push(Diagnostic::typing(
                        format!(
                            "state graph node `{}` has invalid initializer or dependency metadata",
                            node.name
                        ),
                        node.span,
                    ));
                }
                if let Some(initializer) = &node.initializer {
                    if !compatible(&node.ty, &constant_type(initializer)) {
                        errors.push(Diagnostic::typing(
                            format!(
                                "state graph node `{}` initializer has the wrong type",
                                node.name
                            ),
                            node.span,
                        ));
                    }
                }
            }
            GraphCellKind::Derived => {
                if node.initializer.is_some() {
                    errors.push(Diagnostic::typing(
                        format!(
                            "derived graph node `{}` cannot have a source initializer",
                            node.name
                        ),
                        node.span,
                    ));
                }
                match node.compute.and_then(|id| functions.get(&id).copied()) {
                    None => errors.push(Diagnostic::typing(
                        format!("derived graph node `{}` has no compute function", node.name),
                        node.span,
                    )),
                    Some(function) => {
                        if !function.params.is_empty()
                            || !function.locals.is_empty()
                            || !function.generics.is_empty()
                            || !compatible(&function.return_type, &node.ty)
                        {
                            errors.push(Diagnostic::typing(
                                format!("derived graph node `{}` has an invalid compute function signature", node.name),
                                node.span,
                            ));
                        }
                        for block in &function.blocks {
                            for instruction in &block.instructions {
                                if matches!(
                                    instruction.kind,
                                    InstructionKind::Write(..)
                                        | InstructionKind::WriteGlobal { .. }
                                        | InstructionKind::StoreThrough { .. }
                                        | InstructionKind::StorePlace { .. }
                                        | InstructionKind::GraphUpdate { .. }
                                        | InstructionKind::CallBuiltin { .. }
                                        | InstructionKind::BorrowPlace { .. }
                                        | InstructionKind::IterAdvance { .. }
                                ) {
                                    errors.push(Diagnostic::typing(
                                        format!("derived compute function `{}` contains a forbidden effect", function.name),
                                        instruction.span,
                                    ));
                                }
                                if let InstructionKind::Call {
                                    function: callee, ..
                                } = instruction.kind
                                {
                                    if !pure_functions.contains(&callee) {
                                        errors.push(Diagnostic::typing(
                                            format!("derived compute function `{}` calls a function not proven pure", function.name),
                                            instruction.span,
                                        ));
                                    }
                                }
                                if let InstructionKind::GraphRead { node_id } = instruction.kind {
                                    if !node.dependencies.contains(&node_id) {
                                        errors.push(Diagnostic::typing(
                                            format!("derived compute function `{}` reads undeclared graph dependency {node_id}", function.name),
                                            instruction.span,
                                        ));
                                    }
                                }
                                if instruction_operands(&instruction.kind).iter().any(|operand| {
                                    matches!(operand, Operand::Global(name) if globals.get(name.as_str()).is_some_and(|global| global.mutable))
                                }) {
                                    errors.push(Diagnostic::typing(
                                        format!("derived compute function `{}` reads a mutable global", function.name),
                                        instruction.span,
                                    ));
                                }
                            }
                            if let Some(terminator) = &block.terminator {
                                if terminator_operands(terminator).iter().any(|operand| {
                                    matches!(operand, Operand::Global(name) if globals.get(name.as_str()).is_some_and(|global| global.mutable))
                                }) {
                                    errors.push(Diagnostic::typing(
                                        format!("derived compute function `{}` reads a mutable global", function.name),
                                        function_span(function),
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut dependencies = HashSet::new();
        for dependency in &node.dependencies {
            if !dependencies.insert(*dependency) {
                errors.push(Diagnostic::typing(
                    format!("graph node `{}` repeats dependency {dependency}", node.name),
                    node.span,
                ));
            }
            if !module
                .graph_nodes
                .iter()
                .any(|candidate| candidate.id == *dependency)
            {
                errors.push(Diagnostic::typing(
                    format!(
                        "graph node `{}` references missing dependency {dependency}",
                        node.name
                    ),
                    node.span,
                ));
            }
        }
    }
    if graph_has_cycle(&graph_nodes) {
        errors.push(Diagnostic::typing(
            "IR graph dependency metadata contains a cycle",
            module
                .graph_nodes
                .first()
                .map_or(Span::new(0, 0), |node| node.span),
        ));
    }

    for function in &module.functions {
        if compute_functions.contains(&function.id) {
            continue;
        }
        for block in &function.blocks {
            for instruction in &block.instructions {
                if let InstructionKind::Call {
                    function: callee, ..
                } = instruction.kind
                {
                    if compute_functions.contains(&callee) {
                        errors.push(Diagnostic::typing(
                            "ordinary IR must not call a derived compute function directly",
                            instruction.span,
                        ));
                    }
                }
            }
        }
    }

    for function in &module.functions {
        let block_map: std::collections::HashMap<_, _> =
            function.blocks.iter().map(|b| (b.id, b)).collect();
        if block_map.len() != function.blocks.len() {
            errors.push(Diagnostic::typing(
                format!("duplicate block id in `{}`", function.name),
                function_span(function),
            ));
        }
        if !block_map.contains_key(&function.entry) {
            errors.push(Diagnostic::typing(
                format!(
                    "entry block {} is missing in `{}`",
                    function.entry.0, function.name
                ),
                function_span(function),
            ));
        }
        let mut param_names = HashSet::new();
        let mut generic_names = HashSet::new();
        for generic in &function.generics {
            if !generic_names.insert(generic.as_str()) {
                errors.push(Diagnostic::typing(
                    format!("duplicate generic parameter `{generic}`"),
                    function.span,
                ));
            }
        }
        for p in &function.params {
            if !param_names.insert(p.name.as_str()) {
                errors.push(Diagnostic::typing(
                    format!("duplicate parameter `{}`", p.name),
                    function_span(function),
                ));
            }
        }
        let mut local_map = std::collections::HashMap::new();
        for local in &function.locals {
            if local_map.insert(local.id, local).is_some() {
                errors.push(Diagnostic::typing(
                    format!("duplicate local id {}", local.id.0),
                    function_span(function),
                ));
            }
            if !type_valid_for(&local.ty, &type_ids, &function.generics) {
                errors.push(Diagnostic::typing(
                    format!("local `{}` has an invalid IR type", local.name),
                    function_span(function),
                ));
            }
        }
        for param in &function.params {
            if !type_valid_for(&param.ty, &type_ids, &function.generics) {
                errors.push(Diagnostic::typing(
                    format!("parameter `{}` has an invalid IR type", param.name),
                    function_span(function),
                ));
            }
        }
        if !type_valid_for(&function.return_type, &type_ids, &function.generics) {
            errors.push(Diagnostic::typing(
                format!("function `{}` has an invalid return type", function.name),
                function_span(function),
            ));
        }
        let mut defs: std::collections::HashMap<ValueId, (BlockId, usize, Ty, Span)> =
            std::collections::HashMap::new();
        for block in &function.blocks {
            for (index, inst) in block.instructions.iter().enumerate() {
                if !type_valid_for(&inst.ty, &type_ids, &function.generics) {
                    errors.push(Diagnostic::typing(
                        "instruction has an invalid result type",
                        inst.span,
                    ));
                }
                if matches!(
                    inst.kind,
                    InstructionKind::Write(..)
                        | InstructionKind::WriteGlobal { .. }
                        | InstructionKind::StoreThrough { .. }
                        | InstructionKind::StorePlace { .. }
                        | InstructionKind::GraphUpdate { .. }
                        | InstructionKind::IterAdvance { .. }
                ) && inst.ty != Ty::Unit
                {
                    errors.push(Diagnostic::typing(
                        "side-effect instruction must have Unit type",
                        inst.span,
                    ));
                }
                if matches!(inst.kind, InstructionKind::StorePlace { .. }) && inst.result.is_some()
                {
                    errors.push(Diagnostic::typing(
                        "projected store cannot define a value",
                        inst.span,
                    ));
                }
                if matches!(inst.kind, InstructionKind::GraphUpdate { .. }) && inst.result.is_some()
                {
                    errors.push(Diagnostic::typing(
                        "graph update cannot define a value",
                        inst.span,
                    ));
                }
                if let Some(id) = inst.result {
                    if defs
                        .insert(id, (block.id, index, inst.ty.clone(), inst.span))
                        .is_some()
                    {
                        errors.push(Diagnostic::typing(
                            format!("value {} is defined more than once", id.0),
                            inst.span,
                        ));
                    }
                }
            }
        }
        let mut edges: std::collections::HashMap<BlockId, Vec<BlockId>> =
            std::collections::HashMap::new();
        for block in &function.blocks {
            match &block.terminator {
                Some(Terminator::Branch(to)) => edges.entry(block.id).or_default().push(*to),
                Some(Terminator::Conditional {
                    then_block,
                    else_block,
                    ..
                }) => {
                    edges
                        .entry(block.id)
                        .or_default()
                        .extend([*then_block, *else_block]);
                }
                _ => {}
            }
        }
        for (from, tos) in &edges {
            for to in tos {
                if !block_map.contains_key(to) {
                    let span = block_map
                        .get(from)
                        .and_then(|b| b.instructions.last())
                        .map_or(function_span(function), |i| i.span);
                    errors.push(Diagnostic::typing(
                        format!("block {} branches to missing block {}", from.0, to.0),
                        span,
                    ));
                }
            }
        }
        let reachable = reachable_blocks(function.entry, &edges);
        let dom = dominators(function.entry, &reachable, &edges);
        let mut assigned_in: std::collections::HashMap<BlockId, HashSet<LocalId>> = HashMap::new();
        for b in &function.blocks {
            assigned_in.insert(
                b.id,
                if b.id == function.entry {
                    HashSet::new()
                } else {
                    local_map.keys().copied().collect()
                },
            );
        }
        for _ in 0..=function.blocks.len() {
            let mut changed = false;
            for block in &function.blocks {
                if block.id == function.entry || !reachable.contains(&block.id) {
                    continue;
                }
                let preds: Vec<_> = edges
                    .iter()
                    .filter(|(_, to)| to.contains(&block.id))
                    .map(|(from, _)| *from)
                    .collect();
                if preds.is_empty() {
                    continue;
                }
                let mut incoming = local_map.keys().copied().collect::<HashSet<_>>();
                for pred in preds {
                    let mut out = assigned_in.get(&pred).cloned().unwrap_or_default();
                    if let Some(pb) = block_map.get(&pred) {
                        for i in &pb.instructions {
                            if let InstructionKind::Write(id, _) = i.kind {
                                out.insert(id);
                            }
                        }
                    }
                    incoming = incoming.intersection(&out).copied().collect();
                }
                if assigned_in.get(&block.id) != Some(&incoming) {
                    assigned_in.insert(block.id, incoming);
                    changed = true;
                }
            }
            if !changed {
                break;
            }
        }
        let mut writes_per_local = std::collections::HashMap::<LocalId, usize>::new();
        for candidate in &function.blocks {
            for inst in &candidate.instructions {
                if let InstructionKind::Write(id, _) = inst.kind {
                    *writes_per_local.entry(id).or_default() += 1;
                }
            }
        }
        for block in &function.blocks {
            let mut assigned = assigned_in.get(&block.id).cloned().unwrap_or_default();
            for (index, inst) in block.instructions.iter().enumerate() {
                macro_rules! check_operand {
                    ($operand:expr, $span:expr) => {{
                        let operand = $operand;
                        let span = $span;
                        match operand {
                            Operand::Constant(c) => Some(constant_type(c)),
                            Operand::Parameter(i) => function.params.get(*i as usize).map(|p| p.ty.clone()).or_else(|| {
                                errors.push(Diagnostic::typing(format!("parameter index {i} is out of range in `{}`", function.name), span)); None
                            }),
                            Operand::Local(id) => local_map.get(id).map(|l| { if !assigned.contains(id) { errors.push(Diagnostic::typing(format!("local `{}` may be read before it is initialized",l.name),span)); } l.ty.clone() }).or_else(|| {
                                errors.push(Diagnostic::typing(format!("unknown local id {}", id.0), span)); None
                            }),
                            Operand::Global(name) => globals.get(name.as_str()).map(|g| g.ty.clone()).or_else(|| {
                                errors.push(Diagnostic::typing(format!("unknown global `{name}`"), span)); None
                            }),
                            Operand::Value(id) => match defs.get(id) {
                                None => { errors.push(Diagnostic::typing(format!("value {} is used but never defined", id.0), span)); None }
                                Some((def_block, def_index, ty, _)) => {
                                    let dominates = if *def_block == block.id { *def_index < index } else { dom.get(&block.id).is_some_and(|set| set.contains(def_block)) };
                                    if !dominates { errors.push(Diagnostic::typing(format!("value {} is used before its definition dominates this block", id.0), span)); }
                                    Some(ty.clone())
                                }
                            },
                        }
                    }};
                }
                let check_local_read =
                    |id: LocalId,
                     assigned: &HashSet<LocalId>,
                     span: Span,
                     errors: &mut Vec<Diagnostic>| {
                        if !local_map.contains_key(&id) {
                            errors.push(Diagnostic::typing(
                                format!("unknown local id {}", id.0),
                                span,
                            ));
                        } else if !assigned.contains(&id) {
                            errors.push(Diagnostic::typing(
                                format!(
                                    "local `{}` may be read before it is initialized",
                                    local_map[&id].name
                                ),
                                span,
                            ));
                        }
                    };
                let result_ty = match &inst.kind {
                    InstructionKind::Load(c) => Some(constant_type(c)),
                    InstructionKind::Read(id) => {
                        check_local_read(*id, &assigned, inst.span, &mut errors);
                        local_map.get(id).map(|l| l.ty.clone())
                    }
                    InstructionKind::GraphRead { node_id } => graph_nodes
                        .get(node_id)
                        .map(|node| node.ty.clone())
                        .or_else(|| {
                            errors.push(Diagnostic::typing(
                                format!("graph read references missing node {node_id}"),
                                inst.span,
                            ));
                            None
                        }),
                    InstructionKind::GraphUpdate { node_id, value } => {
                        let found = check_operand!(value, inst.span);
                        match graph_nodes.get(node_id) {
                            Some(node) if node.kind == GraphCellKind::State => {
                                if found
                                    .as_ref()
                                    .is_some_and(|found| !compatible(&node.ty, found))
                                {
                                    errors.push(Diagnostic::typing(
                                        format!(
                                            "graph update value has the wrong type for `{}`",
                                            node.name
                                        ),
                                        inst.span,
                                    ));
                                }
                            }
                            Some(node) => errors.push(Diagnostic::typing(
                                format!("graph update targets derived node `{}`", node.name),
                                inst.span,
                            )),
                            None => errors.push(Diagnostic::typing(
                                format!("graph update references missing node {node_id}"),
                                inst.span,
                            )),
                        }
                        Some(Ty::Unit)
                    }
                    InstructionKind::Write(id, value) => {
                        let got = check_operand!(value, inst.span);
                        if let Some(local) = local_map.get(id) {
                            if !local.mutable && writes_per_local.get(id).copied().unwrap_or(0) > 1
                            {
                                errors.push(Diagnostic::typing(
                                    format!(
                                        "immutable local `{}` is written more than once",
                                        local.name
                                    ),
                                    inst.span,
                                ));
                            }
                            if let Some(got) = got {
                                if !compatible(&local.ty, &got) {
                                    errors.push(Diagnostic::typing(
                                        format!(
                                            "write to `{}` has type {:?}, expected {:?}",
                                            local.name, got, local.ty
                                        ),
                                        inst.span,
                                    ));
                                }
                            }
                            assigned.insert(*id);
                        } else {
                            errors.push(Diagnostic::typing(
                                format!("write references unknown local {}", id.0),
                                inst.span,
                            ));
                        }
                        Some(Ty::Unit)
                    }
                    InstructionKind::WriteGlobal { name, value } => {
                        let got = check_operand!(value, inst.span);
                        match globals.get(name.as_str()) {
                            None => errors.push(Diagnostic::typing(
                                format!("unknown global `{name}`"),
                                inst.span,
                            )),
                            Some(global) => {
                                if !global.mutable {
                                    errors.push(Diagnostic::typing(
                                        format!("cannot write immutable global `{name}`"),
                                        inst.span,
                                    ));
                                }
                                if got.as_ref().is_some_and(|ty| !compatible(&global.ty, ty)) {
                                    errors.push(Diagnostic::typing(
                                        format!("write to global `{name}` has the wrong type"),
                                        inst.span,
                                    ));
                                }
                            }
                        }
                        Some(Ty::Unit)
                    }
                    InstructionKind::StoreThrough { reference, value } => {
                        let target = check_operand!(reference, inst.span);
                        let value_ty = check_operand!(value, inst.span);
                        match target {
                            Some(Ty::Ref {
                                mutable: true,
                                inner,
                            }) => {
                                if value_ty
                                    .as_ref()
                                    .is_some_and(|found| !compatible(&inner, found))
                                {
                                    errors.push(Diagnostic::typing(
                                        "stored value does not match referenced type",
                                        inst.span,
                                    ));
                                }
                            }
                            Some(Ty::Ref { mutable: false, .. }) => {
                                errors.push(Diagnostic::typing(
                                    "cannot store through a shared reference",
                                    inst.span,
                                ))
                            }
                            _ => errors.push(Diagnostic::typing(
                                "store target must be a mutable reference",
                                inst.span,
                            )),
                        }
                        Some(Ty::Unit)
                    }
                    InstructionKind::StorePlace { place, value } => {
                        for operand in place_operands(place) {
                            let _ = check_operand!(operand, inst.span);
                        }
                        let found = check_operand!(value, inst.span);
                        let expected = resolve_place_type(
                            place,
                            &function.params,
                            &function.locals,
                            &globals,
                            &module.types,
                            &defs,
                            inst.span,
                            &mut errors,
                        );
                        if let Some(local) = place_local_root(place) {
                            check_local_read(local, &assigned, inst.span, &mut errors);
                        }
                        if let Some((expected, mutable)) = expected {
                            if !mutable {
                                errors.push(Diagnostic::typing(
                                    "assignment target is not mutable",
                                    inst.span,
                                ));
                            }
                            if found
                                .as_ref()
                                .is_some_and(|found| !compatible(&expected, found))
                            {
                                errors.push(Diagnostic::typing(
                                    format!(
                                        "assignment value has type {:?}, expected {:?}",
                                        found.unwrap(),
                                        expected
                                    ),
                                    inst.span,
                                ));
                            }
                        }
                        Some(Ty::Unit)
                    }
                    InstructionKind::Binary { op, left, right } => {
                        let l = check_operand!(left, inst.span);
                        let r = check_operand!(right, inst.span);
                        validate_binary(
                            *op,
                            l.as_ref(),
                            r.as_ref(),
                            &inst.ty,
                            &module.types,
                            inst.span,
                            &mut errors,
                        );
                        Some(inst.ty.clone())
                    }
                    InstructionKind::Not(value) => {
                        if let Some(t) = check_operand!(value, inst.span) {
                            if t != Ty::Boolean {
                                errors.push(Diagnostic::typing(
                                    "boolean negation requires a Boolean operand",
                                    inst.span,
                                ));
                            }
                        }
                        if inst.ty != Ty::Boolean {
                            errors.push(Diagnostic::typing(
                                "boolean negation must produce Boolean",
                                inst.span,
                            ));
                        }
                        Some(Ty::Boolean)
                    }
                    InstructionKind::Negate(value) => {
                        let operand = check_operand!(value, inst.span);
                        if !matches!(operand, Some(Ty::Integer | Ty::Float)) {
                            errors.push(Diagnostic::typing(
                                "numeric negation requires an Integer or Float operand",
                                inst.span,
                            ));
                        }
                        if operand.as_ref().is_some_and(|ty| !compatible(ty, &inst.ty)) {
                            errors.push(Diagnostic::typing(
                                "numeric negation result type must match its operand",
                                inst.span,
                            ));
                        }
                        operand
                    }
                    InstructionKind::Convert { value, to } => {
                        let from = check_operand!(value, inst.span);
                        if from.as_ref() != Some(to) {
                            errors.push(Diagnostic::typing("IR conversion is not permitted by Nimble's current conversion rules",inst.span));
                        }
                        Some(to.clone())
                    }
                    InstructionKind::Call {
                        function: target,
                        args,
                    } => {
                        if let Some(callee) = functions.get(target) {
                            let mut generic_bindings = HashMap::<String, Ty>::new();
                            if args.len() != callee.params.len() {
                                errors.push(Diagnostic::typing(
                                    format!(
                                        "call to `{}` expects {} argument(s), found {}",
                                        callee.name,
                                        callee.params.len(),
                                        args.len()
                                    ),
                                    inst.span,
                                ));
                            }
                            for (i, arg) in args.iter().enumerate() {
                                if let Some(got) = check_operand!(arg, inst.span) {
                                    if let Some(want) = callee.params.get(i) {
                                        if !match_type_pattern(
                                            &want.ty,
                                            &got,
                                            &callee.generics,
                                            &mut generic_bindings,
                                        ) {
                                            errors.push(Diagnostic::typing(format!("argument {} to `{}` has type {:?}, expected {:?}",i+1,callee.name,got,want),inst.span));
                                        }
                                    }
                                }
                            }
                            if !match_type_pattern(
                                &callee.return_type,
                                &inst.ty,
                                &callee.generics,
                                &mut generic_bindings,
                            ) {
                                errors.push(Diagnostic::typing(
                                    format!(
                                        "call result type {:?} is inconsistent with `{}`",
                                        inst.ty, callee.name
                                    ),
                                    inst.span,
                                ));
                            }
                            Some(inst.ty.clone())
                        } else {
                            errors.push(Diagnostic::typing(
                                format!("call references missing function {}", target.0),
                                inst.span,
                            ));
                            None
                        }
                    }
                    InstructionKind::CallBuiltin { name, args } => {
                        if name != "console.write" || args.len() != 1 {
                            errors.push(Diagnostic::typing(
                                format!(
                                    "invalid builtin call `{name}` with {} argument(s)",
                                    args.len()
                                ),
                                inst.span,
                            ));
                        }
                        for a in args {
                            if let Some(t) = check_operand!(a, inst.span) {
                                if !matches!(
                                    t,
                                    Ty::Integer
                                        | Ty::Float
                                        | Ty::Boolean
                                        | Ty::Text
                                        | Ty::Character
                                ) {
                                    errors.push(Diagnostic::typing(
                                        "console.write argument type cannot be displayed",
                                        inst.span,
                                    ));
                                }
                            }
                        }
                        Some(Ty::Unit)
                    }
                    InstructionKind::Construct { ty, fields } => {
                        match ty {
                            Ty::Named(id, args) => {
                                if let Some(decl) = module.types.iter().find(|t| t.id == *id) {
                                    if let crate::semantic::TypeShapeInfo::Struct(expected) =
                                        &decl.shape
                                    {
                                        if expected.len() != fields.len() {
                                            errors.push(Diagnostic::typing(
                                                "struct construction has the wrong field count",
                                                inst.span,
                                            ));
                                        }
                                        let mut seen = HashSet::new();
                                        for (name, value) in fields {
                                            if !seen.insert(name) {
                                                errors.push(Diagnostic::typing(format!("field `{name}` is initialized more than once"),inst.span));
                                            }
                                            match expected.iter().find(|(field, _)| field == name) {
                                                None => errors.push(Diagnostic::typing(
                                                    format!("unknown struct field `{name}`"),
                                                    inst.span,
                                                )),
                                                Some((_, want)) => {
                                                    if let Some(got) =
                                                        check_operand!(value, inst.span)
                                                    {
                                                        let want =
                                                            substitute(want, &decl.generics, args);
                                                        if !compatible(&want, &got) {
                                                            errors.push(Diagnostic::typing(format!("field `{name}` has type {:?}, expected {:?}",got,want),inst.span));
                                                        }
                                                    }
                                                }
                                            }
                                        }
                                        for (name, _) in expected {
                                            if !fields.iter().any(|(field, _)| field == name) {
                                                errors.push(Diagnostic::typing(format!("struct construction is missing field `{name}`"),inst.span));
                                            }
                                        }
                                    } else {
                                        errors.push(Diagnostic::typing(
                                            "struct construction references an enum",
                                            inst.span,
                                        ));
                                    }
                                }
                            }
                            _ => errors.push(Diagnostic::typing(
                                "struct construction has a non-struct type",
                                inst.span,
                            )),
                        }
                        Some(ty.clone())
                    }
                    InstructionKind::Field { object, name } => {
                        let object_ty = check_operand!(object, inst.span);
                        if let Some(expected) = field_type(object_ty.as_ref(), name, &module.types)
                        {
                            if !compatible(&inst.ty, &expected) {
                                errors.push(Diagnostic::typing("field instruction result type does not match the declared field",inst.span));
                            }
                        } else {
                            errors.push(Diagnostic::typing(
                                format!("field `{name}` does not exist on the operand type"),
                                inst.span,
                            ));
                        }
                        Some(inst.ty.clone())
                    }
                    InstructionKind::MakeList { elements } => {
                        if let Ty::Array(_, length) = &inst.ty {
                            if *length != elements.len() as u64 {
                                errors.push(Diagnostic::typing(
                                    format!(
                                        "array construction expects {length} element(s), found {}",
                                        elements.len()
                                    ),
                                    inst.span,
                                ));
                            }
                        }
                        if let Some(element_ty) = collection_element(&inst.ty) {
                            for element in elements {
                                if let Some(found) = check_operand!(element, inst.span) {
                                    if !compatible(element_ty, &found) {
                                        errors.push(Diagnostic::typing(
                                            "list element type does not match collection type",
                                            inst.span,
                                        ));
                                    }
                                }
                            }
                        } else {
                            errors.push(Diagnostic::typing(
                                "list construction has a non-list result type",
                                inst.span,
                            ));
                        }
                        Some(inst.ty.clone())
                    }
                    InstructionKind::MakeMap { entries } => {
                        if let Ty::Map(key, value) = &inst.ty {
                            for (k, v) in entries {
                                if check_operand!(k, inst.span)
                                    .is_some_and(|t| !compatible(key, &t))
                                {
                                    errors.push(Diagnostic::typing(
                                        "map key type does not match map type",
                                        inst.span,
                                    ));
                                }
                                if check_operand!(v, inst.span)
                                    .is_some_and(|t| !compatible(value, &t))
                                {
                                    errors.push(Diagnostic::typing(
                                        "map value type does not match map type",
                                        inst.span,
                                    ));
                                }
                            }
                        } else {
                            errors.push(Diagnostic::typing(
                                "map construction has a non-map result type",
                                inst.span,
                            ));
                        }
                        Some(inst.ty.clone())
                    }
                    InstructionKind::Index { object, index } => {
                        let obj = check_operand!(object, inst.span).map(|mut ty| {
                            while let Ty::Ref { inner, .. } = ty {
                                ty = *inner;
                            }
                            ty
                        });
                        let ix = check_operand!(index, inst.span);
                        let expected = match obj {
                            Some(Ty::List(t)) | Some(Ty::Array(t, _)) => {
                                if ix != Some(Ty::Integer) {
                                    errors.push(Diagnostic::typing(
                                        "list index must be Integer",
                                        inst.span,
                                    ));
                                }
                                Some(*t)
                            }
                            Some(Ty::Map(k, v)) => {
                                if ix.as_ref().is_some_and(|i| !compatible(&k, i)) {
                                    errors.push(Diagnostic::typing(
                                        "map index type does not match key type",
                                        inst.span,
                                    ));
                                }
                                Some(*v)
                            }
                            _ => {
                                errors.push(Diagnostic::typing(
                                    "indexing requires a collection",
                                    inst.span,
                                ));
                                None
                            }
                        };
                        if expected.as_ref().is_some_and(|t| !compatible(t, &inst.ty)) {
                            errors.push(Diagnostic::typing(
                                "index result type does not match element type",
                                inst.span,
                            ));
                        }
                        Some(inst.ty.clone())
                    }
                    InstructionKind::BorrowPlace { place, mutable } => {
                        let inner = match place {
                            PlaceRef::Local(id) => local_map.get(id).map(|local| {
                                check_local_read(*id, &assigned, inst.span, &mut errors);
                                if *mutable && !local.mutable {
                                    errors.push(Diagnostic::typing(
                                        "cannot mutably borrow an immutable IR local",
                                        inst.span,
                                    ));
                                }
                                local.ty.clone()
                            }),
                            PlaceRef::Parameter(index) => {
                                function.params.get(*index as usize).map(|param| {
                                    if *mutable {
                                        errors.push(Diagnostic::typing(
                                            "cannot mutably borrow an IR parameter",
                                            inst.span,
                                        ));
                                    }
                                    param.ty.clone()
                                })
                            }
                        };
                        let want = inner.map(|inner| Ty::Ref {
                            mutable: *mutable,
                            inner: Box::new(inner),
                        });
                        if want.as_ref().is_some_and(|t| !compatible(t, &inst.ty)) {
                            errors.push(Diagnostic::typing(
                                "borrow result type is inconsistent with its operand",
                                inst.span,
                            ));
                        }
                        Some(inst.ty.clone())
                    }
                    InstructionKind::Deref { operand } => {
                        let inner = match check_operand!(operand, inst.span) {
                            Some(Ty::Ref { inner, .. }) => Some(*inner),
                            _ => {
                                errors.push(Diagnostic::typing(
                                    "dereference operand must be a reference",
                                    inst.span,
                                ));
                                None
                            }
                        };
                        if inner.as_ref().is_some_and(|t| !compatible(t, &inst.ty)) {
                            errors.push(Diagnostic::typing(
                                "dereference result type does not match referenced type",
                                inst.span,
                            ));
                        }
                        Some(inst.ty.clone())
                    }
                    InstructionKind::ConstructVariant { ty, variant, args } => {
                        match variant_payload_types(ty, variant, &module.types) {
                            None => errors.push(Diagnostic::typing(
                                format!("unknown enum variant `{variant}` or invalid enum type"),
                                inst.span,
                            )),
                            Some(expected) => {
                                if expected.len() != args.len() {
                                    errors.push(Diagnostic::typing(
                                        format!(
                                            "variant `{variant}` expects {} payload(s), found {}",
                                            expected.len(),
                                            args.len()
                                        ),
                                        inst.span,
                                    ));
                                }
                                for (i, arg) in args.iter().enumerate() {
                                    if let (Some(want), Some(got)) =
                                        (expected.get(i), check_operand!(arg, inst.span))
                                    {
                                        if !compatible(want, &got) {
                                            errors.push(Diagnostic::typing(
                                                format!(
                                                    "payload {} of `{variant}` has the wrong type",
                                                    i + 1
                                                ),
                                                inst.span,
                                            ));
                                        }
                                    }
                                }
                            }
                        }
                        Some(ty.clone())
                    }
                    InstructionKind::MakeRange { start, end } => {
                        if check_operand!(start, inst.span) != Some(Ty::Integer)
                            || check_operand!(end, inst.span) != Some(Ty::Integer)
                        {
                            errors.push(Diagnostic::typing(
                                "range bounds must be Integer",
                                inst.span,
                            ));
                        }
                        Some(Ty::Range(Box::new(Ty::Integer)))
                    }
                    InstructionKind::IterHasNext { iterable, cursor } => {
                        let iterable_ty = check_operand!(iterable, inst.span);
                        if !matches!(
                            iterable_ty,
                            Some(Ty::Range(_) | Ty::List(_) | Ty::Array(_, _))
                        ) {
                            errors.push(Diagnostic::typing(
                                "iterator source must be a range, list, or array",
                                inst.span,
                            ));
                        }
                        if !matches!(local_map.get(cursor),Some(l) if l.ty==Ty::Integer) {
                            errors.push(Diagnostic::typing(
                                "iterator cursor must be an Integer local",
                                inst.span,
                            ));
                        }
                        check_local_read(*cursor, &assigned, inst.span, &mut errors);
                        Some(Ty::Boolean)
                    }
                    InstructionKind::IterCurrent { iterable, cursor } => {
                        let elem = match check_operand!(iterable, inst.span) {
                            Some(Ty::Range(t) | Ty::List(t) | Ty::Array(t, _)) => Some(*t),
                            _ => None,
                        };
                        if !matches!(local_map.get(cursor),Some(l) if l.ty==Ty::Integer) {
                            errors.push(Diagnostic::typing(
                                "iterator cursor must be an Integer local",
                                inst.span,
                            ));
                        }
                        check_local_read(*cursor, &assigned, inst.span, &mut errors);
                        if elem.as_ref().is_some_and(|t| !compatible(t, &inst.ty)) {
                            errors.push(Diagnostic::typing(
                                "iterator element result type is inconsistent",
                                inst.span,
                            ));
                        }
                        elem
                    }
                    InstructionKind::IterAdvance { cursor } => {
                        if !matches!(local_map.get(cursor),Some(l) if l.ty==Ty::Integer) {
                            errors.push(Diagnostic::typing(
                                "iterator cursor must be an Integer local",
                                inst.span,
                            ));
                        }
                        check_local_read(*cursor, &assigned, inst.span, &mut errors);
                        Some(Ty::Unit)
                    }
                };
                if let Some(expected) = result_ty {
                    if inst.result.is_some() && !compatible(&expected, &inst.ty) {
                        errors.push(Diagnostic::typing(
                            format!(
                                "instruction result is {:?}, but operation produces {:?}",
                                inst.ty, expected
                            ),
                            inst.span,
                        ));
                    }
                    if inst.result.is_none()
                        && !matches!(
                            inst.kind,
                            InstructionKind::Write(..)
                                | InstructionKind::WriteGlobal { .. }
                                | InstructionKind::StoreThrough { .. }
                                | InstructionKind::StorePlace { .. }
                                | InstructionKind::GraphUpdate { .. }
                                | InstructionKind::IterAdvance { .. }
                        )
                    {
                        errors.push(Diagnostic::typing(
                            "value-producing instruction is missing its result identifier",
                            inst.span,
                        ));
                    }
                }
            }
            match &block.terminator {
                None => errors.push(Diagnostic::typing(
                    format!(
                        "block {} in `{}` has no terminator",
                        block.id.0, function.name
                    ),
                    block
                        .instructions
                        .last()
                        .map_or(function_span(function), |i| i.span),
                )),
                Some(Terminator::Conditional {
                    condition,
                    then_block,
                    else_block,
                }) => {
                    if check_term_operand(
                        condition,
                        function,
                        &defs,
                        &local_map,
                        &globals,
                        block,
                        block.instructions.len(),
                        &dom,
                        &mut errors,
                    )
                    .is_some_and(|ty| ty != Ty::Boolean)
                    {
                        errors.push(Diagnostic::typing(
                            "branch condition must have type Boolean",
                            function_span(function),
                        ));
                    }
                    for target in [then_block, else_block] {
                        if !block_map.contains_key(target) {
                            errors.push(Diagnostic::typing(
                                format!("branch references missing block {}", target.0),
                                function_span(function),
                            ));
                        }
                    }
                }
                Some(Terminator::Branch(target)) => {
                    if !block_map.contains_key(target) {
                        errors.push(Diagnostic::typing(
                            format!("branch references missing block {}", target.0),
                            function_span(function),
                        ));
                    }
                }
                Some(Terminator::Return(value)) => match value {
                    None => {
                        if function.return_type != Ty::Unit {
                            errors.push(Diagnostic::typing(
                                format!(
                                    "function `{}` returns {:?} but has no return value",
                                    function.name, function.return_type
                                ),
                                function_span(function),
                            ));
                        }
                    }
                    Some(value) => {
                        let got = check_term_operand(
                            value,
                            function,
                            &defs,
                            &local_map,
                            &globals,
                            block,
                            block.instructions.len(),
                            &dom,
                            &mut errors,
                        );
                        if function.return_type == Ty::Unit {
                            errors.push(Diagnostic::typing(
                                format!("unit function `{}` returns a value", function.name),
                                function_span(function),
                            ));
                        } else if got
                            .as_ref()
                            .is_some_and(|t| !compatible(&function.return_type, t))
                        {
                            errors.push(Diagnostic::typing(
                                format!(
                                    "return type {:?} does not match function result {:?}",
                                    got.unwrap(),
                                    function.return_type
                                ),
                                function_span(function),
                            ));
                        }
                    }
                },
                Some(Terminator::Unreachable) => {}
            }
        }
    }
    errors
}

fn function_span(f: &Function) -> Span {
    f.span
}
fn constant_type(c: &Constant) -> Ty {
    match c {
        Constant::Integer(_) => Ty::Integer,
        Constant::Float(_) => Ty::Float,
        Constant::Boolean(_) => Ty::Boolean,
        Constant::Character(_) => Ty::Character,
        Constant::Text(_) => Ty::Text,
        Constant::Unit => Ty::Unit,
    }
}
fn type_is_valid(ty: &Ty, ids: &HashSet<usize>) -> bool {
    type_valid_for(ty, ids, &[])
}
fn type_valid_for(ty: &Ty, ids: &HashSet<usize>, generics: &[String]) -> bool {
    match ty {
        Ty::Named(id, args) => {
            ids.contains(id) && args.iter().all(|arg| type_valid_for(arg, ids, generics))
        }
        Ty::List(t) | Ty::Array(t, _) | Ty::Range(t) | Ty::Ref { inner: t, .. } => {
            type_valid_for(t, ids, generics)
        }
        Ty::Map(k, v) => {
            matches!(**k, Ty::Integer | Ty::Boolean | Ty::Text | Ty::Character)
                && type_valid_for(k, ids, generics)
                && type_valid_for(v, ids, generics)
        }
        Ty::Param(name) => generics.contains(name),
        Ty::Var(_) | Ty::Error => false,
        _ => true,
    }
}
fn compatible(expected: &Ty, found: &Ty) -> bool {
    expected == found
        || matches!(
            (expected, found),
            (Ty::Param(_), _) | (_, Ty::Param(_)) | (Ty::Error, _) | (_, Ty::Error)
        )
}
fn match_type_pattern(
    expected: &Ty,
    found: &Ty,
    generics: &[String],
    bindings: &mut HashMap<String, Ty>,
) -> bool {
    match expected {
        Ty::Param(name) if generics.contains(name) => match bindings.get(name) {
            Some(bound) => bound == found,
            None => {
                bindings.insert(name.clone(), found.clone());
                true
            }
        },
        Ty::List(a) => matches!(found,Ty::List(b) if match_type_pattern(a,b,generics,bindings)),
        Ty::Array(a, n) => {
            matches!(found,Ty::Array(b,m) if n==m&&match_type_pattern(a,b,generics,bindings))
        }
        Ty::Map(k, v) => {
            matches!(found,Ty::Map(fk,fv) if match_type_pattern(k,fk,generics,bindings)&&match_type_pattern(v,fv,generics,bindings))
        }
        Ty::Range(a) => matches!(found,Ty::Range(b) if match_type_pattern(a,b,generics,bindings)),
        Ty::Ref { mutable, inner } => {
            matches!(found,Ty::Ref{mutable:fm,inner:fi} if mutable==fm&&match_type_pattern(inner,fi,generics,bindings))
        }
        Ty::Named(id, args) => {
            matches!(found,Ty::Named(found_id,found_args) if id==found_id&&args.len()==found_args.len()&&args.iter().zip(found_args).all(|(a,b)|match_type_pattern(a,b,generics,bindings)))
        }
        _ => expected == found,
    }
}
fn operand_type(
    op: &Operand,
    params: &[Parameter],
    locals: &[Local],
    globals: &std::collections::HashMap<&str, &Global>,
) -> Option<Ty> {
    match op {
        Operand::Constant(c) => Some(constant_type(c)),
        Operand::Parameter(i) => params.get(*i as usize).map(|p| p.ty.clone()),
        Operand::Local(i) => locals.iter().find(|l| l.id == *i).map(|l| l.ty.clone()),
        Operand::Global(n) => globals.get(n.as_str()).map(|g| g.ty.clone()),
        Operand::Value(_) => None,
    }
}
fn place_operands(place: &Place) -> Vec<&Operand> {
    match place {
        Place::Deref(reference) => vec![reference],
        Place::Field { base, .. } => place_operands(base),
        Place::Index { base, index } => {
            let mut operands = place_operands(base);
            operands.push(index);
            operands
        }
        Place::Local(_) | Place::Parameter(_) | Place::Global(_) => Vec::new(),
    }
}
fn instruction_operands(kind: &InstructionKind) -> Vec<&Operand> {
    match kind {
        InstructionKind::Write(_, value)
        | InstructionKind::WriteGlobal { value, .. }
        | InstructionKind::GraphUpdate { value, .. }
        | InstructionKind::Not(value)
        | InstructionKind::Negate(value)
        | InstructionKind::Convert { value, .. }
        | InstructionKind::Deref { operand: value } => vec![value],
        InstructionKind::StoreThrough { reference, value } => vec![reference, value],
        InstructionKind::StorePlace { place, value } => {
            let mut operands = place_operands(place);
            operands.push(value);
            operands
        }
        InstructionKind::Binary { left, right, .. } => vec![left, right],
        InstructionKind::Call { args, .. }
        | InstructionKind::CallBuiltin { args, .. }
        | InstructionKind::ConstructVariant { args, .. } => args.iter().collect(),
        InstructionKind::Construct { fields, .. } => {
            fields.iter().map(|(_, value)| value).collect()
        }
        InstructionKind::Field { object, .. } => vec![object],
        InstructionKind::MakeList { elements } => elements.iter().collect(),
        InstructionKind::MakeMap { entries } => entries
            .iter()
            .flat_map(|(key, value)| [key, value])
            .collect(),
        InstructionKind::Index { object, index } => vec![object, index],
        InstructionKind::MakeRange { start, end } => vec![start, end],
        InstructionKind::IterHasNext { iterable, .. }
        | InstructionKind::IterCurrent { iterable, .. } => vec![iterable],
        InstructionKind::Load(_)
        | InstructionKind::Read(_)
        | InstructionKind::GraphRead { .. }
        | InstructionKind::BorrowPlace { .. }
        | InstructionKind::IterAdvance { .. } => Vec::new(),
    }
}
fn terminator_operands(terminator: &Terminator) -> Vec<&Operand> {
    match terminator {
        Terminator::Conditional { condition, .. } => vec![condition],
        Terminator::Return(Some(value)) => vec![value],
        Terminator::Branch(_) | Terminator::Return(None) | Terminator::Unreachable => Vec::new(),
    }
}
fn type_contains_reference(ty: &Ty, types: &[TypeDecl], seen: &mut HashSet<usize>) -> bool {
    match ty {
        Ty::Ref { .. } => true,
        Ty::List(inner) | Ty::Array(inner, _) | Ty::Range(inner) => {
            type_contains_reference(inner, types, seen)
        }
        Ty::Map(key, value) => {
            type_contains_reference(key, types, seen) || type_contains_reference(value, types, seen)
        }
        Ty::Named(id, args) => {
            if args
                .iter()
                .any(|arg| type_contains_reference(arg, types, seen))
            {
                return true;
            }
            if !seen.insert(*id) {
                return false;
            }
            let found = types
                .iter()
                .find(|definition| definition.id == *id)
                .is_some_and(|definition| {
                    let members: Vec<&Ty> = match &definition.shape {
                        crate::semantic::TypeShapeInfo::Struct(fields) => {
                            fields.iter().map(|(_, field)| field).collect()
                        }
                        crate::semantic::TypeShapeInfo::Enum(variants) => {
                            variants.iter().flat_map(|(_, fields)| fields).collect()
                        }
                    };
                    members.iter().any(|member| {
                        type_contains_reference(
                            &substitute(member, &definition.generics, args),
                            types,
                            seen,
                        )
                    })
                });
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

fn ir_pure_functions(module: &Module, globals: &HashMap<&str, &Global>) -> HashSet<FunctionId> {
    let mut pure: HashSet<FunctionId> = module
        .functions
        .iter()
        .filter(|function| ir_function_has_no_direct_effects(function, module, globals))
        .map(|function| function.id)
        .collect();
    loop {
        let impure: Vec<FunctionId> = module
            .functions
            .iter()
            .filter(|function| pure.contains(&function.id))
            .filter(|function| {
                function
                    .blocks
                    .iter()
                    .flat_map(|block| &block.instructions)
                    .any(|instruction| {
                        matches!(
                            instruction.kind,
                            InstructionKind::Call { function: callee, .. }
                                if !pure.contains(&callee)
                        )
                    })
            })
            .map(|function| function.id)
            .collect();
        if impure.is_empty() {
            return pure;
        }
        for function in impure {
            pure.remove(&function);
        }
    }
}

fn ir_function_has_no_direct_effects(
    function: &Function,
    module: &Module,
    globals: &HashMap<&str, &Global>,
) -> bool {
    if !function.generics.is_empty()
        || function
            .params
            .iter()
            .map(|parameter| &parameter.ty)
            .chain(function.locals.iter().map(|local| &local.ty))
            .chain(std::iter::once(&function.return_type))
            .any(|ty| type_contains_reference(ty, &module.types, &mut HashSet::new()))
    {
        return false;
    }
    for block in &function.blocks {
        for instruction in &block.instructions {
            if type_contains_reference(&instruction.ty, &module.types, &mut HashSet::new()) {
                return false;
            }
            match &instruction.kind {
                InstructionKind::WriteGlobal { .. }
                | InstructionKind::StoreThrough { .. }
                | InstructionKind::GraphRead { .. }
                | InstructionKind::GraphUpdate { .. }
                | InstructionKind::CallBuiltin { .. }
                | InstructionKind::BorrowPlace { .. }
                | InstructionKind::Deref { .. } => return false,
                InstructionKind::StorePlace { place, .. } if place_local_root(place).is_none() => {
                    return false
                }
                _ => {}
            }
            if instruction_operands(&instruction.kind).iter().any(|operand| {
                matches!(operand, Operand::Global(name) if globals.get(name.as_str()).is_some_and(|global| global.mutable))
            }) {
                return false;
            }
        }
        if block.terminator.as_ref().is_some_and(|terminator| {
            terminator_operands(terminator).iter().any(|operand| {
                matches!(operand, Operand::Global(name) if globals.get(name.as_str()).is_some_and(|global| global.mutable))
            })
        }) {
            return false;
        }
    }
    true
}

fn graph_has_cycle(nodes: &HashMap<usize, &GraphNode>) -> bool {
    let mut colors = HashMap::<usize, u8>::new();
    for (&root, node) in nodes {
        if node.kind != GraphCellKind::Derived || colors.get(&root) == Some(&2) {
            continue;
        }
        colors.insert(root, 1);
        let mut stack = vec![(root, 0usize)];
        while let Some((current, next)) = stack.last().copied() {
            let Some(node) = nodes.get(&current) else {
                stack.pop();
                continue;
            };
            if next >= node.dependencies.len() {
                colors.insert(current, 2);
                stack.pop();
                continue;
            }
            stack.last_mut().unwrap().1 += 1;
            let dependency = node.dependencies[next];
            if !nodes
                .get(&dependency)
                .is_some_and(|dependency| dependency.kind == GraphCellKind::Derived)
            {
                continue;
            }
            match colors.get(&dependency).copied().unwrap_or(0) {
                0 => {
                    colors.insert(dependency, 1);
                    stack.push((dependency, 0));
                }
                1 => return true,
                _ => {}
            }
        }
    }
    false
}
fn place_local_root(place: &Place) -> Option<LocalId> {
    match place {
        Place::Local(local) => Some(*local),
        Place::Field { base, .. } | Place::Index { base, .. } => place_local_root(base),
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn resolve_place_type(
    place: &Place,
    params: &[Parameter],
    locals: &[Local],
    globals: &std::collections::HashMap<&str, &Global>,
    types: &[TypeDecl],
    defs: &HashMap<ValueId, (BlockId, usize, Ty, Span)>,
    span: Span,
    errors: &mut Vec<Diagnostic>,
) -> Option<(Ty, bool)> {
    let operand_ty = |operand: &Operand| match operand {
        Operand::Constant(c) => Some(constant_type(c)),
        Operand::Local(id) => locals
            .iter()
            .find(|local| local.id == *id)
            .map(|local| local.ty.clone()),
        Operand::Parameter(id) => params.get(*id as usize).map(|param| param.ty.clone()),
        Operand::Global(name) => globals.get(name.as_str()).map(|global| global.ty.clone()),
        Operand::Value(id) => defs.get(id).map(|(_, _, ty, _)| ty.clone()),
    };
    match place {
        Place::Local(id) => locals
            .iter()
            .find(|local| local.id == *id)
            .map(|local| (local.ty.clone(), local.mutable))
            .or_else(|| {
                errors.push(Diagnostic::typing(
                    format!("assignment references unknown local {}", id.0),
                    span,
                ));
                None
            }),
        Place::Parameter(id) => params
            .get(*id as usize)
            .map(|param| (param.ty.clone(), false))
            .or_else(|| {
                errors.push(Diagnostic::typing(
                    format!("assignment parameter index {id} is out of range"),
                    span,
                ));
                None
            }),
        Place::Global(name) => globals
            .get(name.as_str())
            .map(|global| (global.ty.clone(), global.mutable))
            .or_else(|| {
                errors.push(Diagnostic::typing(
                    format!("assignment references unknown global `{name}`"),
                    span,
                ));
                None
            }),
        Place::Deref(reference) => match operand_ty(reference) {
            Some(Ty::Ref { mutable, inner }) => Some((*inner, mutable)),
            Some(_) => {
                errors.push(Diagnostic::typing(
                    "assignment dereference must be a reference",
                    span,
                ));
                None
            }
            None => None,
        },
        Place::Field { base, name } => {
            let (base_ty, mutable) =
                resolve_place_type(base, params, locals, globals, types, defs, span, errors)?;
            match field_type(Some(&base_ty), name, types) {
                Some(field) => Some((field, mutable)),
                None => {
                    errors.push(Diagnostic::typing(
                        format!("unknown struct field `{name}` in assignment"),
                        span,
                    ));
                    None
                }
            }
        }
        Place::Index { base, index } => {
            let (base_ty, mutable) =
                resolve_place_type(base, params, locals, globals, types, defs, span, errors)?;
            if operand_ty(index) != Some(Ty::Integer) {
                errors.push(Diagnostic::typing(
                    "assignment index must have type Integer",
                    span,
                ));
            }
            match base_ty {
                Ty::List(element) | Ty::Array(element, _) => Some((*element, mutable)),
                Ty::Map(_, _) => {
                    errors.push(Diagnostic::typing(
                        "map index assignment is not supported",
                        span,
                    ));
                    None
                }
                _ => {
                    errors.push(Diagnostic::typing(
                        "indexed assignment requires a list or array",
                        span,
                    ));
                    None
                }
            }
        }
    }
}
fn validate_binary(
    op: BinOp,
    l: Option<&Ty>,
    r: Option<&Ty>,
    result: &Ty,
    types: &[TypeDecl],
    span: Span,
    errors: &mut Vec<Diagnostic>,
) {
    if let (Some(l), Some(r)) = (l, r) {
        if l != r {
            errors.push(Diagnostic::typing(
                "binary operands have different types",
                span,
            ));
        }
        let comparison = matches!(
            op,
            BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
        );
        let boolean = matches!(op, BinOp::And | BinOp::Or);
        let allowed = if boolean {
            *l == Ty::Boolean
        } else if matches!(op, BinOp::Eq | BinOp::Ne) {
            matches!(l,Ty::Integer|Ty::Float|Ty::Boolean|Ty::Text|Ty::Character) || match l { Ty::Named(id,_)=>types.iter().find(|t|t.id==*id).is_some_and(|t|matches!(&t.shape,crate::semantic::TypeShapeInfo::Enum(v) if v.iter().all(|(_,p)|p.is_empty()))),_=>false }
        } else if comparison {
            matches!(l, Ty::Integer | Ty::Float | Ty::Character)
        } else {
            matches!(l, Ty::Integer | Ty::Float)
        };
        if !allowed {
            errors.push(Diagnostic::typing(
                "binary operator is not defined for these operand types",
                span,
            ));
        }
        let want = if comparison || boolean {
            Ty::Boolean
        } else {
            l.clone()
        };
        if !compatible(&want, result) {
            errors.push(Diagnostic::typing(
                "binary instruction has an invalid result type",
                span,
            ));
        }
    }
}
fn collection_element(ty: &Ty) -> Option<&Ty> {
    match ty {
        Ty::List(t) | Ty::Array(t, _) => Some(t),
        _ => None,
    }
}
fn field_type(object: Option<&Ty>, name: &str, types: &[TypeDecl]) -> Option<Ty> {
    let mut object = object?;
    while let Ty::Ref { inner, .. } = object {
        object = inner;
    }
    let Ty::Named(id, args) = object else {
        return None;
    };
    let decl = types.iter().find(|t| t.id == *id)?;
    let crate::semantic::TypeShapeInfo::Struct(fields) = &decl.shape else {
        return None;
    };
    let (_, ty) = fields.iter().find(|(n, _)| n == name)?;
    Some(substitute(ty, &decl.generics, args))
}
fn substitute(ty: &Ty, generics: &[String], args: &[Ty]) -> Ty {
    match ty {
        Ty::Param(p) => generics
            .iter()
            .position(|g| g == p)
            .and_then(|i| args.get(i))
            .cloned()
            .unwrap_or_else(|| ty.clone()),
        Ty::List(x) => Ty::List(Box::new(substitute(x, generics, args))),
        Ty::Array(x, n) => Ty::Array(Box::new(substitute(x, generics, args)), *n),
        Ty::Map(k, v) => Ty::Map(
            Box::new(substitute(k, generics, args)),
            Box::new(substitute(v, generics, args)),
        ),
        Ty::Ref { mutable, inner } => Ty::Ref {
            mutable: *mutable,
            inner: Box::new(substitute(inner, generics, args)),
        },
        Ty::Named(id, a) => Ty::Named(
            *id,
            a.iter().map(|t| substitute(t, generics, args)).collect(),
        ),
        _ => ty.clone(),
    }
}
fn variant_payload_types(ty: &Ty, variant: &str, types: &[TypeDecl]) -> Option<Vec<Ty>> {
    let Ty::Named(id, args) = ty else { return None };
    let decl = types.iter().find(|t| t.id == *id)?;
    let crate::semantic::TypeShapeInfo::Enum(variants) = &decl.shape else {
        return None;
    };
    let (_, payload) = variants.iter().find(|(name, _)| name == variant)?;
    Some(
        payload
            .iter()
            .map(|p| substitute(p, &decl.generics, args))
            .collect(),
    )
}
fn reachable_blocks(
    entry: BlockId,
    edges: &std::collections::HashMap<BlockId, Vec<BlockId>>,
) -> HashSet<BlockId> {
    let mut seen = HashSet::new();
    let mut stack = vec![entry];
    while let Some(id) = stack.pop() {
        if seen.insert(id) {
            stack.extend(edges.get(&id).into_iter().flatten().copied());
        }
    }
    seen
}
fn dominators(
    entry: BlockId,
    reachable: &HashSet<BlockId>,
    edges: &std::collections::HashMap<BlockId, Vec<BlockId>>,
) -> std::collections::HashMap<BlockId, HashSet<BlockId>> {
    let mut dom = HashMap::new();
    for b in reachable {
        dom.insert(
            *b,
            if *b == entry {
                [*b].into_iter().collect()
            } else {
                reachable.clone()
            },
        );
    }
    for _ in 0..=reachable.len() {
        let mut changed = false;
        for b in reachable {
            if *b == entry {
                continue;
            }
            let preds: Vec<_> = edges
                .iter()
                .filter(|(_, to)| to.contains(b))
                .map(|(from, _)| *from)
                .filter(|p| reachable.contains(p))
                .collect();
            let mut set = reachable.clone();
            for p in preds {
                set = set
                    .intersection(dom.get(&p).unwrap_or(&HashSet::new()))
                    .copied()
                    .collect();
            }
            set.insert(*b);
            if dom.get(b) != Some(&set) {
                dom.insert(*b, set);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    dom
}
#[allow(clippy::too_many_arguments)]
fn check_term_operand(
    op: &Operand,
    function: &Function,
    defs: &std::collections::HashMap<ValueId, (BlockId, usize, Ty, Span)>,
    locals: &std::collections::HashMap<LocalId, &Local>,
    globals: &std::collections::HashMap<&str, &Global>,
    block: &BasicBlock,
    index: usize,
    dom: &std::collections::HashMap<BlockId, HashSet<BlockId>>,
    errors: &mut Vec<Diagnostic>,
) -> Option<Ty> {
    match op {
        Operand::Value(id) => {
            let Some((at, i, ty, _)) = defs.get(id) else {
                errors.push(Diagnostic::typing(
                    format!("value {} is used but never defined", id.0),
                    function_span(function),
                ));
                return None;
            };
            if (*at == block.id && *i >= index)
                || (*at != block.id && !dom.get(&block.id).is_some_and(|d| d.contains(at)))
            {
                errors.push(Diagnostic::typing(
                    format!("value {} does not dominate this terminator", id.0),
                    function_span(function),
                ));
            }
            Some(ty.clone())
        }
        Operand::Parameter(i) => function
            .params
            .get(*i as usize)
            .map(|p| p.ty.clone())
            .or_else(|| {
                errors.push(Diagnostic::typing(
                    format!("parameter index {i} is out of range"),
                    function_span(function),
                ));
                None
            }),
        Operand::Local(i) => locals.get(i).map(|l| l.ty.clone()).or_else(|| {
            errors.push(Diagnostic::typing(
                format!("unknown local id {}", i.0),
                function_span(function),
            ));
            None
        }),
        Operand::Global(n) => globals.get(n.as_str()).map(|g| g.ty.clone()).or_else(|| {
            errors.push(Diagnostic::typing(
                format!("unknown global `{n}`"),
                function_span(function),
            ));
            None
        }),
        Operand::Constant(c) => Some(constant_type(c)),
    }
}

/// Lowers a semantically valid program. Constructs outside the current IR subset are diagnosed.
pub fn lower(
    program: &ast::Program,
    info: &crate::semantic::AnalysisInfo,
) -> Result<Module, Vec<Diagnostic>> {
    let mut module = Module::default();
    let mut errors = Vec::new();
    for global in &info.globals {
        module.globals.push(Global {
            name: global.name.clone(),
            ty: global.ty.clone(),
            initializer: None,
            mutable: global.mutable,
            span: global.span,
        });
    }
    for ir_global in &mut module.globals {
        let binding = program.items.iter().find_map(|item| match &item.kind {
            ast::ItemKind::Binding(b) if b.name.name == ir_global.name => Some(b),
            _ => None,
        });
        if let Some(binding) = binding {
            ir_global.initializer = lower_global_initializer(&binding.value, info);
            if ir_global.initializer.is_none() {
                errors.push(Diagnostic::typing(
                    "global initializer is not represented by the current IR",
                    ir_global.span,
                ));
            }
        } else {
            errors.push(Diagnostic::typing(
                "semantic global declaration is missing from the AST",
                ir_global.span,
            ));
        }
    }
    for (id, ty) in info.types.iter().enumerate() {
        module.types.push(TypeDecl {
            id,
            name: ty.name.clone(),
            generics: ty.generics.clone(),
            shape: ty.shape.clone(),
            span: ty.span,
        });
    }
    let mut ids = std::collections::HashMap::new();
    for item in &program.items {
        if let ast::ItemKind::Function(f) = &item.kind {
            let id = FunctionId(ids.len() as u32);
            ids.insert(f.name.name.clone(), id);
        }
    }
    let first_derived_id = ids.len() as u32;
    let derived_function_ids: HashMap<usize, FunctionId> = info
        .graph_nodes
        .iter()
        .filter(|node| node.kind == crate::semantic::GraphNodeKind::Derived)
        .enumerate()
        .map(|(offset, node)| (node.id, FunctionId(first_derived_id + offset as u32)))
        .collect();
    for node in &info.graph_nodes {
        let declaration = program.items.iter().find_map(|item| match &item.kind {
            ast::ItemKind::State(state) if state.name.name == node.name => Some(&item.kind),
            ast::ItemKind::Derive(derived) if derived.name.name == node.name => Some(&item.kind),
            _ => None,
        });
        let (initializer, compute) = match node.kind {
            crate::semantic::GraphNodeKind::State => {
                let initializer = match declaration {
                    Some(ast::ItemKind::State(state)) => match lower_constant(&state.value) {
                        Some(Operand::Constant(value)) => Some(value),
                        _ => None,
                    },
                    _ => None,
                };
                if initializer.is_none() {
                    errors.push(Diagnostic::typing(
                        "state initializer is not represented by the IR constant model",
                        node.span,
                    ));
                }
                (initializer, None)
            }
            crate::semantic::GraphNodeKind::Derived => {
                (None, derived_function_ids.get(&node.id).copied())
            }
        };
        module.graph_nodes.push(GraphNode {
            id: node.id,
            name: node.name.clone(),
            ty: node.ty.clone(),
            kind: match node.kind {
                crate::semantic::GraphNodeKind::State => GraphCellKind::State,
                crate::semantic::GraphNodeKind::Derived => GraphCellKind::Derived,
            },
            initializer,
            compute,
            dependencies: node.dependencies.clone(),
            span: node.span,
        });
    }
    for item in &program.items {
        if let ast::ItemKind::Function(f) = &item.kind {
            let mut l = Lower::new(&ids, info, &mut errors);
            if let Some(fun) = l.function(f) {
                module.functions.push(fun);
            }
        }
    }
    for node in &info.graph_nodes {
        if node.kind != crate::semantic::GraphNodeKind::Derived {
            continue;
        }
        let Some(ast::ItemKind::Derive(derived)) =
            program.items.iter().find_map(|item| match &item.kind {
                ast::ItemKind::Derive(candidate) if candidate.name.name == node.name => {
                    Some(&item.kind)
                }
                _ => None,
            })
        else {
            errors.push(Diagnostic::typing(
                "derived cell declaration is missing from the AST",
                node.span,
            ));
            continue;
        };
        let Some(function_id) = derived_function_ids.get(&node.id).copied() else {
            errors.push(Diagnostic::typing(
                "derived cell has no synthetic compute function ID",
                node.span,
            ));
            continue;
        };
        let mut lower = Lower::new(&ids, info, &mut errors);
        module
            .functions
            .push(lower.derived(function_id, node, derived));
    }
    if errors.is_empty() {
        Ok(module)
    } else {
        Err(errors)
    }
}

fn lower_minimum_integer_literal(expr: &ast::Expr) -> Option<Operand> {
    let ast::ExprKind::Unary {
        op: ast::UnaryOp::Negate,
        operand,
    } = &expr.kind
    else {
        return None;
    };
    matches!(&operand.kind, ast::ExprKind::Int(n) if *n == (1_u64 << 63))
        .then_some(Operand::Constant(Constant::Integer(i64::MIN)))
}

fn lower_constant(expr: &ast::Expr) -> Option<Operand> {
    match &expr.kind {
        ast::ExprKind::Int(n) => i64::try_from(*n)
            .ok()
            .map(|n| Operand::Constant(Constant::Integer(n))),
        ast::ExprKind::Float(n) => Some(Operand::Constant(Constant::Float(*n))),
        ast::ExprKind::Bool(b) => Some(Operand::Constant(Constant::Boolean(*b))),
        ast::ExprKind::Char(c) => Some(Operand::Constant(Constant::Character(*c))),
        ast::ExprKind::Str(parts) => {
            let mut text = String::new();
            for part in parts {
                if let ast::StringPart::Text(s) = part {
                    text.push_str(s)
                } else {
                    return None;
                }
            }
            Some(Operand::Constant(Constant::Text(text)))
        }
        _ => None,
    }
}
fn lower_global_initializer(
    expr: &ast::Expr,
    info: &crate::semantic::AnalysisInfo,
) -> Option<Operand> {
    if let ast::ExprKind::Name(name) = &expr.kind {
        if let Some(crate::semantic::ResolvedIdentifier::Global(index)) =
            info.resolved_names.get(&name.span)
        {
            return info
                .globals
                .get(*index)
                .map(|global| Operand::Global(global.name.clone()));
        }
    }
    lower_constant(expr)
}
struct Lower<'a, 'e> {
    ids: &'a std::collections::HashMap<String, FunctionId>,
    info: &'a crate::semantic::AnalysisInfo,
    errors: &'e mut Vec<Diagnostic>,
    blocks: Vec<BasicBlock>,
    current: usize,
    next_value: u32,
    next_local: u32,
    locals: std::collections::HashMap<Span, (LocalId, Ty)>,
    params: std::collections::HashMap<Span, (u32, Ty)>,
    local_decls: Vec<Local>,
}
impl<'a, 'e> Lower<'a, 'e> {
    fn new(
        ids: &'a std::collections::HashMap<String, FunctionId>,
        info: &'a crate::semantic::AnalysisInfo,
        errors: &'e mut Vec<Diagnostic>,
    ) -> Self {
        Self {
            ids,
            info,
            errors,
            blocks: vec![BasicBlock {
                id: BlockId(0),
                instructions: vec![],
                terminator: None,
            }],
            current: 0,
            next_value: 0,
            next_local: 0,
            locals: Default::default(),
            params: Default::default(),
            local_decls: Vec::new(),
        }
    }
    fn block(&mut self) -> BlockId {
        let id = BlockId(self.blocks.len() as u32);
        self.blocks.push(BasicBlock {
            id,
            instructions: vec![],
            terminator: None,
        });
        id
    }
    fn emit(&mut self, kind: InstructionKind, ty: Ty, span: Span) -> Operand {
        let id = ValueId(self.next_value);
        self.next_value += 1;
        self.blocks[self.current].instructions.push(Instruction {
            result: Some(id),
            ty,
            kind,
            span,
        });
        Operand::Value(id)
    }
    fn lower_place(&mut self, expr: &ast::Expr) -> Option<Place> {
        match &expr.kind {
            ast::ExprKind::Name(name) => match self.info.resolved_names.get(&name.span) {
                Some(crate::semantic::ResolvedIdentifier::Local(declaration)) => self
                    .locals
                    .get(declaration)
                    .map(|(id, _)| Place::Local(*id))
                    .or_else(|| {
                        self.params
                            .get(declaration)
                            .map(|(index, _)| Place::Parameter(*index))
                    }),
                Some(crate::semantic::ResolvedIdentifier::Global(index)) => self
                    .info
                    .globals
                    .get(*index)
                    .map(|global| Place::Global(global.name.clone())),
                _ => None,
            },
            ast::ExprKind::Unary {
                op: ast::UnaryOp::Deref,
                operand,
            } => Some(Place::Deref(self.expr(operand).0)),
            ast::ExprKind::Field { object, field } => {
                let base = if matches!(
                    self.info.expression_types.get(&object.span),
                    Some(Ty::Ref { .. })
                ) {
                    Place::Deref(self.expr(object).0)
                } else {
                    self.lower_place(object)?
                };
                Some(Place::Field {
                    base: Box::new(base),
                    name: field.name.clone(),
                })
            }
            ast::ExprKind::Index { object, index } => {
                let base = if matches!(
                    self.info.expression_types.get(&object.span),
                    Some(Ty::Ref { .. })
                ) {
                    Place::Deref(self.expr(object).0)
                } else {
                    self.lower_place(object)?
                };
                let index = self.expr(index).0;
                Some(Place::Index {
                    base: Box::new(base),
                    index,
                })
            }
            _ => None,
        }
    }
    fn function(&mut self, f: &ast::Function) -> Option<Function> {
        let signature = self
            .info
            .functions
            .iter()
            .find(|sig| sig.name == f.name.name)?;
        let params: Vec<_> = f
            .params
            .iter()
            .enumerate()
            .map(|(i, p)| {
                let ty = signature.params[i].ty.clone();
                self.params.insert(p.name.span, (i as u32, ty.clone()));
                Parameter {
                    name: p.name.name.clone(),
                    ty,
                }
            })
            .collect();
        let result = signature.result.clone();
        for s in &f.body {
            self.stmt(s);
        }
        if self.blocks[self.current].terminator.is_none() {
            self.blocks[self.current].terminator = Some(if result == Ty::Unit {
                Terminator::Return(None)
            } else {
                Terminator::Unreachable
            });
        }
        Some(Function {
            id: *self.ids.get(&f.name.name)?,
            name: f.name.name.clone(),
            span: f.name.span,
            generics: signature.generics.clone(),
            params,
            locals: std::mem::take(&mut self.local_decls),
            return_type: result,
            blocks: std::mem::take(&mut self.blocks),
            entry: BlockId(0),
        })
    }
    fn derived(
        &mut self,
        id: FunctionId,
        node: &crate::semantic::GraphNodeInfo,
        derived: &ast::Derive,
    ) -> Function {
        let value = self.expr(&derived.value).0;
        self.blocks[self.current].terminator = Some(Terminator::Return(Some(value)));
        Function {
            id,
            name: format!("$derive_{}_{}", node.id, node.name),
            span: derived.name.span,
            generics: Vec::new(),
            params: Vec::new(),
            locals: std::mem::take(&mut self.local_decls),
            return_type: node.ty.clone(),
            blocks: std::mem::take(&mut self.blocks),
            entry: BlockId(0),
        }
    }
    fn stmt(&mut self, s: &ast::Stmt) {
        match s {
            ast::Stmt::Binding(b) => {
                let (v, t) = self.expr(&b.value);
                let id = LocalId(self.next_local);
                self.next_local += 1;
                let t = self
                    .info
                    .expression_types
                    .get(&b.value.span)
                    .cloned()
                    .unwrap_or(t);
                self.local_decls.push(Local {
                    id,
                    name: b.name.name.clone(),
                    ty: t.clone(),
                    mutable: b.kind == ast::BindingKind::Var,
                });
                self.locals.insert(b.name.span, (id, t));
                self.blocks[self.current].instructions.push(Instruction {
                    result: None,
                    ty: Ty::Unit,
                    kind: InstructionKind::Write(id, v),
                    span: b.name.span,
                });
            }
            ast::Stmt::Update { name, value } => {
                let Some(crate::semantic::ResolvedIdentifier::GraphNode(node_id)) =
                    self.info.resolved_names.get(&name.span)
                else {
                    self.unsupported(name.span, "unresolved graph update target");
                    return;
                };
                let value = self.expr(value).0;
                self.blocks[self.current].instructions.push(Instruction {
                    result: None,
                    ty: Ty::Unit,
                    kind: InstructionKind::GraphUpdate {
                        node_id: *node_id,
                        value,
                    },
                    span: name.span,
                });
            }
            ast::Stmt::Assign { target, value } => {
                if let ast::ExprKind::Name(n) = &target.kind {
                    if let Some(crate::semantic::ResolvedIdentifier::Local(decl)) =
                        self.info.resolved_names.get(&n.span)
                    {
                        if let Some((id, _)) = self.locals.get(decl).cloned() {
                            let (v, _) = self.expr(value);
                            self.blocks[self.current].instructions.push(Instruction {
                                result: None,
                                ty: Ty::Unit,
                                kind: InstructionKind::Write(id, v),
                                span: target.span,
                            });
                        } else {
                            self.unsupported(
                                target.span,
                                "assignment target is not a local variable",
                            );
                        }
                    } else if let Some(crate::semantic::ResolvedIdentifier::Global(index)) =
                        self.info.resolved_names.get(&n.span)
                    {
                        if let Some(global) = self.info.globals.get(*index) {
                            let (v, _) = self.expr(value);
                            self.blocks[self.current].instructions.push(Instruction {
                                result: None,
                                ty: Ty::Unit,
                                kind: InstructionKind::WriteGlobal {
                                    name: global.name.clone(),
                                    value: v,
                                },
                                span: target.span,
                            });
                        } else {
                            self.unsupported(target.span, "resolved global declaration is missing");
                        }
                    } else {
                        self.unsupported(target.span, "assignment target is not a supported local");
                    }
                } else if let ast::ExprKind::Unary {
                    op: ast::UnaryOp::Deref,
                    operand,
                } = &target.kind
                {
                    let (value, _) = self.expr(value);
                    let (reference, _) = self.expr(operand);
                    self.blocks[self.current].instructions.push(Instruction {
                        result: None,
                        ty: Ty::Unit,
                        kind: InstructionKind::StoreThrough { reference, value },
                        span: target.span,
                    });
                } else if matches!(
                    target.kind,
                    ast::ExprKind::Field { .. } | ast::ExprKind::Index { .. }
                ) {
                    let (value, _) = self.expr(value);
                    if let Some(place) = self.lower_place(target) {
                        self.blocks[self.current].instructions.push(Instruction {
                            result: None,
                            ty: Ty::Unit,
                            kind: InstructionKind::StorePlace { place, value },
                            span: target.span,
                        });
                    } else {
                        self.unsupported(
                            target.span,
                            "assignment target is not a supported storage location",
                        );
                    }
                } else {
                    self.unsupported(
                        target.span,
                        "assignment target is not a supported storage location",
                    );
                }
            }
            ast::Stmt::Give(v, span) => {
                let value = v.as_ref().map(|e| self.expr(e).0);
                self.blocks[self.current].terminator = Some(Terminator::Return(value));
                let _ = span;
            }
            ast::Stmt::Expr(e) => {
                self.expr(e);
            }
            ast::Stmt::When {
                condition,
                then,
                otherwise,
            } => {
                let (c, _) = self.expr(condition);
                let yes = self.block();
                let no = self.block();
                let join = self.block();
                self.blocks[self.current].terminator = Some(Terminator::Conditional {
                    condition: c,
                    then_block: yes,
                    else_block: no,
                });
                self.current = yes.0 as usize;
                for x in then {
                    self.stmt(x);
                }
                if self.blocks[self.current].terminator.is_none() {
                    self.blocks[self.current].terminator = Some(Terminator::Branch(join));
                }
                self.current = no.0 as usize;
                if let Some(body) = otherwise {
                    for x in body {
                        self.stmt(x);
                    }
                }
                if self.blocks[self.current].terminator.is_none() {
                    self.blocks[self.current].terminator = Some(Terminator::Branch(join));
                }
                self.current = join.0 as usize;
            }
            ast::Stmt::While { condition, body } => {
                let head = self.block();
                let body_id = self.block();
                let exit = self.block();
                self.blocks[self.current].terminator = Some(Terminator::Branch(head));
                self.current = head.0 as usize;
                let (c, _) = self.expr(condition);
                self.blocks[head.0 as usize].terminator = Some(Terminator::Conditional {
                    condition: c,
                    then_block: body_id,
                    else_block: exit,
                });
                self.current = body_id.0 as usize;
                for x in body {
                    self.stmt(x);
                }
                if self.blocks[self.current].terminator.is_none() {
                    self.blocks[self.current].terminator = Some(Terminator::Branch(head));
                }
                self.current = exit.0 as usize;
            }
            ast::Stmt::Each {
                name,
                iterable,
                body,
            } => {
                let (iterable, iter_ty) = self.expr(iterable);
                if !matches!(iter_ty, Ty::Range(_) | Ty::List(_) | Ty::Array(_, _)) {
                    self.unsupported(name.span, "each requires a range, list, or array");
                    return;
                }
                let cursor = LocalId(self.next_local);
                self.next_local += 1;
                self.local_decls.push(Local {
                    id: cursor,
                    name: format!("$iter{}", cursor.0),
                    ty: Ty::Integer,
                    mutable: true,
                });
                self.blocks[self.current].instructions.push(Instruction {
                    result: None,
                    ty: Ty::Unit,
                    kind: InstructionKind::Write(cursor, Operand::Constant(Constant::Integer(0))),
                    span: name.span,
                });
                let item_ty = match &iter_ty {
                    Ty::Range(t) | Ty::List(t) | Ty::Array(t, _) => *t.clone(),
                    _ => Ty::Error,
                };
                let item = LocalId(self.next_local);
                self.next_local += 1;
                self.local_decls.push(Local {
                    id: item,
                    name: name.name.clone(),
                    ty: item_ty.clone(),
                    mutable: false,
                });
                self.locals.insert(name.span, (item, item_ty.clone()));
                let head = self.block();
                let loop_body = self.block();
                let exit = self.block();
                self.blocks[self.current].terminator = Some(Terminator::Branch(head));
                self.current = head.0 as usize;
                let condition = self.emit(
                    InstructionKind::IterHasNext {
                        iterable: iterable.clone(),
                        cursor,
                    },
                    Ty::Boolean,
                    name.span,
                );
                self.blocks[self.current].terminator = Some(Terminator::Conditional {
                    condition,
                    then_block: loop_body,
                    else_block: exit,
                });
                self.current = loop_body.0 as usize;
                let current = self.emit(
                    InstructionKind::IterCurrent { iterable, cursor },
                    item_ty.clone(),
                    name.span,
                );
                self.blocks[self.current].instructions.push(Instruction {
                    result: None,
                    ty: Ty::Unit,
                    kind: InstructionKind::Write(item, current),
                    span: name.span,
                });
                for statement in body {
                    self.stmt(statement);
                }
                if self.blocks[self.current].terminator.is_none() {
                    self.blocks[self.current].instructions.push(Instruction {
                        result: None,
                        ty: Ty::Unit,
                        kind: InstructionKind::IterAdvance { cursor },
                        span: name.span,
                    });
                    self.blocks[self.current].terminator = Some(Terminator::Branch(head));
                }
                self.current = exit.0 as usize;
            }
        }
    }
    fn expr(&mut self, e: &ast::Expr) -> (Operand, Ty) {
        let (operand, guessed) = self.expr_raw(e);
        let ty = self
            .info
            .expression_types
            .get(&e.span)
            .cloned()
            .unwrap_or(guessed);
        if let Operand::Value(value) = operand {
            if let Some(instruction) = self
                .blocks
                .iter_mut()
                .flat_map(|b| &mut b.instructions)
                .find(|i| i.result == Some(value))
            {
                instruction.ty = ty.clone();
            }
            (Operand::Value(value), ty)
        } else {
            (operand, ty)
        }
    }
    fn expr_raw(&mut self, e: &ast::Expr) -> (Operand, Ty) {
        if let Some(minimum) = lower_minimum_integer_literal(e) {
            return (minimum, Ty::Integer);
        }
        let ty = match &e.kind {
            ast::ExprKind::Int(n) => {
                let c = Constant::Integer(*n as i64);
                return (Operand::Constant(c), Ty::Integer);
            }
            ast::ExprKind::Float(n) => return (Operand::Constant(Constant::Float(*n)), Ty::Float),
            ast::ExprKind::Bool(b) => {
                return (Operand::Constant(Constant::Boolean(*b)), Ty::Boolean)
            }
            ast::ExprKind::Char(c) => {
                return (Operand::Constant(Constant::Character(*c)), Ty::Character)
            }
            ast::ExprKind::Str(parts) => {
                let mut text = String::new();
                for p in parts {
                    if let ast::StringPart::Text(s) = p {
                        text.push_str(s)
                    } else {
                        self.unsupported(
                            e.span,
                            "string interpolation is not supported by IR lowering yet",
                        );
                    }
                }
                return (Operand::Constant(Constant::Text(text)), Ty::Text);
            }
            ast::ExprKind::Name(n) => {
                if let Some(crate::semantic::ResolvedIdentifier::Local(decl)) =
                    self.info.resolved_names.get(&n.span)
                {
                    if let Some((id, t)) = self.locals.get(decl).cloned() {
                        return (self.emit(InstructionKind::Read(id), t.clone(), e.span), t);
                    }
                    if let Some((id, t)) = self.params.get(decl).cloned() {
                        return (Operand::Parameter(id), t);
                    }
                }
                if let Some(crate::semantic::ResolvedIdentifier::Global(index)) =
                    self.info.resolved_names.get(&n.span)
                {
                    let Some(global) = self.info.globals.get(*index) else {
                        self.unsupported(e.span, "invalid resolved global reference");
                        return (Operand::Constant(Constant::Unit), Ty::Error);
                    };
                    return (Operand::Global(global.name.clone()), global.ty.clone());
                }
                if let Some(crate::semantic::ResolvedIdentifier::GraphNode(node_id)) =
                    self.info.resolved_names.get(&n.span)
                {
                    let Some(node) = self.info.graph_nodes.get(*node_id) else {
                        self.unsupported(e.span, "invalid resolved graph cell reference");
                        return (Operand::Constant(Constant::Unit), Ty::Error);
                    };
                    let node_ty = node.ty.clone();
                    return (
                        self.emit(
                            InstructionKind::GraphRead { node_id: *node_id },
                            node_ty.clone(),
                            e.span,
                        ),
                        node_ty,
                    );
                }
                self.unsupported(e.span, "unresolved value in IR lowering");
                Ty::Error
            }
            ast::ExprKind::Binary { op, left, right } => {
                let (a, at) = self.expr(left);
                let (b, bt) = self.expr(right);
                let kind = match op {
                    ast::BinaryOp::Add => BinOp::Add,
                    ast::BinaryOp::Sub => BinOp::Sub,
                    ast::BinaryOp::Mul => BinOp::Mul,
                    ast::BinaryOp::Div => BinOp::Div,
                    ast::BinaryOp::Rem => BinOp::Rem,
                    ast::BinaryOp::Eq => BinOp::Eq,
                    ast::BinaryOp::Ne => BinOp::Ne,
                    ast::BinaryOp::Lt => BinOp::Lt,
                    ast::BinaryOp::Le => BinOp::Le,
                    ast::BinaryOp::Gt => BinOp::Gt,
                    ast::BinaryOp::Ge => BinOp::Ge,
                    ast::BinaryOp::And => BinOp::And,
                    ast::BinaryOp::Or => BinOp::Or,
                };
                let t = if matches!(
                    op,
                    ast::BinaryOp::Eq
                        | ast::BinaryOp::Ne
                        | ast::BinaryOp::Lt
                        | ast::BinaryOp::Le
                        | ast::BinaryOp::Gt
                        | ast::BinaryOp::Ge
                        | ast::BinaryOp::And
                        | ast::BinaryOp::Or
                ) {
                    Ty::Boolean
                } else {
                    at
                };
                let _ = bt;
                return (
                    self.emit(
                        InstructionKind::Binary {
                            op: kind,
                            left: a,
                            right: b,
                        },
                        t.clone(),
                        e.span,
                    ),
                    t,
                );
            }
            ast::ExprKind::Call { callee, args, .. } => {
                if let ast::ExprKind::Name(n) = &callee.kind {
                    if let Some(id) = self.ids.get(&n.name) {
                        let args = args.iter().map(|a| self.expr(a).0).collect();
                        let result = self
                            .info
                            .expression_types
                            .get(&e.span)
                            .cloned()
                            .unwrap_or(Ty::Error);
                        return (
                            self.emit(
                                InstructionKind::Call {
                                    function: *id,
                                    args,
                                },
                                result.clone(),
                                e.span,
                            ),
                            result,
                        );
                    }
                }
                if let ast::ExprKind::Field { object, field } = &callee.kind {
                    if let ast::ExprKind::Name(owner) = &object.kind {
                        if self.info.types.iter().any(|definition| {
                            definition.name == owner.name
                                && matches!(
                                    definition.shape,
                                    crate::semantic::TypeShapeInfo::Enum(_)
                                )
                        }) {
                            let args = args.iter().map(|arg| self.expr(arg).0).collect();
                            let ty = self
                                .info
                                .expression_types
                                .get(&e.span)
                                .cloned()
                                .unwrap_or(Ty::Error);
                            return (
                                self.emit(
                                    InstructionKind::ConstructVariant {
                                        ty: ty.clone(),
                                        variant: field.name.clone(),
                                        args,
                                    },
                                    ty.clone(),
                                    e.span,
                                ),
                                ty,
                            );
                        }
                    }
                    if field.name == "write"
                        && matches!(&object.kind, ast::ExprKind::Name(_))
                        && args.len() == 1
                    {
                        let args = args.iter().map(|a| self.expr(a).0).collect();
                        return (
                            self.emit(
                                InstructionKind::CallBuiltin {
                                    name: "console.write".into(),
                                    args,
                                },
                                Ty::Unit,
                                e.span,
                            ),
                            Ty::Unit,
                        );
                    }
                }
                self.unsupported(
                    e.span,
                    "only direct function calls and console.write are supported by IR lowering",
                );
                Ty::Error
            }
            ast::ExprKind::Struct { path, fields } => {
                let type_name = path
                    .iter()
                    .map(|p| p.name.as_str())
                    .collect::<Vec<_>>()
                    .join(".");
                let operands = fields
                    .iter()
                    .map(|(name, value)| (name.name.clone(), self.expr(value).0))
                    .collect();
                let ty = self
                    .info
                    .expression_types
                    .get(&e.span)
                    .cloned()
                    .unwrap_or(Ty::Error);
                if !self.info.types.iter().any(|t| {
                    t.name == type_name
                        && matches!(t.shape, crate::semantic::TypeShapeInfo::Struct(_))
                }) {
                    self.unsupported(e.span, "struct type is unavailable in semantic information");
                    return (Operand::Constant(Constant::Unit), Ty::Error);
                }
                return (
                    self.emit(
                        InstructionKind::Construct {
                            ty: ty.clone(),
                            fields: operands,
                        },
                        ty.clone(),
                        e.span,
                    ),
                    ty,
                );
            }
            ast::ExprKind::Field { object, field } => {
                if let ast::ExprKind::Name(owner) = &object.kind {
                    if let Some(ty_info) = self.info.types.iter().find(|t| t.name == owner.name) {
                        let ty = self
                            .info
                            .expression_types
                            .get(&e.span)
                            .cloned()
                            .unwrap_or(Ty::Error);
                        if let crate::semantic::TypeShapeInfo::Enum(variants) = &ty_info.shape {
                            if variants
                                .iter()
                                .any(|(name, payload)| name == &field.name && payload.is_empty())
                            {
                                return (
                                    self.emit(
                                        InstructionKind::ConstructVariant {
                                            ty: ty.clone(),
                                            variant: field.name.clone(),
                                            args: vec![],
                                        },
                                        ty.clone(),
                                        e.span,
                                    ),
                                    ty,
                                );
                            }
                        }
                    }
                }
                let object_span = object.span;
                let (mut object, object_ty) = self.expr(object);
                if let Ty::Ref { inner, .. } = object_ty {
                    object = self.emit(
                        InstructionKind::Deref { operand: object },
                        *inner,
                        object_span,
                    );
                }
                let ty = self
                    .info
                    .expression_types
                    .get(&e.span)
                    .cloned()
                    .unwrap_or(Ty::Error);
                return (
                    self.emit(
                        InstructionKind::Field {
                            object,
                            name: field.name.clone(),
                        },
                        ty.clone(),
                        e.span,
                    ),
                    ty,
                );
            }
            ast::ExprKind::List(items) => {
                let values = items.iter().map(|x| self.expr(x).0).collect();
                let ty = self
                    .info
                    .expression_types
                    .get(&e.span)
                    .cloned()
                    .unwrap_or(Ty::Error);
                return (
                    self.emit(
                        InstructionKind::MakeList { elements: values },
                        ty.clone(),
                        e.span,
                    ),
                    ty,
                );
            }
            ast::ExprKind::Map(entries) => {
                let values = entries
                    .iter()
                    .map(|(k, v)| (self.expr(k).0, self.expr(v).0))
                    .collect();
                let ty = self
                    .info
                    .expression_types
                    .get(&e.span)
                    .cloned()
                    .unwrap_or(Ty::Error);
                return (
                    self.emit(
                        InstructionKind::MakeMap { entries: values },
                        ty.clone(),
                        e.span,
                    ),
                    ty,
                );
            }
            ast::ExprKind::Index { object, index } => {
                let (mut object_operand, object_ty) = self.expr(object);
                if let Ty::Ref { inner, .. } = object_ty {
                    object_operand = self.emit(
                        InstructionKind::Deref {
                            operand: object_operand,
                        },
                        *inner,
                        object.span,
                    );
                }
                let (index, _) = self.expr(index);
                let ty = self
                    .info
                    .expression_types
                    .get(&e.span)
                    .cloned()
                    .unwrap_or(Ty::Error);
                return (
                    self.emit(
                        InstructionKind::Index {
                            object: object_operand,
                            index,
                        },
                        ty.clone(),
                        e.span,
                    ),
                    ty,
                );
            }
            ast::ExprKind::Range { start, end } => {
                let (start, _) = self.expr(start);
                let (end, _) = self.expr(end);
                let ty = Ty::Range(Box::new(Ty::Integer));
                return (
                    self.emit(
                        InstructionKind::MakeRange { start, end },
                        ty.clone(),
                        e.span,
                    ),
                    ty,
                );
            }
            ast::ExprKind::Unary {
                op: ast::UnaryOp::Borrow | ast::UnaryOp::BorrowMut,
                operand,
            } => {
                let ty = self
                    .info
                    .expression_types
                    .get(&e.span)
                    .cloned()
                    .unwrap_or(Ty::Error);
                let mutable = matches!(
                    e.kind,
                    ast::ExprKind::Unary {
                        op: ast::UnaryOp::BorrowMut,
                        ..
                    }
                );
                let place = match &operand.kind {
                    ast::ExprKind::Name(name) => match self.info.resolved_names.get(&name.span) {
                        Some(crate::semantic::ResolvedIdentifier::Local(decl)) => self
                            .locals
                            .get(decl)
                            .map(|(id, _)| PlaceRef::Local(*id))
                            .or_else(|| {
                                self.params
                                    .get(decl)
                                    .map(|(id, _)| PlaceRef::Parameter(*id))
                            }),
                        _ => None,
                    },
                    _ => None,
                };
                let Some(place) = place else {
                    self.unsupported(
                        e.span,
                        "borrow operand must lower to a local or parameter place",
                    );
                    return (Operand::Constant(Constant::Unit), Ty::Error);
                };
                return (
                    self.emit(
                        InstructionKind::BorrowPlace { place, mutable },
                        ty.clone(),
                        e.span,
                    ),
                    ty,
                );
            }
            ast::ExprKind::Unary {
                op: ast::UnaryOp::Negate,
                operand,
            } => {
                let (operand, ty) = self.expr(operand);
                return (
                    self.emit(InstructionKind::Negate(operand), ty.clone(), e.span),
                    ty,
                );
            }
            ast::ExprKind::Unary {
                op: ast::UnaryOp::Deref,
                operand,
            } => {
                let (operand, _) = self.expr(operand);
                let ty = self
                    .info
                    .expression_types
                    .get(&e.span)
                    .cloned()
                    .unwrap_or(Ty::Error);
                return (
                    self.emit(InstructionKind::Deref { operand }, ty.clone(), e.span),
                    ty,
                );
            }
            ast::ExprKind::Unary {
                op: ast::UnaryOp::Not,
                operand,
            } => {
                let (v, _) = self.expr(operand);
                return (
                    self.emit(InstructionKind::Not(v), Ty::Boolean, e.span),
                    Ty::Boolean,
                );
            }
            _ => {
                self.unsupported(e.span, "expression is not supported by IR lowering yet");
                Ty::Error
            }
        };
        (Operand::Constant(Constant::Unit), ty)
    }
    fn unsupported(&mut self, span: Span, msg: &str) {
        self.errors.push(Diagnostic::typing(msg, span));
    }
}
