//! In-memory Nimble bytecode and deterministic lowering from validated IR.
use crate::{
    diagnostic::{Diagnostic, Span},
    ir::{
        self, BinOp, Constant as IrConstant, InstructionKind, Module as IrModule,
        Operand as IrOperand, PlaceRef, Ty,
    },
};
use std::{
    collections::{HashMap, HashSet},
    fmt,
};

#[derive(Debug, Clone, PartialEq)]
pub enum Constant {
    Unit,
    Boolean(bool),
    Integer(i64),
    Float(f64),
    Character(char),
    Text(String),
}
impl From<&IrConstant> for Constant {
    fn from(c: &IrConstant) -> Self {
        match c {
            IrConstant::Unit => Self::Unit,
            IrConstant::Boolean(v) => Self::Boolean(*v),
            IrConstant::Integer(v) => Self::Integer(*v),
            IrConstant::Float(v) => Self::Float(*v),
            IrConstant::Character(v) => Self::Character(*v),
            IrConstant::Text(v) => Self::Text(v.clone()),
        }
    }
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Builtin {
    ConsoleWrite,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Operand {
    Constant(u32),
    Register(u32),
    Local(u32),
    Parameter(u32),
    Global(u32),
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Place {
    Local(u32),
    Parameter(u32),
}
#[derive(Debug, Clone, PartialEq)]
pub enum StoragePlace {
    Local(u32),
    Parameter(u32),
    Global(u32),
    Deref(Operand),
    Field {
        base: Box<StoragePlace>,
        name: String,
    },
    Index {
        base: Box<StoragePlace>,
        index: Operand,
    },
}
#[derive(Debug, Clone, PartialEq)]
pub enum Instruction {
    LoadConstant {
        destination: u32,
        constant: u32,
    },
    Move {
        destination: u32,
        source: Operand,
    },
    ReadLocal {
        destination: u32,
        local: u32,
    },
    GraphRead {
        destination: u32,
        node_id: usize,
    },
    GraphUpdate {
        node_id: usize,
        value: Operand,
    },
    WriteLocal {
        local: u32,
        value: Operand,
    },
    WriteGlobal {
        global: u32,
        value: Operand,
    },
    StoreThrough {
        reference: Operand,
        value: Operand,
    },
    StorePlace {
        place: StoragePlace,
        value: Operand,
    },
    Binary {
        destination: u32,
        op: BinOp,
        left: Operand,
        right: Operand,
    },
    Not {
        destination: u32,
        value: Operand,
    },
    Negate {
        destination: u32,
        value: Operand,
    },
    Call {
        destination: u32,
        function: u32,
        args: Vec<Operand>,
    },
    CallBuiltin {
        destination: u32,
        builtin: Builtin,
        args: Vec<Operand>,
    },
    Construct {
        destination: u32,
        type_id: usize,
        fields: Vec<(String, Operand)>,
    },
    Field {
        destination: u32,
        object: Operand,
        name: String,
    },
    MakeList {
        destination: u32,
        elements: Vec<Operand>,
    },
    MakeMap {
        destination: u32,
        entries: Vec<(Operand, Operand)>,
    },
    Index {
        destination: u32,
        object: Operand,
        index: Operand,
    },
    BorrowPlace {
        destination: u32,
        place: Place,
        mutable: bool,
    },
    Deref {
        destination: u32,
        reference: Operand,
    },
    ConstructVariant {
        destination: u32,
        type_id: usize,
        variant: u32,
        args: Vec<Operand>,
    },
    MakeRange {
        destination: u32,
        start: Operand,
        end: Operand,
    },
    IterHasNext {
        destination: u32,
        iterable: Operand,
        cursor: u32,
    },
    IterCurrent {
        destination: u32,
        iterable: Operand,
        cursor: u32,
    },
    IterAdvance {
        cursor: u32,
    },
    Jump {
        target: u32,
    },
    JumpIf {
        condition: Operand,
        then_target: u32,
        else_target: u32,
    },
    Return(Option<Operand>),
    Unreachable,
}
#[derive(Debug, Clone, PartialEq)]
pub struct LocatedInstruction {
    pub instruction: Instruction,
    pub span: Span,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Parameter {
    pub name: String,
    pub ty: Ty,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Local {
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Function {
    pub id: u32,
    pub name: String,
    pub generics: Vec<String>,
    pub params: Vec<Parameter>,
    pub locals: Vec<Local>,
    pub return_type: Ty,
    pub register_types: Vec<Option<Ty>>,
    pub entry: u32,
    pub block_entries: Vec<u32>,
    pub code: Vec<LocatedInstruction>,
    pub span: Span,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Global {
    pub name: String,
    pub ty: Ty,
    pub mutable: bool,
    pub initializer: Option<Operand>,
    pub span: Span,
}
#[derive(Debug, Clone, PartialEq)]
pub struct GraphNode {
    pub id: usize,
    pub name: String,
    pub ty: Ty,
    pub kind: ir::GraphCellKind,
    pub initializer: Option<Constant>,
    pub compute: Option<u32>,
    pub dependencies: Vec<usize>,
    pub span: Span,
}
#[derive(Debug, Clone, PartialEq)]
pub struct Module {
    pub constants: Vec<Constant>,
    pub functions: Vec<Function>,
    pub globals: Vec<Global>,
    pub graph_nodes: Vec<GraphNode>,
    pub types: Vec<ir::TypeDecl>,
}

/// Rejects invalid IR before generating any bytecode.
pub fn generate(ir: &IrModule) -> Result<Module, Vec<Diagnostic>> {
    let errors = ir::validate(ir);
    if !errors.is_empty() {
        return Err(errors);
    }
    let mut builder = Builder {
        constants: vec![],
        module: Module {
            constants: vec![],
            functions: vec![],
            globals: vec![],
            graph_nodes: vec![],
            types: ir.types.clone(),
        },
    };
    let global_ids: HashMap<String, u32> = ir
        .globals
        .iter()
        .enumerate()
        .map(|(i, g)| (g.name.clone(), i as u32))
        .collect();
    for g in &ir.globals {
        let initializer = g
            .initializer
            .as_ref()
            .map(|op| builder.operand(op, &global_ids));
        builder.module.globals.push(Global {
            name: g.name.clone(),
            ty: g.ty.clone(),
            mutable: g.mutable,
            initializer,
            span: g.span,
        });
    }
    for node in &ir.graph_nodes {
        builder.module.graph_nodes.push(GraphNode {
            id: node.id,
            name: node.name.clone(),
            ty: node.ty.clone(),
            kind: node.kind,
            initializer: node.initializer.as_ref().map(Constant::from),
            compute: node.compute.map(|function| function.0),
            dependencies: node.dependencies.clone(),
            span: node.span,
        });
    }
    for f in &ir.functions {
        let function = builder.function(f, &global_ids)?;
        builder.module.functions.push(function);
    }
    builder.module.constants = builder.constants;
    let errors = validate(&builder.module);
    if errors.is_empty() {
        Ok(builder.module)
    } else {
        Err(errors)
    }
}
struct Builder {
    constants: Vec<Constant>,
    module: Module,
}
impl Builder {
    fn constant(&mut self, c: &IrConstant) -> u32 {
        let c = Constant::from(c);
        if let Some(i) = self.constants.iter().position(|x| x == &c) {
            i as u32
        } else {
            let i = self.constants.len() as u32;
            self.constants.push(c);
            i
        }
    }
    fn operand(&mut self, op: &IrOperand, globals: &HashMap<String, u32>) -> Operand {
        match op {
            IrOperand::Constant(c) => Operand::Constant(self.constant(c)),
            IrOperand::Value(v) => Operand::Register(v.0),
            IrOperand::Local(l) => Operand::Local(l.0),
            IrOperand::Parameter(p) => Operand::Parameter(*p),
            IrOperand::Global(n) => Operand::Global(globals.get(n).copied().unwrap_or(u32::MAX)),
        }
    }
    fn storage_place(&mut self, place: &ir::Place, globals: &HashMap<String, u32>) -> StoragePlace {
        match place {
            ir::Place::Local(local) => StoragePlace::Local(local.0),
            ir::Place::Parameter(parameter) => StoragePlace::Parameter(*parameter),
            ir::Place::Global(name) => {
                StoragePlace::Global(globals.get(name).copied().unwrap_or(u32::MAX))
            }
            ir::Place::Deref(reference) => StoragePlace::Deref(self.operand(reference, globals)),
            ir::Place::Field { base, name } => StoragePlace::Field {
                base: Box::new(self.storage_place(base, globals)),
                name: name.clone(),
            },
            ir::Place::Index { base, index } => StoragePlace::Index {
                base: Box::new(self.storage_place(base, globals)),
                index: self.operand(index, globals),
            },
        }
    }
    fn function(
        &mut self,
        f: &ir::Function,
        globals: &HashMap<String, u32>,
    ) -> Result<Function, Vec<Diagnostic>> {
        let mut starts = HashMap::new();
        let mut pc = 0u32;
        for block in &f.blocks {
            starts.insert(block.id, pc);
            pc = pc
                .checked_add(block.instructions.len() as u32 + 1)
                .ok_or_else(|| {
                    vec![Diagnostic::typing("function bytecode is too large", f.span)]
                })?;
        }
        let mut register_types = vec![
            None;
            f.blocks
                .iter()
                .flat_map(|b| &b.instructions)
                .filter_map(|i| i.result)
                .map(|v| v.0 as usize + 1)
                .max()
                .unwrap_or(0)
        ];
        let mut code = Vec::with_capacity(pc as usize);
        for block in &f.blocks {
            for i in &block.instructions {
                let dst = i.result.map(|v| v.0);
                if let Some(d) = dst {
                    register_types[d as usize] = Some(i.ty.clone());
                }
                let get = |o: &IrOperand, b: &mut Self| b.operand(o, globals);
                let ins = match &i.kind {
                    InstructionKind::Load(c) => Instruction::LoadConstant {
                        destination: dst.ok_or_else(|| {
                            vec![Diagnostic::typing("load has no result", i.span)]
                        })?,
                        constant: self.constant(c),
                    },
                    InstructionKind::Read(l) => Instruction::ReadLocal {
                        destination: required_dst(dst, i.span)?,
                        local: l.0,
                    },
                    InstructionKind::GraphRead { node_id } => Instruction::GraphRead {
                        destination: required_dst(dst, i.span)?,
                        node_id: *node_id,
                    },
                    InstructionKind::GraphUpdate { node_id, value } => Instruction::GraphUpdate {
                        node_id: *node_id,
                        value: get(value, self),
                    },
                    InstructionKind::Write(l, v) => Instruction::WriteLocal {
                        local: l.0,
                        value: get(v, self),
                    },
                    InstructionKind::WriteGlobal { name, value } => Instruction::WriteGlobal {
                        global: globals.get(name).copied().unwrap_or(u32::MAX),
                        value: get(value, self),
                    },
                    InstructionKind::StoreThrough { reference, value } => {
                        Instruction::StoreThrough {
                            reference: get(reference, self),
                            value: get(value, self),
                        }
                    }
                    InstructionKind::StorePlace { place, value } => Instruction::StorePlace {
                        place: self.storage_place(place, globals),
                        value: get(value, self),
                    },
                    InstructionKind::Binary { op, left, right } => Instruction::Binary {
                        destination: required_dst(dst, i.span)?,
                        op: *op,
                        left: get(left, self),
                        right: get(right, self),
                    },
                    InstructionKind::Not(v) => Instruction::Not {
                        destination: required_dst(dst, i.span)?,
                        value: get(v, self),
                    },
                    InstructionKind::Negate(v) => Instruction::Negate {
                        destination: required_dst(dst, i.span)?,
                        value: get(v, self),
                    },
                    InstructionKind::Convert { value, .. } => Instruction::Move {
                        destination: required_dst(dst, i.span)?,
                        source: get(value, self),
                    },
                    InstructionKind::Call { function, args } => Instruction::Call {
                        destination: required_dst(dst, i.span)?,
                        function: function.0,
                        args: args.iter().map(|a| get(a, self)).collect(),
                    },
                    InstructionKind::CallBuiltin { name, args } => {
                        if name != "console.write" {
                            return Err(vec![Diagnostic::typing(
                                format!("unsupported IR builtin `{name}`"),
                                i.span,
                            )]);
                        }
                        Instruction::CallBuiltin {
                            destination: required_dst(dst, i.span)?,
                            builtin: Builtin::ConsoleWrite,
                            args: args.iter().map(|a| get(a, self)).collect(),
                        }
                    }
                    InstructionKind::Construct { ty, fields } => {
                        let type_id = match ty {
                            Ty::Named(id, _) => *id,
                            _ => {
                                return Err(vec![Diagnostic::typing(
                                    "struct construction has no named type",
                                    i.span,
                                )])
                            }
                        };
                        Instruction::Construct {
                            destination: required_dst(dst, i.span)?,
                            type_id,
                            fields: fields
                                .iter()
                                .map(|(n, v)| (n.clone(), get(v, self)))
                                .collect(),
                        }
                    }
                    InstructionKind::Field { object, name } => Instruction::Field {
                        destination: required_dst(dst, i.span)?,
                        object: get(object, self),
                        name: name.clone(),
                    },
                    InstructionKind::MakeList { elements } => Instruction::MakeList {
                        destination: required_dst(dst, i.span)?,
                        elements: elements.iter().map(|v| get(v, self)).collect(),
                    },
                    InstructionKind::MakeMap { entries } => Instruction::MakeMap {
                        destination: required_dst(dst, i.span)?,
                        entries: entries
                            .iter()
                            .map(|(k, v)| (get(k, self), get(v, self)))
                            .collect(),
                    },
                    InstructionKind::Index { object, index } => Instruction::Index {
                        destination: required_dst(dst, i.span)?,
                        object: get(object, self),
                        index: get(index, self),
                    },
                    InstructionKind::BorrowPlace { place, mutable } => Instruction::BorrowPlace {
                        destination: required_dst(dst, i.span)?,
                        place: match place {
                            PlaceRef::Local(l) => Place::Local(l.0),
                            PlaceRef::Parameter(p) => Place::Parameter(*p),
                        },
                        mutable: *mutable,
                    },
                    InstructionKind::Deref { operand } => Instruction::Deref {
                        destination: required_dst(dst, i.span)?,
                        reference: get(operand, self),
                    },
                    InstructionKind::ConstructVariant { ty, variant, args } => {
                        let type_id = match ty {
                            Ty::Named(id, _) => *id,
                            _ => {
                                return Err(vec![Diagnostic::typing(
                                    "enum construction has no named type",
                                    i.span,
                                )])
                            }
                        };
                        let variant_id = self
                            .module
                            .types
                            .iter()
                            .find(|t| t.id == type_id)
                            .and_then(|t| {
                                if let crate::semantic::TypeShapeInfo::Enum(v) = &t.shape {
                                    v.iter().position(|(n, _)| n == variant)
                                } else {
                                    None
                                }
                            })
                            .ok_or_else(|| {
                                vec![Diagnostic::typing(
                                    format!("unknown enum variant `{variant}`"),
                                    i.span,
                                )]
                            })?;
                        Instruction::ConstructVariant {
                            destination: required_dst(dst, i.span)?,
                            type_id,
                            variant: variant_id as u32,
                            args: args.iter().map(|v| get(v, self)).collect(),
                        }
                    }
                    InstructionKind::MakeRange { start, end } => Instruction::MakeRange {
                        destination: required_dst(dst, i.span)?,
                        start: get(start, self),
                        end: get(end, self),
                    },
                    InstructionKind::IterHasNext { iterable, cursor } => Instruction::IterHasNext {
                        destination: required_dst(dst, i.span)?,
                        iterable: get(iterable, self),
                        cursor: cursor.0,
                    },
                    InstructionKind::IterCurrent { iterable, cursor } => Instruction::IterCurrent {
                        destination: required_dst(dst, i.span)?,
                        iterable: get(iterable, self),
                        cursor: cursor.0,
                    },
                    InstructionKind::IterAdvance { cursor } => {
                        Instruction::IterAdvance { cursor: cursor.0 }
                    }
                };
                code.push(LocatedInstruction {
                    instruction: ins,
                    span: i.span,
                });
            }
            let term = block.terminator.as_ref().ok_or_else(|| {
                vec![Diagnostic::typing(
                    "validated IR block lost its terminator",
                    f.span,
                )]
            })?;
            let ins = match term {
                ir::Terminator::Branch(id) => Instruction::Jump {
                    target: *starts.get(id).ok_or_else(|| {
                        vec![Diagnostic::typing("IR branch target disappeared", f.span)]
                    })?,
                },
                ir::Terminator::Conditional {
                    condition,
                    then_block,
                    else_block,
                } => Instruction::JumpIf {
                    condition: self.operand(condition, globals),
                    then_target: *starts.get(then_block).ok_or_else(|| {
                        vec![Diagnostic::typing("IR branch target disappeared", f.span)]
                    })?,
                    else_target: *starts.get(else_block).ok_or_else(|| {
                        vec![Diagnostic::typing("IR branch target disappeared", f.span)]
                    })?,
                },
                ir::Terminator::Return(value) => {
                    Instruction::Return(value.as_ref().map(|v| self.operand(v, globals)))
                }
                ir::Terminator::Unreachable => Instruction::Unreachable,
            };
            code.push(LocatedInstruction {
                instruction: ins,
                span: f.span,
            });
        }
        Ok(Function {
            id: f.id.0,
            name: f.name.clone(),
            generics: f.generics.clone(),
            params: f
                .params
                .iter()
                .map(|p| Parameter {
                    name: p.name.clone(),
                    ty: p.ty.clone(),
                })
                .collect(),
            locals: f
                .locals
                .iter()
                .map(|l| Local {
                    name: l.name.clone(),
                    ty: l.ty.clone(),
                    mutable: l.mutable,
                })
                .collect(),
            return_type: f.return_type.clone(),
            register_types,
            entry: *starts
                .get(&f.entry)
                .ok_or_else(|| vec![Diagnostic::typing("IR entry block disappeared", f.span)])?,
            block_entries: f
                .blocks
                .iter()
                .filter_map(|b| starts.get(&b.id).copied())
                .collect(),
            code,
            span: f.span,
        })
    }
}
fn required_dst(dst: Option<u32>, span: Span) -> Result<u32, Vec<Diagnostic>> {
    dst.ok_or_else(|| {
        vec![Diagnostic::typing(
            "value-producing IR instruction has no result",
            span,
        )]
    })
}

/// Verifies bytecode independently of its origin before execution.
pub fn validate(module: &Module) -> Vec<Diagnostic> {
    let mut errors = vec![];
    let mut ids = HashMap::new();
    for f in &module.functions {
        if ids.insert(f.id, f).is_some() {
            errors.push(Diagnostic::typing(
                format!("duplicate bytecode function id {}", f.id),
                f.span,
            ));
        }
    }
    let pure_functions = bytecode_pure_functions(module);
    let mut global_names = HashSet::new();
    for g in &module.globals {
        if !global_names.insert(g.name.as_str()) {
            errors.push(Diagnostic::typing(
                format!("duplicate bytecode global `{}`", g.name),
                g.span,
            ));
        }
        if !valid_type(&g.ty, &module.types, &[]) {
            errors.push(Diagnostic::typing(
                format!("global `{}` has an invalid type", g.name),
                g.span,
            ));
        }
    }
    for g in &module.globals {
        if let Some(op) = &g.initializer {
            if operand_ty(op, module, None, g.span, &mut errors).is_some_and(|ty| ty != g.ty) {
                errors.push(Diagnostic::typing(
                    format!("initializer type mismatch for global `{}`", g.name),
                    g.span,
                ));
            }
        }
    }
    let mut graph_nodes = HashMap::new();
    let mut graph_names = HashSet::new();
    let mut compute_functions = HashSet::new();
    let function_names: HashSet<_> = module
        .functions
        .iter()
        .map(|function| function.name.as_str())
        .collect();
    let type_names: HashSet<_> = module.types.iter().map(|ty| ty.name.as_str()).collect();
    for (position, node) in module.graph_nodes.iter().enumerate() {
        if node.id != position || graph_nodes.insert(node.id, node).is_some() {
            errors.push(Diagnostic::typing(
                format!("invalid or duplicate graph node ID {}", node.id),
                node.span,
            ));
        }
        if !graph_names.insert(node.name.as_str())
            || function_names.contains(node.name.as_str())
            || global_names.contains(node.name.as_str())
            || type_names.contains(node.name.as_str())
        {
            errors.push(Diagnostic::typing(
                format!("duplicate module declaration `{}`", node.name),
                node.span,
            ));
        }
        if !valid_type(&node.ty, &module.types, &[])
            || bytecode_type_contains_reference(&node.ty, &module.types, &mut HashSet::new())
        {
            errors.push(Diagnostic::typing(
                format!(
                    "graph node `{}` has an invalid or reference-containing type",
                    node.name
                ),
                node.span,
            ));
        }
        match node.kind {
            ir::GraphCellKind::State => {
                if node.initializer.is_none()
                    || node.compute.is_some()
                    || !node.dependencies.is_empty()
                {
                    errors.push(Diagnostic::typing(
                        format!("state graph node `{}` has invalid metadata", node.name),
                        node.span,
                    ));
                }
                if node
                    .initializer
                    .as_ref()
                    .is_some_and(|constant| const_ty(constant) != node.ty)
                {
                    errors.push(Diagnostic::typing(
                        format!("state graph node `{}` initializer type mismatch", node.name),
                        node.span,
                    ));
                }
            }
            ir::GraphCellKind::Derived => {
                if node
                    .compute
                    .is_some_and(|function| !compute_functions.insert(function))
                {
                    errors.push(Diagnostic::typing(
                        format!(
                            "derived graph node `{}` shares a compute function",
                            node.name
                        ),
                        node.span,
                    ));
                }
                if node.initializer.is_some() {
                    errors.push(Diagnostic::typing(
                        format!(
                            "derived graph node `{}` has a source initializer",
                            node.name
                        ),
                        node.span,
                    ));
                }
                match node
                    .compute
                    .and_then(|function| ids.get(&function).copied())
                {
                    None => errors.push(Diagnostic::typing(
                        format!("derived graph node `{}` has no compute function", node.name),
                        node.span,
                    )),
                    Some(function) => {
                        if !function.params.is_empty()
                            || !function.locals.is_empty()
                            || !function.generics.is_empty()
                            || function.return_type != node.ty
                        {
                            errors.push(Diagnostic::typing(
                                format!(
                                    "derived graph node `{}` has an invalid compute signature",
                                    node.name
                                ),
                                node.span,
                            ));
                        }
                        for located in &function.code {
                            if matches!(
                                &located.instruction,
                                Instruction::WriteLocal { .. }
                                    | Instruction::WriteGlobal { .. }
                                    | Instruction::StoreThrough { .. }
                                    | Instruction::StorePlace { .. }
                                    | Instruction::GraphUpdate { .. }
                                    | Instruction::CallBuiltin { .. }
                                    | Instruction::BorrowPlace { .. }
                                    | Instruction::Jump { .. }
                                    | Instruction::JumpIf { .. }
                                    | Instruction::IterHasNext { .. }
                                    | Instruction::IterCurrent { .. }
                                    | Instruction::IterAdvance { .. }
                            ) {
                                errors.push(Diagnostic::typing(
                                    format!(
                                        "derived compute function `{}` contains a forbidden effect",
                                        function.name
                                    ),
                                    located.span,
                                ));
                            }
                            if let Instruction::Call {
                                function: callee, ..
                            } = located.instruction
                            {
                                if !pure_functions.contains(&callee) {
                                    errors.push(Diagnostic::typing(
                                        format!("derived compute function `{}` calls a function not proven pure", function.name),
                                        located.span,
                                    ));
                                }
                            }
                            if let Instruction::GraphRead { node_id, .. } = &located.instruction {
                                if !node.dependencies.contains(node_id) {
                                    errors.push(Diagnostic::typing(
                                        format!("derived compute function `{}` reads an undeclared graph node", function.name),
                                        located.span,
                                    ));
                                }
                            }
                            if instruction_operands(&located.instruction).iter().any(|operand| {
                                matches!(operand, Operand::Global(index) if module.globals.get(*index as usize).is_some_and(|global| global.mutable))
                            }) {
                                errors.push(Diagnostic::typing(
                                    format!("derived compute function `{}` reads a mutable global", function.name),
                                    located.span,
                                ));
                            }
                        }
                    }
                }
            }
        }
        let mut unique_dependencies = HashSet::new();
        for dependency in &node.dependencies {
            if !unique_dependencies.insert(*dependency) {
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
    for function in &module.functions {
        if compute_functions.contains(&function.id) {
            continue;
        }
        for located in &function.code {
            if let Instruction::Call {
                function: callee, ..
            } = located.instruction
            {
                if compute_functions.contains(&callee) {
                    errors.push(Diagnostic::typing(
                        "ordinary bytecode must not call a derived compute function directly",
                        located.span,
                    ));
                }
            }
        }
    }
    if bytecode_graph_has_cycle(&graph_nodes) {
        errors.push(Diagnostic::typing(
            "bytecode graph dependency metadata contains a cycle",
            module
                .graph_nodes
                .first()
                .map_or(Span::new(0, 0), |node| node.span),
        ));
    }
    for f in &module.functions {
        if f.code.is_empty() {
            errors.push(Diagnostic::typing(
                format!("function `{}` has no bytecode", f.name),
                f.span,
            ));
            continue;
        }
        let boundaries: HashSet<u32> = f.block_entries.iter().copied().collect();
        if !boundaries.contains(&f.entry) || f.entry as usize >= f.code.len() {
            errors.push(Diagnostic::typing(
                format!("function `{}` has invalid entry point", f.name),
                f.span,
            ));
        }
        if boundaries.len() != f.block_entries.len() {
            errors.push(Diagnostic::typing(
                format!("function `{}` has duplicate block entries", f.name),
                f.span,
            ));
        }
        if f.register_types.iter().any(|t| {
            t.as_ref()
                .is_some_and(|ty| !valid_type(ty, &module.types, &f.generics))
        }) {
            errors.push(Diagnostic::typing(
                format!("function `{}` has invalid register types", f.name),
                f.span,
            ));
        }
        for (pc, located) in f.code.iter().enumerate() {
            let bad_operand = |op: &Operand, errors: &mut Vec<Diagnostic>| {
                let _ = operand_ty(op, module, Some(f), located.span, errors);
            };
            match &located.instruction {
                Instruction::LoadConstant {
                    destination,
                    constant,
                } => {
                    if *constant as usize >= module.constants.len() {
                        errors.push(Diagnostic::typing(
                            "constant index is out of range",
                            located.span,
                        ));
                    }
                    check_dest(*destination, f, located.span, &mut errors);
                }
                Instruction::Move {
                    destination,
                    source,
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    bad_operand(source, &mut errors);
                }
                Instruction::ReadLocal { destination, local } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    if *local as usize >= f.locals.len() {
                        errors.push(Diagnostic::typing(
                            "local index is out of range",
                            located.span,
                        ));
                    }
                }
                Instruction::GraphRead {
                    destination,
                    node_id,
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    if !graph_nodes.contains_key(node_id) {
                        errors.push(Diagnostic::typing(
                            format!("graph read references missing node {node_id}"),
                            located.span,
                        ));
                    }
                }
                Instruction::GraphUpdate { node_id, value } => {
                    match graph_nodes.get(node_id) {
                        Some(node) if node.kind == ir::GraphCellKind::State => {}
                        Some(_) => errors.push(Diagnostic::typing(
                            "graph update target is not a state node",
                            located.span,
                        )),
                        None => errors.push(Diagnostic::typing(
                            format!("graph update references missing node {node_id}"),
                            located.span,
                        )),
                    }
                    bad_operand(value, &mut errors);
                }
                Instruction::WriteLocal { local, value } => {
                    if *local as usize >= f.locals.len() {
                        errors.push(Diagnostic::typing(
                            "local index is out of range",
                            located.span,
                        ));
                    }
                    bad_operand(value, &mut errors);
                }
                Instruction::WriteGlobal { global, value } => {
                    if *global as usize >= module.globals.len() {
                        errors.push(Diagnostic::typing(
                            "global index is out of range",
                            located.span,
                        ));
                    }
                    bad_operand(value, &mut errors);
                }
                Instruction::StoreThrough { reference, value } => {
                    bad_operand(reference, &mut errors);
                    bad_operand(value, &mut errors);
                }
                Instruction::StorePlace { place, value } => {
                    bad_operand(value, &mut errors);
                    for operand in storage_place_operands(place) {
                        bad_operand(operand, &mut errors);
                    }
                }
                Instruction::Binary {
                    destination,
                    left,
                    right,
                    ..
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    bad_operand(left, &mut errors);
                    bad_operand(right, &mut errors);
                }
                Instruction::Not { destination, value }
                | Instruction::Negate { destination, value }
                | Instruction::Deref {
                    destination,
                    reference: value,
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    bad_operand(value, &mut errors);
                }
                Instruction::Call {
                    destination,
                    function,
                    args,
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    if let Some(callee) = ids.get(function) {
                        if args.len() != callee.params.len() {
                            errors.push(Diagnostic::typing(
                                format!(
                                    "call to `{}` expects {} arguments, found {}",
                                    callee.name,
                                    callee.params.len(),
                                    args.len()
                                ),
                                located.span,
                            ));
                        }
                        for a in args {
                            bad_operand(a, &mut errors);
                        }
                    } else {
                        errors.push(Diagnostic::typing(
                            format!("call references missing function {function}"),
                            located.span,
                        ));
                    }
                }
                Instruction::CallBuiltin {
                    destination, args, ..
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    for a in args {
                        bad_operand(a, &mut errors);
                    }
                }
                Instruction::Construct {
                    destination,
                    type_id,
                    fields,
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    if !module.types.iter().any(|t| {
                        t.id == *type_id
                            && matches!(t.shape, crate::semantic::TypeShapeInfo::Struct(_))
                    }) {
                        errors.push(Diagnostic::typing("invalid struct type id", located.span));
                    }
                    for (_, o) in fields {
                        bad_operand(o, &mut errors);
                    }
                }
                Instruction::Field {
                    destination,
                    object,
                    ..
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    bad_operand(object, &mut errors);
                }
                Instruction::MakeList {
                    destination,
                    elements,
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    for o in elements {
                        bad_operand(o, &mut errors);
                    }
                }
                Instruction::MakeMap {
                    destination,
                    entries,
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    for (k, v) in entries {
                        bad_operand(k, &mut errors);
                        bad_operand(v, &mut errors);
                    }
                }
                Instruction::Index {
                    destination,
                    object,
                    index,
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    bad_operand(object, &mut errors);
                    bad_operand(index, &mut errors);
                }
                Instruction::BorrowPlace {
                    destination, place, ..
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    if matches!(place,Place::Local(i) if *i as usize>=f.locals.len())
                        || matches!(place,Place::Parameter(i) if *i as usize>=f.params.len())
                    {
                        errors.push(Diagnostic::typing(
                            "borrow place index is out of range",
                            located.span,
                        ));
                    }
                }
                Instruction::ConstructVariant {
                    destination,
                    type_id,
                    variant,
                    args,
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    if let Some(t) = module.types.iter().find(|t| t.id == *type_id) {
                        if !matches!(&t.shape,crate::semantic::TypeShapeInfo::Enum(v) if (*variant as usize)<v.len())
                        {
                            errors.push(Diagnostic::typing(
                                "enum variant index is out of range",
                                located.span,
                            ));
                        }
                    } else {
                        errors.push(Diagnostic::typing(
                            "enum type id is out of range",
                            located.span,
                        ));
                    }
                    for a in args {
                        bad_operand(a, &mut errors);
                    }
                }
                Instruction::MakeRange {
                    destination,
                    start,
                    end,
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    bad_operand(start, &mut errors);
                    bad_operand(end, &mut errors);
                }
                Instruction::IterHasNext {
                    destination,
                    iterable,
                    cursor,
                }
                | Instruction::IterCurrent {
                    destination,
                    iterable,
                    cursor,
                } => {
                    check_dest(*destination, f, located.span, &mut errors);
                    if *cursor as usize >= f.locals.len() {
                        errors.push(Diagnostic::typing(
                            "iterator cursor local is out of range",
                            located.span,
                        ));
                    }
                    bad_operand(iterable, &mut errors);
                }
                Instruction::IterAdvance { cursor } => {
                    if *cursor as usize >= f.locals.len() {
                        errors.push(Diagnostic::typing(
                            "iterator cursor local is out of range",
                            located.span,
                        ));
                    }
                }
                Instruction::Jump { target } => {
                    check_target(*target, pc, f, &boundaries, &mut errors, located.span)
                }
                Instruction::JumpIf {
                    condition,
                    then_target,
                    else_target,
                } => {
                    bad_operand(condition, &mut errors);
                    check_target(*then_target, pc, f, &boundaries, &mut errors, located.span);
                    check_target(*else_target, pc, f, &boundaries, &mut errors, located.span);
                }
                Instruction::Return(value) => {
                    if let Some(v) = value {
                        bad_operand(v, &mut errors);
                    }
                }
                Instruction::Unreachable => {}
            }
        }
        verify_function(f, module, &ids, &mut errors);
        let last = &f.code[f.code.len() - 1].instruction;
        if !matches!(
            last,
            Instruction::Return(_)
                | Instruction::Unreachable
                | Instruction::Jump { .. }
                | Instruction::JumpIf { .. }
        ) {
            errors.push(Diagnostic::typing(
                format!(
                    "function `{}` may fall through its bytecode boundary",
                    f.name
                ),
                f.span,
            ));
        }
    }
    errors
}
fn verify_function(
    f: &Function,
    module: &Module,
    functions: &HashMap<u32, &Function>,
    errors: &mut Vec<Diagnostic>,
) {
    if f.code.is_empty() {
        return;
    }
    let mut entries = f.block_entries.clone();
    entries.sort_unstable();
    entries.dedup();
    if entries.first() != Some(&0) || entries.iter().any(|pc| *pc as usize >= f.code.len()) {
        errors.push(Diagnostic::typing(
            format!("function `{}` has malformed block boundaries", f.name),
            f.span,
        ));
        return;
    }
    let mut block_at = vec![u32::MAX; f.code.len()];
    for (index, start) in entries.iter().enumerate() {
        let end = entries
            .get(index + 1)
            .copied()
            .unwrap_or(f.code.len() as u32);
        if *start >= end {
            continue;
        }
        for block in &mut block_at[*start as usize..end as usize] {
            *block = *start;
        }
        if f.code[*start as usize..end as usize - 1]
            .iter()
            .any(|i| is_terminator(&i.instruction))
        {
            errors.push(Diagnostic::typing(
                "terminator appears before the end of a bytecode block",
                f.code[*start as usize].span,
            ));
        }
        if !is_terminator(&f.code[end as usize - 1].instruction) {
            errors.push(Diagnostic::typing(
                "bytecode block does not end in a terminator",
                f.code[end as usize - 1].span,
            ));
        }
    }

    let mut edges: HashMap<u32, Vec<u32>> = HashMap::new();
    for (index, start) in entries.iter().enumerate() {
        let end = entries
            .get(index + 1)
            .copied()
            .unwrap_or(f.code.len() as u32);
        if let Some(last) = end.checked_sub(1).and_then(|pc| f.code.get(pc as usize)) {
            match last.instruction {
                Instruction::Jump { target } => {
                    if block_at.get(target as usize) == Some(start)
                        || entries.binary_search(&target).is_ok()
                    {
                        edges.entry(*start).or_default().push(target);
                    }
                }
                Instruction::JumpIf {
                    then_target,
                    else_target,
                    ..
                } => {
                    for target in [then_target, else_target] {
                        if entries.binary_search(&target).is_ok() {
                            edges.entry(*start).or_default().push(target);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let reachable = bc_reachable(f.entry, &edges);
    let dominators = bc_dominators(f.entry, &reachable, &edges);

    let mut defs: HashMap<u32, (u32, usize)> = HashMap::new();
    for (pc, located) in f.code.iter().enumerate() {
        if let Some(register) = bc_destination(&located.instruction) {
            if defs.insert(register, (block_at[pc], pc)).is_some() {
                errors.push(Diagnostic::typing(
                    format!("register {register} is defined more than once"),
                    located.span,
                ));
            }
        }
    }

    let all_locals: HashSet<u32> = (0..f.locals.len() as u32).collect();
    let mut assigned_in: HashMap<u32, HashSet<u32>> = entries
        .iter()
        .map(|start| {
            (
                *start,
                if *start == f.entry {
                    HashSet::new()
                } else {
                    all_locals.clone()
                },
            )
        })
        .collect();
    for _ in 0..=entries.len() {
        let mut changed = false;
        for start in &entries {
            if *start == f.entry || !reachable.contains(start) {
                continue;
            }
            let predecessors: Vec<u32> = edges
                .iter()
                .filter(|(_, targets)| targets.contains(start))
                .map(|(source, _)| *source)
                .collect();
            if predecessors.is_empty() {
                continue;
            }
            let mut incoming = all_locals.clone();
            for predecessor in predecessors {
                let mut outgoing = assigned_in.get(&predecessor).cloned().unwrap_or_default();
                let end = entries
                    .iter()
                    .copied()
                    .find(|next| next > &predecessor)
                    .unwrap_or(f.code.len() as u32);
                for instruction in &f.code[predecessor as usize..end as usize] {
                    if let Instruction::WriteLocal { local, .. } = instruction.instruction {
                        outgoing.insert(local);
                    }
                }
                incoming = incoming.intersection(&outgoing).copied().collect();
            }
            if assigned_in.get(start) != Some(&incoming) {
                assigned_in.insert(*start, incoming);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for (pc, located) in f.code.iter().enumerate() {
        let block = block_at[pc];
        let mut assigned = assigned_in.get(&block).cloned().unwrap_or_default();
        let block_start = block as usize;
        for earlier in &f.code[block_start..pc] {
            if let Instruction::WriteLocal { local, .. } = earlier.instruction {
                assigned.insert(local);
            }
        }
        for operand in instruction_operands(&located.instruction) {
            verify_operand(
                operand,
                f,
                module,
                &defs,
                &dominators,
                &assigned,
                pc,
                block,
                located.span,
                errors,
            );
        }
        if let Instruction::StorePlace { place, .. } = &located.instruction {
            if let Some(local) = storage_place_local_root(place) {
                if !assigned.contains(&local) {
                    errors.push(Diagnostic::typing(
                        format!("local {local} may be read before initialization"),
                        located.span,
                    ));
                }
            }
        }
        match &located.instruction {
            Instruction::BorrowPlace {
                place: Place::Local(local),
                ..
            } if !assigned.contains(local) => {
                errors.push(Diagnostic::typing(
                    format!("local {local} may be borrowed before initialization"),
                    located.span,
                ));
            }
            Instruction::ReadLocal { local, .. } => {
                if !assigned.contains(local) {
                    errors.push(Diagnostic::typing(
                        format!("local {local} may be read before initialization"),
                        located.span,
                    ));
                }
                if let (Some(local), Some(destination)) = (
                    f.locals.get(*local as usize),
                    bc_destination(&located.instruction)
                        .and_then(|dst| f.register_types.get(dst as usize))
                        .and_then(Clone::clone),
                ) {
                    if local.ty != destination {
                        errors.push(Diagnostic::typing(
                            "local read result type mismatch",
                            located.span,
                        ));
                    }
                }
            }
            Instruction::WriteLocal { local, value } => {
                if let (Some(meta), Some(ty)) = (
                    f.locals.get(*local as usize),
                    operand_ty(value, module, Some(f), located.span, errors),
                ) {
                    if meta.ty != ty {
                        errors.push(Diagnostic::typing(
                            "local write type mismatch",
                            located.span,
                        ));
                    }
                }
                assigned.insert(*local);
            }
            Instruction::Binary {
                destination,
                op,
                left,
                right,
            } => {
                let l = operand_ty(left, module, Some(f), located.span, errors);
                let r = operand_ty(right, module, Some(f), located.span, errors);
                let out = f
                    .register_types
                    .get(*destination as usize)
                    .and_then(Clone::clone);
                let logical = matches!(op, BinOp::And | BinOp::Or);
                let comparison = matches!(
                    op,
                    BinOp::Eq | BinOp::Ne | BinOp::Lt | BinOp::Le | BinOp::Gt | BinOp::Ge
                );
                if l != r
                    || (logical && l != Some(Ty::Boolean))
                    || (!logical && !comparison && !matches!(l, Some(Ty::Integer | Ty::Float)))
                    || (comparison && out != Some(Ty::Boolean))
                    || (!comparison && !logical && out != l)
                {
                    errors.push(Diagnostic::typing(
                        "binary instruction operand or result types are inconsistent",
                        located.span,
                    ));
                }
            }
            Instruction::Not { destination, value } => {
                if operand_ty(value, module, Some(f), located.span, errors) != Some(Ty::Boolean)
                    || f.register_types
                        .get(*destination as usize)
                        .and_then(Clone::clone)
                        != Some(Ty::Boolean)
                {
                    errors.push(Diagnostic::typing(
                        "not instruction requires and returns Boolean",
                        located.span,
                    ));
                }
            }
            Instruction::Call {
                destination,
                function,
                args,
            } => {
                if let Some(callee) = functions.get(function) {
                    if args.len() != callee.params.len() {
                        errors.push(Diagnostic::typing(
                            "function call argument count mismatch",
                            located.span,
                        ));
                    }
                    let mut bindings = HashMap::new();
                    for (arg, param) in args.iter().zip(&callee.params) {
                        if let Some(actual) = operand_ty(arg, module, Some(f), located.span, errors)
                        {
                            if !match_pattern(&param.ty, &actual, &callee.generics, &mut bindings) {
                                errors.push(Diagnostic::typing(
                                    "function call argument type mismatch",
                                    located.span,
                                ));
                            }
                        }
                    }
                    if f.register_types
                        .get(*destination as usize)
                        .and_then(Clone::clone)
                        .as_ref()
                        .is_some_and(|ty| {
                            !match_pattern(&callee.return_type, ty, &callee.generics, &mut bindings)
                        })
                    {
                        errors.push(Diagnostic::typing(
                            "function call result type mismatch",
                            located.span,
                        ));
                    }
                }
            }
            Instruction::WriteGlobal { global, value } => {
                if let (Some(metadata), Some(actual)) = (
                    module.globals.get(*global as usize),
                    operand_ty(value, module, Some(f), located.span, errors),
                ) {
                    if !metadata.mutable || metadata.ty != actual {
                        errors.push(Diagnostic::typing(
                            "global write has invalid mutability or type",
                            located.span,
                        ));
                    }
                }
            }
            Instruction::CallBuiltin {
                builtin,
                destination,
                args,
            } => {
                let result_type = f
                    .register_types
                    .get(*destination as usize)
                    .and_then(Clone::clone);
                if result_type != Some(Ty::Unit) || args.len() != 1 {
                    errors.push(Diagnostic::typing(
                        "builtin call has invalid arity or result type",
                        located.span,
                    ));
                }
                if *builtin == Builtin::ConsoleWrite {
                    if let Some(argument) = args
                        .first()
                        .and_then(|arg| operand_ty(arg, module, Some(f), located.span, errors))
                    {
                        if !matches!(
                            argument,
                            Ty::Integer | Ty::Float | Ty::Boolean | Ty::Character | Ty::Text
                        ) {
                            errors.push(Diagnostic::typing(
                                "console.write argument is not displayable",
                                located.span,
                            ));
                        }
                    }
                }
            }
            Instruction::JumpIf { condition, .. } => {
                if operand_ty(condition, module, Some(f), located.span, errors) != Some(Ty::Boolean)
                {
                    errors.push(Diagnostic::typing(
                        "conditional jump expects Boolean",
                        located.span,
                    ));
                }
            }
            Instruction::Return(value) => match (value, &f.return_type) {
                (None, Ty::Unit) => {}
                (Some(value), expected)
                    if operand_ty(value, module, Some(f), located.span, errors).as_ref()
                        == Some(expected) => {}
                _ => errors.push(Diagnostic::typing(
                    "return value does not match function signature",
                    located.span,
                )),
            },
            Instruction::LoadConstant {
                destination,
                constant,
            } => {
                if let (Some(c), Some(ty)) = (
                    module.constants.get(*constant as usize),
                    f.register_types
                        .get(*destination as usize)
                        .and_then(Clone::clone),
                ) {
                    if const_ty(c) != ty {
                        errors.push(Diagnostic::typing(
                            "constant load result type mismatch",
                            located.span,
                        ));
                    }
                }
            }
            Instruction::Move {
                destination,
                source,
            } => {
                if let (Some(src), Some(dst)) = (
                    operand_ty(source, module, Some(f), located.span, errors),
                    f.register_types
                        .get(*destination as usize)
                        .and_then(Clone::clone),
                ) {
                    if src != dst {
                        errors.push(Diagnostic::typing(
                            "move changes the value type",
                            located.span,
                        ));
                    }
                }
            }
            _ => {}
        }
        verify_operation_types(f, module, located, errors);
    }
}

fn verify_operation_types(
    function: &Function,
    module: &Module,
    located: &LocatedInstruction,
    errors: &mut Vec<Diagnostic>,
) {
    let ty_of = |operand: &Operand, errors: &mut Vec<Diagnostic>| {
        operand_ty(operand, module, Some(function), located.span, errors)
    };
    let destination = |register: u32| {
        function
            .register_types
            .get(register as usize)
            .and_then(Clone::clone)
    };
    let invalid = |message: &str, errors: &mut Vec<Diagnostic>| {
        errors.push(Diagnostic::typing(message, located.span));
    };
    match &located.instruction {
        Instruction::GraphRead {
            destination: dst,
            node_id,
        } => {
            let node_ty = module
                .graph_nodes
                .iter()
                .find(|node| node.id == *node_id)
                .map(|node| node.ty.clone());
            if node_ty.is_none() || node_ty != destination(*dst) {
                invalid("graph read result type does not match its node", errors);
            }
        }
        Instruction::GraphUpdate { node_id, value } => {
            let target = module.graph_nodes.iter().find(|node| node.id == *node_id);
            match target {
                Some(node) if node.kind == ir::GraphCellKind::State => {
                    if ty_of(value, errors).as_ref() != Some(&node.ty) {
                        invalid(
                            "graph update value type does not match its state node",
                            errors,
                        );
                    }
                }
                _ => invalid("graph update target is not a state node", errors),
            }
        }
        Instruction::Negate {
            destination: dst,
            value,
        } => {
            let source = ty_of(value, errors);
            if !matches!(source, Some(Ty::Integer | Ty::Float)) || source != destination(*dst) {
                invalid("negate operand and result types are inconsistent", errors);
            }
        }
        Instruction::Construct {
            destination: dst,
            type_id,
            fields,
        } => {
            let actual = destination(*dst);
            let Some(decl) = module.types.iter().find(|decl| decl.id == *type_id) else {
                return;
            };
            let crate::semantic::TypeShapeInfo::Struct(expected_fields) = &decl.shape else {
                return;
            };
            if !matches!(actual, Some(Ty::Named(id, _)) if id == *type_id) {
                invalid("struct construction result type is inconsistent", errors);
                return;
            }
            let Some(Ty::Named(_, arguments)) = actual else {
                return;
            };
            if fields.len() != expected_fields.len() {
                invalid("struct construction field count mismatch", errors);
            }
            for (name, value) in fields {
                let Some((_, expected)) = expected_fields.iter().find(|(field, _)| field == name)
                else {
                    invalid("struct construction references an unknown field", errors);
                    continue;
                };
                let expected = specialize_type(expected, &decl.generics, &arguments);
                if ty_of(value, errors).as_ref() != Some(&expected) {
                    invalid("struct field initializer type mismatch", errors);
                }
            }
        }
        Instruction::StorePlace { place, value } => {
            let place_ty = storage_place_type(place, function, module, located.span, errors);
            let value_ty = ty_of(value, errors);
            if let Some((expected, mutable)) = place_ty {
                if !mutable {
                    invalid("assignment target is not mutable", errors);
                }
                if value_ty.as_ref().is_some_and(|actual| actual != &expected) {
                    invalid("assignment value type does not match storage place", errors);
                }
            }
        }
        Instruction::Field {
            destination: dst,
            object,
            name,
        } => {
            let object_ty = ty_of(object, errors);
            let Some(Ty::Named(type_id, arguments)) = object_ty else {
                invalid("field access requires a struct value", errors);
                return;
            };
            let Some(decl) = module.types.iter().find(|decl| decl.id == type_id) else {
                return;
            };
            let crate::semantic::TypeShapeInfo::Struct(fields) = &decl.shape else {
                return;
            };
            let Some((_, field_ty)) = fields.iter().find(|(field, _)| field == name) else {
                invalid("field access references an unknown field", errors);
                return;
            };
            if destination(*dst) != Some(specialize_type(field_ty, &decl.generics, &arguments)) {
                invalid("field access result type mismatch", errors);
            }
        }
        Instruction::MakeList {
            destination: dst,
            elements,
        } => {
            let result_ty = destination(*dst);
            if let Some(Ty::Array(_, declared_length)) = &result_ty {
                if u64::try_from(elements.len()).ok() != Some(*declared_length) {
                    invalid(
                        "array construction length does not match its declared size",
                        errors,
                    );
                }
            }
            let Some(element_ty) = result_ty.and_then(|ty| match ty {
                Ty::List(inner) | Ty::Array(inner, _) => Some(*inner),
                _ => None,
            }) else {
                invalid("list construction result type is not a collection", errors);
                return;
            };
            for element in elements {
                if ty_of(element, errors).as_ref() != Some(&element_ty) {
                    invalid("list element type mismatch", errors);
                }
            }
        }
        Instruction::MakeMap {
            destination: dst,
            entries,
        } => {
            let Some(Ty::Map(key_ty, value_ty)) = destination(*dst) else {
                invalid("map construction result type is not Map", errors);
                return;
            };
            for (key, value) in entries {
                if ty_of(key, errors).as_ref() != Some(&*key_ty)
                    || ty_of(value, errors).as_ref() != Some(&*value_ty)
                {
                    invalid("map entry type mismatch", errors);
                }
            }
        }
        Instruction::Index {
            destination: dst,
            object,
            index,
        } => {
            let object_ty = ty_of(object, errors);
            let index_ty = ty_of(index, errors);
            let element = match object_ty {
                Some(Ty::List(inner) | Ty::Array(inner, _)) if index_ty == Some(Ty::Integer) => {
                    Some(*inner)
                }
                Some(Ty::Map(key, value)) if index_ty.as_ref() == Some(key.as_ref()) => {
                    Some(*value)
                }
                _ => None,
            };
            if element.is_none() || element != destination(*dst) {
                invalid("index operands or result type are inconsistent", errors);
            }
        }
        Instruction::BorrowPlace {
            destination: dst,
            place,
            mutable,
        } => {
            match place {
                Place::Local(index)
                    if *mutable
                        && function
                            .locals
                            .get(*index as usize)
                            .is_some_and(|local| !local.mutable) =>
                {
                    invalid("mutable borrow refers to an immutable local", errors);
                }
                Place::Parameter(_) if *mutable => {
                    invalid(
                        "mutable borrow of a parameter place is not supported",
                        errors,
                    );
                }
                _ => {}
            }
            let place_ty = match place {
                Place::Local(index) => function
                    .locals
                    .get(*index as usize)
                    .map(|local| local.ty.clone()),
                Place::Parameter(index) => function
                    .params
                    .get(*index as usize)
                    .map(|parameter| parameter.ty.clone()),
            };
            if place_ty.map(|inner| Ty::Ref {
                mutable: *mutable,
                inner: Box::new(inner),
            }) != destination(*dst)
            {
                invalid(
                    "reference result type is inconsistent with its place",
                    errors,
                );
            }
        }
        Instruction::Deref {
            destination: dst,
            reference,
        } => {
            let result = match ty_of(reference, errors) {
                Some(Ty::Ref { inner, .. }) => Some(*inner),
                _ => None,
            };
            if result.is_none() || result != destination(*dst) {
                invalid("dereference operand or result type is inconsistent", errors);
            }
        }
        Instruction::ConstructVariant {
            destination: dst,
            type_id,
            variant,
            args,
        } => {
            let Some(decl) = module.types.iter().find(|decl| decl.id == *type_id) else {
                return;
            };
            let crate::semantic::TypeShapeInfo::Enum(variants) = &decl.shape else {
                return;
            };
            let Some((_, payload)) = variants.get(*variant as usize) else {
                return;
            };
            if !matches!(destination(*dst), Some(Ty::Named(id, _)) if id == *type_id)
                || args.len() != payload.len()
            {
                invalid(
                    "enum constructor result or payload count is inconsistent",
                    errors,
                );
            }
            let arguments = match destination(*dst) {
                Some(Ty::Named(_, arguments)) => arguments,
                _ => vec![],
            };
            for (arg, expected) in args.iter().zip(payload) {
                let expected = specialize_type(expected, &decl.generics, &arguments);
                if ty_of(arg, errors).as_ref() != Some(&expected) {
                    invalid("enum payload type mismatch", errors);
                }
            }
        }
        Instruction::MakeRange {
            destination: dst,
            start,
            end,
        } => {
            if ty_of(start, errors) != Some(Ty::Integer)
                || ty_of(end, errors) != Some(Ty::Integer)
                || destination(*dst) != Some(Ty::Range(Box::new(Ty::Integer)))
            {
                invalid(
                    "range instruction requires Integer bounds and result",
                    errors,
                );
            }
        }
        Instruction::IterHasNext {
            destination: dst,
            iterable,
            cursor,
        } => {
            let valid_iterable = matches!(
                ty_of(iterable, errors),
                Some(Ty::Range(_) | Ty::List(_) | Ty::Array(_, _))
            );
            let cursor_is_integer = function
                .locals
                .get(*cursor as usize)
                .is_some_and(|local| local.ty == Ty::Integer);
            if !valid_iterable || !cursor_is_integer || destination(*dst) != Some(Ty::Boolean) {
                invalid("iterator test types are inconsistent", errors);
            }
        }
        Instruction::IterCurrent {
            destination: dst,
            iterable,
            cursor,
        } => {
            let element = match ty_of(iterable, errors) {
                Some(Ty::Range(inner) | Ty::List(inner) | Ty::Array(inner, _)) => Some(*inner),
                _ => None,
            };
            let cursor_is_integer = function
                .locals
                .get(*cursor as usize)
                .is_some_and(|local| local.ty == Ty::Integer);
            if !cursor_is_integer || element.is_none() || element != destination(*dst) {
                invalid("iterator value types are inconsistent", errors);
            }
        }
        Instruction::IterAdvance { cursor } => {
            if !function
                .locals
                .get(*cursor as usize)
                .is_some_and(|local| local.ty == Ty::Integer)
            {
                invalid("iterator cursor must be an Integer local", errors);
            }
        }
        Instruction::StoreThrough { reference, value } if !matches!((ty_of(reference, errors), ty_of(value, errors)), (Some(Ty::Ref { mutable: true, inner }), Some(value)) if *inner == value) =>
        {
            invalid(
                "store-through requires a mutable reference and matching value",
                errors,
            );
        }
        _ => {}
    }
}

fn storage_place_type(
    place: &StoragePlace,
    function: &Function,
    module: &Module,
    span: Span,
    errors: &mut Vec<Diagnostic>,
) -> Option<(Ty, bool)> {
    match place {
        StoragePlace::Local(local) => function
            .locals
            .get(*local as usize)
            .map(|local| (local.ty.clone(), local.mutable))
            .or_else(|| {
                errors.push(Diagnostic::typing(
                    "assignment local index is out of range",
                    span,
                ));
                None
            }),
        StoragePlace::Parameter(parameter) => function
            .params
            .get(*parameter as usize)
            .map(|param| (param.ty.clone(), false))
            .or_else(|| {
                errors.push(Diagnostic::typing(
                    "assignment parameter index is out of range",
                    span,
                ));
                None
            }),
        StoragePlace::Global(global) => module
            .globals
            .get(*global as usize)
            .map(|global| (global.ty.clone(), global.mutable))
            .or_else(|| {
                errors.push(Diagnostic::typing(
                    "assignment global index is out of range",
                    span,
                ));
                None
            }),
        StoragePlace::Deref(reference) => {
            match operand_ty(reference, module, Some(function), span, errors) {
                Some(Ty::Ref { mutable, inner }) => Some((*inner, mutable)),
                Some(_) => {
                    errors.push(Diagnostic::typing(
                        "assignment dereference must be a reference",
                        span,
                    ));
                    None
                }
                None => None,
            }
        }
        StoragePlace::Field { base, name } => {
            let (base_ty, mutable) = storage_place_type(base, function, module, span, errors)?;
            let Ty::Named(type_id, arguments) = base_ty else {
                errors.push(Diagnostic::typing(
                    "field assignment requires a struct",
                    span,
                ));
                return None;
            };
            let decl = module.types.iter().find(|decl| decl.id == type_id)?;
            let crate::semantic::TypeShapeInfo::Struct(fields) = &decl.shape else {
                errors.push(Diagnostic::typing(
                    "field assignment requires a struct",
                    span,
                ));
                return None;
            };
            let Some((_, field_ty)) = fields.iter().find(|(field, _)| field == name) else {
                errors.push(Diagnostic::typing(
                    format!("unknown struct field `{name}`"),
                    span,
                ));
                return None;
            };
            Some((
                specialize_type(field_ty, &decl.generics, &arguments),
                mutable,
            ))
        }
        StoragePlace::Index { base, index } => {
            let (base_ty, mutable) = storage_place_type(base, function, module, span, errors)?;
            if operand_ty(index, module, Some(function), span, errors) != Some(Ty::Integer) {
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

fn specialize_type(ty: &Ty, names: &[String], arguments: &[Ty]) -> Ty {
    match ty {
        Ty::Param(name) => names
            .iter()
            .position(|generic| generic == name)
            .and_then(|index| arguments.get(index))
            .cloned()
            .unwrap_or_else(|| ty.clone()),
        Ty::List(inner) => Ty::List(Box::new(specialize_type(inner, names, arguments))),
        Ty::Array(inner, length) => {
            Ty::Array(Box::new(specialize_type(inner, names, arguments)), *length)
        }
        Ty::Map(key, value) => Ty::Map(
            Box::new(specialize_type(key, names, arguments)),
            Box::new(specialize_type(value, names, arguments)),
        ),
        Ty::Range(inner) => Ty::Range(Box::new(specialize_type(inner, names, arguments))),
        Ty::Ref { mutable, inner } => Ty::Ref {
            mutable: *mutable,
            inner: Box::new(specialize_type(inner, names, arguments)),
        },
        Ty::Named(id, args) => Ty::Named(
            *id,
            args.iter()
                .map(|arg| specialize_type(arg, names, arguments))
                .collect(),
        ),
        _ => ty.clone(),
    }
}

fn is_terminator(i: &Instruction) -> bool {
    matches!(
        i,
        Instruction::Jump { .. }
            | Instruction::JumpIf { .. }
            | Instruction::Return(_)
            | Instruction::Unreachable
    )
}

fn instruction_operands(i: &Instruction) -> Vec<&Operand> {
    match i {
        Instruction::Move { source, .. }
        | Instruction::GraphUpdate { value: source, .. }
        | Instruction::WriteLocal { value: source, .. }
        | Instruction::WriteGlobal { value: source, .. }
        | Instruction::Not { value: source, .. }
        | Instruction::Negate { value: source, .. }
        | Instruction::Deref {
            reference: source, ..
        } => vec![source],
        Instruction::Binary { left, right, .. } => vec![left, right],
        Instruction::Call { args, .. } | Instruction::CallBuiltin { args, .. } => {
            args.iter().collect()
        }
        Instruction::Construct { fields, .. } => fields.iter().map(|(_, value)| value).collect(),
        Instruction::Field { object, .. } => vec![object],
        Instruction::MakeList { elements, .. } => elements.iter().collect(),
        Instruction::MakeMap { entries, .. } => entries.iter().flat_map(|(k, v)| [k, v]).collect(),
        Instruction::Index { object, index, .. } => vec![object, index],
        Instruction::StoreThrough { reference, value } => vec![reference, value],
        Instruction::StorePlace { place, value } => {
            let mut operands = storage_place_operands(place);
            operands.push(value);
            operands
        }
        Instruction::ConstructVariant { args, .. } => args.iter().collect(),
        Instruction::MakeRange { start, end, .. } => vec![start, end],
        Instruction::IterHasNext { iterable, .. } | Instruction::IterCurrent { iterable, .. } => {
            vec![iterable]
        }
        Instruction::JumpIf { condition, .. } => vec![condition],
        Instruction::Return(Some(value)) => vec![value],
        _ => vec![],
    }
}

fn bytecode_pure_functions(module: &Module) -> HashSet<u32> {
    let mut pure: HashSet<u32> = module
        .functions
        .iter()
        .filter(|function| bytecode_function_has_no_direct_effects(function, module))
        .map(|function| function.id)
        .collect();
    loop {
        let impure: Vec<u32> = module
            .functions
            .iter()
            .filter(|function| pure.contains(&function.id))
            .filter(|function| {
                function.code.iter().any(|located| {
                    matches!(
                        located.instruction,
                        Instruction::Call { function: callee, .. }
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

fn bytecode_function_has_no_direct_effects(function: &Function, module: &Module) -> bool {
    if !function.generics.is_empty()
        || function
            .params
            .iter()
            .map(|parameter| &parameter.ty)
            .chain(function.locals.iter().map(|local| &local.ty))
            .chain(std::iter::once(&function.return_type))
            .chain(function.register_types.iter().filter_map(Option::as_ref))
            .any(|ty| bytecode_type_contains_reference(ty, &module.types, &mut HashSet::new()))
    {
        return false;
    }
    for located in &function.code {
        match &located.instruction {
            Instruction::WriteGlobal { .. }
            | Instruction::StoreThrough { .. }
            | Instruction::GraphRead { .. }
            | Instruction::GraphUpdate { .. }
            | Instruction::CallBuiltin { .. }
            | Instruction::BorrowPlace { .. }
            | Instruction::Deref { .. } => return false,
            Instruction::StorePlace { place, .. } if storage_place_local_root(place).is_none() => {
                return false
            }
            _ => {}
        }
        if instruction_operands(&located.instruction).iter().any(|operand| {
            matches!(operand, Operand::Global(index) if module.globals.get(*index as usize).is_some_and(|global| global.mutable))
        }) {
            return false;
        }
    }
    true
}

fn bytecode_type_contains_reference(
    ty: &Ty,
    types: &[ir::TypeDecl],
    seen: &mut HashSet<usize>,
) -> bool {
    match ty {
        Ty::Ref { .. } => true,
        Ty::List(inner) | Ty::Array(inner, _) | Ty::Range(inner) => {
            bytecode_type_contains_reference(inner, types, seen)
        }
        Ty::Map(key, value) => {
            bytecode_type_contains_reference(key, types, seen)
                || bytecode_type_contains_reference(value, types, seen)
        }
        Ty::Named(id, arguments) => {
            if arguments
                .iter()
                .any(|argument| bytecode_type_contains_reference(argument, types, seen))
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
                        bytecode_type_contains_reference(
                            &specialize_type(member, &definition.generics, arguments),
                            types,
                            seen,
                        )
                    })
                });
            seen.remove(id);
            found
        }
        _ => false,
    }
}

fn bytecode_graph_has_cycle(nodes: &HashMap<usize, &GraphNode>) -> bool {
    let mut colors = HashMap::<usize, u8>::new();
    for (&root, node) in nodes {
        if node.kind != ir::GraphCellKind::Derived || colors.get(&root) == Some(&2) {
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
            if let Some(frame) = stack.last_mut() {
                frame.1 += 1;
            }
            let dependency = node.dependencies[next];
            if !nodes
                .get(&dependency)
                .is_some_and(|dependency| dependency.kind == ir::GraphCellKind::Derived)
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

fn storage_place_operands(place: &StoragePlace) -> Vec<&Operand> {
    match place {
        StoragePlace::Deref(reference) => vec![reference],
        StoragePlace::Field { base, .. } => storage_place_operands(base),
        StoragePlace::Index { base, index } => {
            let mut operands = storage_place_operands(base);
            operands.push(index);
            operands
        }
        StoragePlace::Local(_) | StoragePlace::Parameter(_) | StoragePlace::Global(_) => vec![],
    }
}
fn storage_place_local_root(place: &StoragePlace) -> Option<u32> {
    match place {
        StoragePlace::Local(local) => Some(*local),
        StoragePlace::Field { base, .. } | StoragePlace::Index { base, .. } => {
            storage_place_local_root(base)
        }
        _ => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn verify_operand(
    op: &Operand,
    f: &Function,
    module: &Module,
    defs: &HashMap<u32, (u32, usize)>,
    dominators: &HashMap<u32, HashSet<u32>>,
    assigned: &HashSet<u32>,
    pc: usize,
    block: u32,
    span: Span,
    errors: &mut Vec<Diagnostic>,
) {
    let _ = operand_ty(op, module, Some(f), span, errors);
    match op {
        Operand::Register(register) => match defs.get(register) {
            None => errors.push(Diagnostic::typing(
                format!("register {register} is used but never defined"),
                span,
            )),
            Some((def_block, def_pc))
                if *def_pc >= pc
                    || (*def_block != block
                        && !dominators
                            .get(&block)
                            .is_some_and(|set| set.contains(def_block))) =>
            {
                errors.push(Diagnostic::typing(
                    format!("register {register} may be used before its definition"),
                    span,
                ))
            }
            _ => {}
        },
        Operand::Local(local) if !assigned.contains(local) => errors.push(Diagnostic::typing(
            format!("local {local} may be read before initialization"),
            span,
        )),
        _ => {}
    }
}

fn bc_destination(i: &Instruction) -> Option<u32> {
    match i {
        Instruction::LoadConstant { destination, .. }
        | Instruction::Move { destination, .. }
        | Instruction::ReadLocal { destination, .. }
        | Instruction::GraphRead { destination, .. }
        | Instruction::Binary { destination, .. }
        | Instruction::Not { destination, .. }
        | Instruction::Negate { destination, .. }
        | Instruction::Call { destination, .. }
        | Instruction::CallBuiltin { destination, .. }
        | Instruction::Construct { destination, .. }
        | Instruction::Field { destination, .. }
        | Instruction::MakeList { destination, .. }
        | Instruction::MakeMap { destination, .. }
        | Instruction::Index { destination, .. }
        | Instruction::BorrowPlace { destination, .. }
        | Instruction::Deref { destination, .. }
        | Instruction::ConstructVariant { destination, .. }
        | Instruction::MakeRange { destination, .. }
        | Instruction::IterHasNext { destination, .. }
        | Instruction::IterCurrent { destination, .. } => Some(*destination),
        _ => None,
    }
}
fn bc_reachable(entry: u32, edges: &HashMap<u32, Vec<u32>>) -> HashSet<u32> {
    let mut seen = HashSet::new();
    let mut todo = vec![entry];
    while let Some(n) = todo.pop() {
        if seen.insert(n) {
            todo.extend(edges.get(&n).into_iter().flatten().copied());
        }
    }
    seen
}
fn bc_dominators(
    entry: u32,
    reachable: &HashSet<u32>,
    edges: &HashMap<u32, Vec<u32>>,
) -> HashMap<u32, HashSet<u32>> {
    let mut dom = reachable
        .iter()
        .map(|n| {
            (
                *n,
                if *n == entry {
                    [*n].into_iter().collect()
                } else {
                    reachable.clone()
                },
            )
        })
        .collect::<HashMap<_, _>>();
    for _ in 0..=reachable.len() {
        let mut change = false;
        for n in reachable {
            if *n == entry {
                continue;
            }
            let preds = edges
                .iter()
                .filter(|(_, to)| to.contains(n))
                .map(|(from, _)| *from)
                .collect::<Vec<_>>();
            let mut next = reachable.clone();
            for p in preds {
                next = next.intersection(&dom[&p]).copied().collect();
            }
            next.insert(*n);
            if dom.get(n) != Some(&next) {
                dom.insert(*n, next);
                change = true;
            }
        }
        if !change {
            break;
        }
    }
    dom
}
fn match_pattern(
    expected: &Ty,
    actual: &Ty,
    generics: &[String],
    binds: &mut HashMap<String, Ty>,
) -> bool {
    match expected {
        Ty::Param(n) if generics.contains(n) => match binds.get(n) {
            Some(t) => t == actual,
            None => {
                binds.insert(n.clone(), actual.clone());
                true
            }
        },
        _ => expected == actual,
    }
}

fn valid_type(ty: &Ty, types: &[ir::TypeDecl], generics: &[String]) -> bool {
    match ty {
        Ty::Named(id, args) => {
            types.iter().any(|t| t.id == *id) && args.iter().all(|a| valid_type(a, types, generics))
        }
        Ty::List(a) | Ty::Array(a, _) | Ty::Range(a) | Ty::Ref { inner: a, .. } => {
            valid_type(a, types, generics)
        }
        Ty::Map(k, v) => valid_type(k, types, generics) && valid_type(v, types, generics),
        Ty::Param(n) => generics.contains(n),
        Ty::Var(_) | Ty::Error => false,
        _ => true,
    }
}
fn check_dest(dst: u32, f: &Function, span: Span, errors: &mut Vec<Diagnostic>) {
    if f.register_types
        .get(dst as usize)
        .and_then(Option::as_ref)
        .is_none()
    {
        errors.push(Diagnostic::typing(
            format!("register {dst} is not declared in `{}`", f.name),
            span,
        ));
    }
}
fn check_target(
    target: u32,
    pc: usize,
    f: &Function,
    boundaries: &HashSet<u32>,
    errors: &mut Vec<Diagnostic>,
    span: Span,
) {
    if target as usize >= f.code.len() || !boundaries.contains(&target) {
        errors.push(Diagnostic::typing(
            format!("jump at {pc} has invalid target {target}"),
            span,
        ));
    }
}
fn operand_ty(
    op: &Operand,
    m: &Module,
    f: Option<&Function>,
    span: Span,
    errors: &mut Vec<Diagnostic>,
) -> Option<Ty> {
    match op {
        Operand::Constant(i) => m.constants.get(*i as usize).map(const_ty).or_else(|| {
            errors.push(Diagnostic::typing(
                format!("constant index {i} is out of range"),
                span,
            ));
            None
        }),
        Operand::Register(i) => f
            .and_then(|f| f.register_types.get(*i as usize))
            .and_then(Clone::clone)
            .or_else(|| {
                errors.push(Diagnostic::typing(
                    format!("register {i} is out of range"),
                    span,
                ));
                None
            }),
        Operand::Local(i) => f
            .and_then(|f| f.locals.get(*i as usize))
            .map(|l| l.ty.clone())
            .or_else(|| {
                errors.push(Diagnostic::typing(
                    format!("local {i} is out of range"),
                    span,
                ));
                None
            }),
        Operand::Parameter(i) => f
            .and_then(|f| f.params.get(*i as usize))
            .map(|p| p.ty.clone())
            .or_else(|| {
                errors.push(Diagnostic::typing(
                    format!("parameter {i} is out of range"),
                    span,
                ));
                None
            }),
        Operand::Global(i) => m
            .globals
            .get(*i as usize)
            .map(|g| g.ty.clone())
            .or_else(|| {
                errors.push(Diagnostic::typing(
                    format!("global {i} is out of range"),
                    span,
                ));
                None
            }),
    }
}
fn const_ty(c: &Constant) -> Ty {
    match c {
        Constant::Unit => Ty::Unit,
        Constant::Boolean(_) => Ty::Boolean,
        Constant::Integer(_) => Ty::Integer,
        Constant::Float(_) => Ty::Float,
        Constant::Character(_) => Ty::Character,
        Constant::Text(_) => Ty::Text,
    }
}
impl fmt::Display for Module {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "bytecode {{")?;
        for fun in &self.functions {
            writeln!(f, "  fn {}#{} entry={} {{", fun.name, fun.id, fun.entry)?;
            for (pc, i) in fun.code.iter().enumerate() {
                writeln!(f, "    {pc:04}: {:?}", i.instruction)?;
            }
            writeln!(f, "  }}")?;
        }
        writeln!(f, "}}")
    }
}
