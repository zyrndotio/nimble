//! Safe, fuel-limited first Nimble bytecode virtual machine.
use crate::{
    bytecode::{
        self, Builtin, Constant, Function, Instruction, Module, Operand, Place, StoragePlace,
    },
    diagnostic::Span,
    ir::{BinOp, GraphCellKind},
};
use std::collections::{HashMap, VecDeque};

#[derive(Debug, Clone, PartialEq)]
pub enum Value {
    Unit,
    Boolean(bool),
    Integer(i64),
    Float(f64),
    Character(char),
    Text(String),
    Struct {
        type_id: usize,
        fields: Vec<(String, Value)>,
    },
    Enum {
        type_id: usize,
        variant: u32,
        payload: Vec<Value>,
    },
    List(Vec<Value>),
    Map(Vec<(Value, Value)>),
    Range {
        i64_start: i64,
        i64_end: i64,
    },
    Reference {
        frame_id: u64,
        place: Place,
    },
}
impl Value {
    fn type_name(&self) -> &'static str {
        match self {
            Self::Unit => "Unit",
            Self::Boolean(_) => "Boolean",
            Self::Integer(_) => "Integer",
            Self::Float(_) => "Float",
            Self::Character(_) => "Character",
            Self::Text(_) => "Text",
            Self::Struct { .. } => "struct",
            Self::Enum { .. } => "enum",
            Self::List(_) => "list",
            Self::Map(_) => "map",
            Self::Range { .. } => "range",
            Self::Reference { .. } => "reference",
        }
    }
    fn append_display(&self, output: &mut String, max_bytes: usize) -> Result<(), ()> {
        fn append(output: &mut String, value: &str, max_bytes: usize) -> Result<(), ()> {
            let new_len = output.len().checked_add(value.len()).ok_or(())?;
            if new_len > max_bytes {
                return Err(());
            }
            output.push_str(value);
            Ok(())
        }
        fn append_joined<'a>(
            output: &mut String,
            mut values: impl Iterator<Item = &'a Value>,
            separator: &str,
            max_bytes: usize,
        ) -> Result<(), ()> {
            if let Some(value) = values.next() {
                value.append_display(output, max_bytes)?;
                for value in values {
                    append(output, separator, max_bytes)?;
                    value.append_display(output, max_bytes)?;
                }
            }
            Ok(())
        }
        match self {
            Self::Unit => append(output, "()", max_bytes),
            Self::Boolean(v) => append(output, if *v { "true" } else { "false" }, max_bytes),
            Self::Integer(v) => append(output, &v.to_string(), max_bytes),
            Self::Float(v) => append(output, &v.to_string(), max_bytes),
            Self::Character(v) => append(output, &v.to_string(), max_bytes),
            Self::Text(v) => append(output, v, max_bytes),
            Self::Struct { type_id, fields } => {
                append(output, &format!("struct#{type_id} {{ "), max_bytes)?;
                for (index, (name, value)) in fields.iter().enumerate() {
                    if index > 0 {
                        append(output, ", ", max_bytes)?;
                    }
                    append(output, name, max_bytes)?;
                    append(output, ": ", max_bytes)?;
                    value.append_display(output, max_bytes)?;
                }
                append(output, " }", max_bytes)
            }
            Self::Enum {
                type_id,
                variant,
                payload,
            } => {
                append(output, &format!("enum#{type_id}::{variant}("), max_bytes)?;
                append_joined(output, payload.iter(), ", ", max_bytes)?;
                append(output, ")", max_bytes)
            }
            Self::List(values) => {
                append(output, "[", max_bytes)?;
                append_joined(output, values.iter(), ", ", max_bytes)?;
                append(output, "]", max_bytes)
            }
            Self::Map(entries) => {
                append(output, "{", max_bytes)?;
                for (index, (key, value)) in entries.iter().enumerate() {
                    if index > 0 {
                        append(output, ", ", max_bytes)?;
                    }
                    key.append_display(output, max_bytes)?;
                    append(output, ": ", max_bytes)?;
                    value.append_display(output, max_bytes)?;
                }
                append(output, "}", max_bytes)
            }
            Self::Range { i64_start, i64_end } => {
                append(output, &format!("{i64_start}..{i64_end}"), max_bytes)
            }
            Self::Reference { .. } => append(output, "<reference>", max_bytes),
        }
    }
}

fn assign_projected(
    root: &mut Value,
    projections: &[Projection],
    replacement: Value,
    span: Option<Span>,
) -> Result<(), RuntimeError> {
    let Some((first, rest)) = projections.split_first() else {
        *root = replacement;
        return Ok(());
    };
    match first {
        Projection::Field(name) => {
            let Value::Struct { fields, .. } = root else {
                return Err(RuntimeError {
                    message: "field assignment target is not a struct".into(),
                    span,
                });
            };
            let (_, field) = fields
                .iter_mut()
                .find(|(field, _)| field == name)
                .ok_or_else(|| RuntimeError {
                    message: format!("struct has no field `{name}`"),
                    span,
                })?;
            assign_projected(field, rest, replacement, span)
        }
        Projection::Index(index) => {
            let Value::List(items) = root else {
                return Err(RuntimeError {
                    message: "indexed assignment target is not a list or array".into(),
                    span,
                });
            };
            let item = items.get_mut(*index).ok_or_else(|| RuntimeError {
                message: "list index out of bounds".into(),
                span,
            })?;
            assign_projected(item, rest, replacement, span)
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Config {
    pub fuel: u64,
    pub max_call_depth: usize,
    /// Maximum UTF-8 bytes accumulated by `console.write` during VM execution.
    pub max_output_bytes: usize,
    /// Maximum live register, local, and parameter slots across active frames.
    pub max_total_frame_slots: usize,
}
impl Default for Config {
    fn default() -> Self {
        Self {
            fuel: 1_000_000,
            max_call_depth: 1024,
            max_output_bytes: 1_048_576,
            max_total_frame_slots: 1_048_576,
        }
    }
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeError {
    pub message: String,
    pub span: Option<Span>,
}
impl std::fmt::Display for RuntimeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "runtime error: {}", self.message)
    }
}
impl std::error::Error for RuntimeError {}
struct Frame {
    function: u32,
    pc: usize,
    registers: Vec<Option<Value>>,
    locals: Vec<Option<Value>>,
    params: Vec<Value>,
    id: u64,
    return_destination: Option<u32>,
    slot_count: usize,
}
#[derive(Debug)]
enum StorageRoot {
    FrameLocal { frame_id: u64, local: u32 },
    FrameParameter { frame_id: u64, parameter: u32 },
    Global(u32),
}
#[derive(Debug)]
enum Projection {
    Field(String),
    Index(usize),
}
pub struct Vm<'m> {
    module: &'m Module,
    config: Config,
    fuel: u64,
    globals: Vec<Value>,
    graph_values: Vec<Option<Value>>,
    graph_dependents: Vec<Vec<usize>>,
    graph_stack: Vec<usize>,
    output: String,
    function_indices: HashMap<u32, usize>,
    next_frame_id: u64,
    active_frame_slots: usize,
}
impl<'m> Vm<'m> {
    pub fn new(module: &'m Module, config: Config) -> Result<Self, RuntimeError> {
        let errors = bytecode::validate(module);
        if let Some(error) = errors.first() {
            return Err(RuntimeError {
                message: format!("invalid bytecode: {}", error.message),
                span: Some(error.span),
            });
        }
        let function_indices = module
            .functions
            .iter()
            .enumerate()
            .map(|(i, f)| (f.id, i))
            .collect();
        let mut vm = Self {
            module,
            config,
            fuel: config.fuel,
            globals: vec![Value::Unit; module.globals.len()],
            graph_values: vec![None; module.graph_nodes.len()],
            graph_dependents: vec![Vec::new(); module.graph_nodes.len()],
            graph_stack: Vec::new(),
            output: String::new(),
            function_indices,
            next_frame_id: 1,
            active_frame_slots: 0,
        };
        vm.initialize_globals()?;
        vm.initialize_graph()?;
        Ok(vm)
    }
    pub fn output(&self) -> &str {
        &self.output
    }
    pub fn run_main(&mut self) -> Result<Value, RuntimeError> {
        let Some(function) = self.module.functions.iter().find(|f| f.name == "main") else {
            return Err(RuntimeError {
                message: "module has no `main` function".into(),
                span: None,
            });
        };
        if !function.params.is_empty() {
            return Err(RuntimeError {
                message: "`main` must not take parameters".into(),
                span: Some(function.span),
            });
        }
        self.execute(function.id, vec![])
    }
    fn initialize_globals(&mut self) -> Result<(), RuntimeError> {
        let mut ready = vec![false; self.globals.len()];
        for _ in 0..=self.globals.len() {
            let mut progress = false;
            for (i, g) in self.module.globals.iter().enumerate() {
                if ready[i] {
                    continue;
                }
                if let Some(Operand::Constant(c)) = &g.initializer {
                    self.globals[i] = self.constant(*c, g.span)?;
                    ready[i] = true;
                    progress = true;
                } else if let Some(Operand::Global(id)) = &g.initializer {
                    if ready.get(*id as usize).copied().unwrap_or(false) {
                        self.globals[i] = self.globals[*id as usize].clone();
                        ready[i] = true;
                        progress = true;
                    }
                } else if g.initializer.is_none() {
                    ready[i] = true;
                    progress = true;
                }
            }
            if ready.iter().all(|x| *x) {
                return Ok(());
            }
            if !progress {
                break;
            }
        }
        Err(RuntimeError {
            message: "global initializers contain an invalid reference or cycle".into(),
            span: self.module.globals.iter().find(|_| true).map(|g| g.span),
        })
    }
    fn initialize_graph(&mut self) -> Result<(), RuntimeError> {
        for node in &self.module.graph_nodes {
            if node.kind == GraphCellKind::State {
                let value = node
                    .initializer
                    .as_ref()
                    .map(constant_value)
                    .ok_or_else(|| {
                        self.error("state graph node has no initializer", Some(node.span))
                    })?;
                let Some(slot) = self.graph_values.get_mut(node.id) else {
                    return Err(RuntimeError {
                        message: "state graph node ID is out of range".into(),
                        span: Some(node.span),
                    });
                };
                *slot = Some(value);
            }
            for dependency in &node.dependencies {
                let Some(dependents) = self.graph_dependents.get_mut(*dependency) else {
                    return Err(RuntimeError {
                        message: "graph dependency ID is out of range".into(),
                        span: Some(node.span),
                    });
                };
                dependents.push(node.id);
            }
        }
        for dependents in &mut self.graph_dependents {
            dependents.sort_unstable();
        }
        Ok(())
    }
    fn read_graph(&mut self, node_id: usize, span: Option<Span>) -> Result<Value, RuntimeError> {
        if let Some(value) = self.graph_values.get(node_id).and_then(Clone::clone) {
            return Ok(value);
        }
        let node = self
            .module
            .graph_nodes
            .get(node_id)
            .ok_or_else(|| self.error(format!("unknown graph node {node_id}"), span))?;
        if node.id != node_id {
            return Err(self.error("graph node ID does not match its slot", span));
        }
        let compute = node
            .compute
            .ok_or_else(|| self.error("state graph node has no initialized value", span))?;
        if let Some(cycle_start) = self
            .graph_stack
            .iter()
            .position(|active| *active == node_id)
        {
            let mut path: Vec<String> = self.graph_stack[cycle_start..]
                .iter()
                .map(|id| {
                    self.module
                        .graph_nodes
                        .get(*id)
                        .map(|node| node.name.clone())
                        .unwrap_or_else(|| format!("#{id}"))
                })
                .collect();
            path.push(node.name.clone());
            return Err(self.error(
                format!("derived graph cycle detected: {}", path.join(" -> ")),
                span,
            ));
        }
        self.graph_stack.push(node_id);
        let result = self.execute(compute, Vec::new());
        self.graph_stack.pop();
        let value = result?;
        let Some(slot) = self.graph_values.get_mut(node_id) else {
            return Err(self.error("graph node cache slot is out of range", span));
        };
        *slot = Some(value.clone());
        Ok(value)
    }
    fn update_graph(
        &mut self,
        node_id: usize,
        value: Value,
        span: Option<Span>,
    ) -> Result<(), RuntimeError> {
        let node = self
            .module
            .graph_nodes
            .get(node_id)
            .ok_or_else(|| self.error(format!("unknown graph node {node_id}"), span))?;
        if node.kind != GraphCellKind::State {
            return Err(self.error("graph update target is not a state node", span));
        }

        // Compute the full invalidation set before mutating graph state. If traversal
        // runs out of fuel, the source value and all cached values remain unchanged.
        let mut queue: VecDeque<usize> = self.graph_dependents[node_id].iter().copied().collect();
        let mut visited = vec![false; self.graph_values.len()];
        visited[node_id] = true;
        let mut invalidated = Vec::new();
        while let Some(dependent) = queue.pop_front() {
            if self.fuel == 0 {
                return Err(self.error("execution fuel exhausted during graph invalidation", span));
            }
            self.fuel -= 1;
            let Some(was_visited) = visited.get(dependent).copied() else {
                return Err(self.error("graph dependent ID is out of range", span));
            };
            if was_visited {
                continue;
            }
            visited[dependent] = true;
            let dependent_node = self
                .module
                .graph_nodes
                .get(dependent)
                .ok_or_else(|| self.error("graph dependent ID is out of range", span))?;
            if dependent_node.kind == GraphCellKind::Derived {
                invalidated.push(dependent);
                queue.extend(self.graph_dependents[dependent].iter().copied());
            }
        }
        let Some(source) = self.graph_values.get_mut(node_id) else {
            return Err(self.error("graph source slot is out of range", span));
        };
        *source = Some(value);
        for dependent in invalidated {
            self.graph_values[dependent] = None;
        }
        Ok(())
    }
    fn execute(&mut self, function_id: u32, args: Vec<Value>) -> Result<Value, RuntimeError> {
        let starting_slots = self.active_frame_slots;
        let result = self.execute_inner(function_id, args);
        self.active_frame_slots = starting_slots;
        result
    }
    fn execute_inner(&mut self, function_id: u32, args: Vec<Value>) -> Result<Value, RuntimeError> {
        let function = self.function(function_id, None)?.clone();
        let frame_slots = self.function_slot_count(&function)?;
        self.reserve_frame_slots(frame_slots, Some(function.span))?;
        let first_frame = self.new_frame(&function, args, None, None)?;
        let mut frames = vec![first_frame];
        loop {
            if frames.len() > self.config.max_call_depth {
                return Err(self.error("call depth limit exceeded", self.current_span(&frames)));
            }
            if self.fuel == 0 {
                return Err(self.error("execution fuel exhausted", self.current_span(&frames)));
            }
            self.fuel -= 1;
            let frame_index = frames.len() - 1;
            let (fid, pc) = {
                let frame = &frames[frame_index];
                (frame.function, frame.pc)
            };
            let function = self.function(fid, None)?.clone();
            let located = function.code.get(pc).cloned().ok_or_else(|| {
                self.error(
                    "instruction pointer is outside the function",
                    Some(function.span),
                )
            })?;
            frames[frame_index].pc += 1;
            let ins = located.instruction;
            let span = Some(located.span);
            match ins {
                Instruction::LoadConstant {
                    destination,
                    constant,
                } => {
                    let value = self.constant(constant, located.span)?;
                    self.set_register(&mut frames[frame_index], destination, value, span)?;
                }
                Instruction::Move {
                    destination,
                    source,
                } => {
                    let value = self.read(&source, &frames[frame_index], span)?;
                    self.set_register(&mut frames[frame_index], destination, value, span)?;
                }
                Instruction::ReadLocal { destination, local } => {
                    let value = frames[frame_index]
                        .locals
                        .get(local as usize)
                        .and_then(Clone::clone)
                        .ok_or_else(|| self.error("read of uninitialized local", span))?;
                    self.set_register(&mut frames[frame_index], destination, value, span)?;
                }
                Instruction::GraphRead {
                    destination,
                    node_id,
                } => {
                    let value = self.read_graph(node_id, span)?;
                    self.set_register(&mut frames[frame_index], destination, value, span)?;
                }
                Instruction::GraphUpdate { node_id, value } => {
                    let value = self.read(&value, &frames[frame_index], span)?;
                    self.update_graph(node_id, value, span)?;
                }
                Instruction::WriteLocal { local, value } => {
                    let value = self.read(&value, &frames[frame_index], span)?;
                    let slot = frames[frame_index]
                        .locals
                        .get_mut(local as usize)
                        .ok_or_else(|| self.error("local index out of range", span))?;
                    *slot = Some(value);
                }
                Instruction::WriteGlobal { global, value } => {
                    let value = self.read(&value, &frames[frame_index], span)?;
                    if global as usize >= self.globals.len() {
                        return Err(self.error("global index out of range", span));
                    }
                    self.globals[global as usize] = value;
                }
                Instruction::StoreThrough { reference, value } => {
                    let reference = self.read(&reference, &frames[frame_index], span)?;
                    let value = self.read(&value, &frames[frame_index], span)?;
                    self.write_reference(reference, value, &mut frames, span)?;
                }
                Instruction::StorePlace { place, value } => {
                    let value = self.read(&value, &frames[frame_index], span)?;
                    let (root, projections) =
                        self.resolve_storage_place(&place, &frames[frame_index], &frames, span)?;
                    match root {
                        StorageRoot::Global(global) => {
                            if global as usize >= self.globals.len() {
                                return Err(self.error("global index out of range", span));
                            }
                            let slot = &mut self.globals[global as usize];
                            assign_projected(slot, &projections, value, span)?;
                        }
                        StorageRoot::FrameLocal { frame_id, local } => {
                            let owner = frames
                                .iter_mut()
                                .find(|frame| frame.id == frame_id)
                                .ok_or_else(|| {
                                    self.error("assignment reference outlived its frame", span)
                                })?;
                            let slot = owner.locals.get_mut(local as usize).ok_or_else(|| {
                                self.error("assignment local index is invalid", span)
                            })?;
                            let root = slot.as_mut().ok_or_else(|| {
                                self.error("assignment target is uninitialized", span)
                            })?;
                            assign_projected(root, &projections, value, span)?;
                        }
                        StorageRoot::FrameParameter {
                            frame_id,
                            parameter,
                        } => {
                            let owner = frames
                                .iter_mut()
                                .find(|frame| frame.id == frame_id)
                                .ok_or_else(|| {
                                    self.error("assignment reference outlived its frame", span)
                                })?;
                            let root =
                                owner.params.get_mut(parameter as usize).ok_or_else(|| {
                                    self.error("assignment parameter index is invalid", span)
                                })?;
                            assign_projected(root, &projections, value, span)?;
                        }
                    }
                }
                Instruction::Binary {
                    destination,
                    op,
                    left,
                    right,
                } => {
                    let l = self.read(&left, &frames[frame_index], span)?;
                    let r = self.read(&right, &frames[frame_index], span)?;
                    let value = binary(op, l, r, span)?;
                    self.set_register(&mut frames[frame_index], destination, value, span)?;
                }
                Instruction::Not { destination, value } => {
                    let Value::Boolean(value) = self.read(&value, &frames[frame_index], span)?
                    else {
                        return Err(self.error("logical not expected Boolean", span));
                    };
                    self.set_register(
                        &mut frames[frame_index],
                        destination,
                        Value::Boolean(!value),
                        span,
                    )?;
                }
                Instruction::Negate { destination, value } => {
                    let value = self.read(&value, &frames[frame_index], span)?;
                    let result = match value {
                        Value::Integer(n) => Value::Integer(
                            n.checked_neg()
                                .ok_or_else(|| self.error("integer negation overflow", span))?,
                        ),
                        Value::Float(n) => Value::Float(-n),
                        other => {
                            return Err(
                                self.error(format!("cannot negate {}", other.type_name()), span)
                            )
                        }
                    };
                    self.set_register(&mut frames[frame_index], destination, result, span)?;
                }
                Instruction::Call {
                    destination,
                    function,
                    args,
                } => {
                    let callee = self.function(function, span)?.clone();
                    if frames.len() >= self.config.max_call_depth {
                        return Err(self.error("call depth limit exceeded", span));
                    }
                    let callee_slots = self.function_slot_count(&callee)?;
                    self.reserve_frame_slots(callee_slots, span)?;
                    let args = args
                        .iter()
                        .map(|a| self.read(a, &frames[frame_index], span))
                        .collect::<Result<Vec<_>, _>>()?;
                    let frame = self.new_frame(
                        &callee,
                        args,
                        Some(destination),
                        Some(frames[frame_index].id),
                    )?;
                    frames.push(frame);
                }
                Instruction::CallBuiltin {
                    destination,
                    builtin,
                    args,
                } => {
                    let values = args
                        .iter()
                        .map(|a| self.read(a, &frames[frame_index], span))
                        .collect::<Result<Vec<_>, _>>()?;
                    let result = match builtin {
                        Builtin::ConsoleWrite => {
                            if values.len() != 1 {
                                return Err(self.error("console.write expects one argument", span));
                            }
                            let start = self.output.len();
                            if values[0]
                                .append_display(&mut self.output, self.config.max_output_bytes)
                                .is_err()
                            {
                                self.output.truncate(start);
                                return Err(self.error(
                                    format!(
                                        "console output byte limit exceeded ({} bytes)",
                                        self.config.max_output_bytes
                                    ),
                                    span,
                                ));
                            }
                            Value::Unit
                        }
                    };
                    self.set_register(&mut frames[frame_index], destination, result, span)?;
                }
                Instruction::Construct {
                    destination,
                    type_id,
                    fields,
                } => {
                    let fields = fields
                        .iter()
                        .map(|(n, o)| Ok((n.clone(), self.read(o, &frames[frame_index], span)?)))
                        .collect::<Result<Vec<_>, RuntimeError>>()?;
                    self.set_register(
                        &mut frames[frame_index],
                        destination,
                        Value::Struct { type_id, fields },
                        span,
                    )?;
                }
                Instruction::Field {
                    destination,
                    object,
                    name,
                } => {
                    let mut object = self.read(&object, &frames[frame_index], span)?;
                    while let Value::Reference { .. } = object {
                        object = self.read_reference(object, &frames, span)?;
                    }
                    let Value::Struct { fields, .. } = object else {
                        return Err(self.error("field access expected a struct", span));
                    };
                    let value = fields
                        .into_iter()
                        .find(|(n, _)| n == &name)
                        .map(|(_, v)| v)
                        .ok_or_else(|| {
                            self.error(format!("missing struct field `{name}`"), span)
                        })?;
                    self.set_register(&mut frames[frame_index], destination, value, span)?;
                }
                Instruction::MakeList {
                    destination,
                    elements,
                } => {
                    let values = elements
                        .iter()
                        .map(|e| self.read(e, &frames[frame_index], span))
                        .collect::<Result<Vec<_>, _>>()?;
                    self.set_register(
                        &mut frames[frame_index],
                        destination,
                        Value::List(values),
                        span,
                    )?;
                }
                Instruction::MakeMap {
                    destination,
                    entries,
                } => {
                    let values = entries
                        .iter()
                        .map(|(k, v)| {
                            Ok((
                                self.read(k, &frames[frame_index], span)?,
                                self.read(v, &frames[frame_index], span)?,
                            ))
                        })
                        .collect::<Result<Vec<_>, RuntimeError>>()?;
                    self.set_register(
                        &mut frames[frame_index],
                        destination,
                        Value::Map(values),
                        span,
                    )?;
                }
                Instruction::Index {
                    destination,
                    object,
                    index,
                } => {
                    let object = self.read(&object, &frames[frame_index], span)?;
                    let index = self.read(&index, &frames[frame_index], span)?;
                    let value = match object {
                        Value::List(items) => {
                            let Value::Integer(i) = index else {
                                return Err(self.error("list index must be Integer", span));
                            };
                            if i < 0 {
                                return Err(self.error("list index is negative", span));
                            }
                            items
                                .get(i as usize)
                                .cloned()
                                .ok_or_else(|| self.error("list index out of bounds", span))?
                        }
                        Value::Map(entries) => entries
                            .into_iter()
                            .find(|(k, _)| *k == index)
                            .map(|(_, v)| v)
                            .ok_or_else(|| self.error("map key not found", span))?,
                        _ => return Err(self.error("indexing expected a list or map", span)),
                    };
                    self.set_register(&mut frames[frame_index], destination, value, span)?;
                }
                Instruction::BorrowPlace {
                    destination, place, ..
                } => {
                    let value = Value::Reference {
                        frame_id: frames[frame_index].id,
                        place,
                    };
                    self.set_register(&mut frames[frame_index], destination, value, span)?;
                }
                Instruction::Deref {
                    destination,
                    reference,
                } => {
                    let reference = self.read(&reference, &frames[frame_index], span)?;
                    let value = self.read_reference(reference, &frames, span)?;
                    self.set_register(&mut frames[frame_index], destination, value, span)?;
                }
                Instruction::ConstructVariant {
                    destination,
                    type_id,
                    variant,
                    args,
                } => {
                    let payload = args
                        .iter()
                        .map(|a| self.read(a, &frames[frame_index], span))
                        .collect::<Result<Vec<_>, _>>()?;
                    self.set_register(
                        &mut frames[frame_index],
                        destination,
                        Value::Enum {
                            type_id,
                            variant,
                            payload,
                        },
                        span,
                    )?;
                }
                Instruction::MakeRange {
                    destination,
                    start,
                    end,
                } => {
                    let (Value::Integer(start), Value::Integer(end)) = (
                        self.read(&start, &frames[frame_index], span)?,
                        self.read(&end, &frames[frame_index], span)?,
                    ) else {
                        return Err(self.error("range bounds must be Integer", span));
                    };
                    self.set_register(
                        &mut frames[frame_index],
                        destination,
                        Value::Range {
                            i64_start: start,
                            i64_end: end,
                        },
                        span,
                    )?;
                }
                Instruction::IterHasNext {
                    destination,
                    iterable,
                    cursor,
                } => {
                    let iterable = self.read(&iterable, &frames[frame_index], span)?;
                    let index = self.local_integer(&frames[frame_index], cursor, span)?;
                    let has = match iterable {
                        Value::Range { i64_start, i64_end } => {
                            (i64_start as i128 + index as i128) < i64_end as i128
                        }
                        Value::List(v) => index >= 0 && (index as usize) < v.len(),
                        _ => return Err(self.error("iterator source is not a range or list", span)),
                    };
                    self.set_register(
                        &mut frames[frame_index],
                        destination,
                        Value::Boolean(has),
                        span,
                    )?;
                }
                Instruction::IterCurrent {
                    destination,
                    iterable,
                    cursor,
                } => {
                    let iterable = self.read(&iterable, &frames[frame_index], span)?;
                    let index = self.local_integer(&frames[frame_index], cursor, span)?;
                    let value = match iterable {
                        Value::Range { i64_start, .. } => {
                            let n = i64_start as i128 + index as i128;
                            i64::try_from(n)
                                .map(Value::Integer)
                                .map_err(|_| self.error("range iteration overflow", span))?
                        }
                        Value::List(v) => {
                            if index < 0 {
                                return Err(self.error("negative iterator position", span));
                            }
                            v.get(index as usize).cloned().ok_or_else(|| {
                                self.error("iterator position out of bounds", span)
                            })?
                        }
                        _ => return Err(self.error("iterator source is not a range or list", span)),
                    };
                    self.set_register(&mut frames[frame_index], destination, value, span)?;
                }
                Instruction::IterAdvance { cursor } => {
                    let value = self
                        .local_integer(&frames[frame_index], cursor, span)?
                        .checked_add(1)
                        .ok_or_else(|| self.error("iterator position overflow", span))?;
                    frames[frame_index].locals[cursor as usize] = Some(Value::Integer(value));
                }
                Instruction::Jump { target } => frames[frame_index].pc = target as usize,
                Instruction::JumpIf {
                    condition,
                    then_target,
                    else_target,
                } => {
                    let Value::Boolean(condition) =
                        self.read(&condition, &frames[frame_index], span)?
                    else {
                        return Err(self.error("conditional jump expected Boolean", span));
                    };
                    frames[frame_index].pc =
                        if condition { then_target } else { else_target } as usize;
                }
                Instruction::Return(value) => {
                    let result = if let Some(value) = value {
                        self.read(&value, &frames[frame_index], span)?
                    } else {
                        Value::Unit
                    };
                    let frame = frames.pop().expect("active frame exists");
                    self.active_frame_slots = self
                        .active_frame_slots
                        .checked_sub(frame.slot_count)
                        .expect("active frame slot accounting remains balanced");
                    if let Some(parent) = frames.last_mut() {
                        if let Some(dst) = frame.return_destination {
                            self.set_register(parent, dst, result, span)?;
                        } else {
                            return Err(self.error("callee frame has no return destination", span));
                        }
                    } else {
                        return Ok(result);
                    }
                }
                Instruction::Unreachable => {
                    return Err(self.error(
                        "execution reached an unreachable bytecode instruction",
                        span,
                    ))
                }
            }
        }
    }
    fn function(&self, id: u32, span: Option<Span>) -> Result<&Function, RuntimeError> {
        self.function_indices
            .get(&id)
            .and_then(|i| self.module.functions.get(*i))
            .ok_or_else(|| self.error(format!("unknown function id {id}"), span))
    }
    fn function_slot_count(&self, function: &Function) -> Result<usize, RuntimeError> {
        function
            .register_types
            .len()
            .checked_add(function.locals.len())
            .and_then(|slots| slots.checked_add(function.params.len()))
            .ok_or_else(|| self.error("function frame slot count overflow", Some(function.span)))
    }
    fn reserve_frame_slots(
        &mut self,
        additional: usize,
        span: Option<Span>,
    ) -> Result<(), RuntimeError> {
        let total = self
            .active_frame_slots
            .checked_add(additional)
            .filter(|total| *total <= self.config.max_total_frame_slots)
            .ok_or_else(|| {
                self.error(
                    format!(
                        "total active frame slot limit exceeded ({} slots)",
                        self.config.max_total_frame_slots
                    ),
                    span,
                )
            })?;
        self.active_frame_slots = total;
        Ok(())
    }
    fn new_frame(
        &mut self,
        function: &Function,
        args: Vec<Value>,
        return_destination: Option<u32>,
        _parent: Option<u64>,
    ) -> Result<Frame, RuntimeError> {
        let slot_count = self.function_slot_count(function)?;
        if slot_count > self.config.max_total_frame_slots {
            return Err(self.error(
                format!(
                    "total active frame slot limit exceeded ({} slots)",
                    self.config.max_total_frame_slots
                ),
                Some(function.span),
            ));
        }
        if args.len() != function.params.len() {
            return Err(self.error(
                format!(
                    "function `{}` expects {} arguments, received {}",
                    function.name,
                    function.params.len(),
                    args.len()
                ),
                Some(function.span),
            ));
        }
        let id = self.next_frame_id;
        self.next_frame_id = self.next_frame_id.wrapping_add(1);
        Ok(Frame {
            function: function.id,
            pc: function.entry as usize,
            registers: vec![None; function.register_types.len()],
            locals: vec![None; function.locals.len()],
            params: args,
            id,
            return_destination,
            slot_count,
        })
    }
    fn set_register(
        &self,
        frame: &mut Frame,
        dst: u32,
        value: Value,
        span: Option<Span>,
    ) -> Result<(), RuntimeError> {
        let slot = frame
            .registers
            .get_mut(dst as usize)
            .ok_or_else(|| self.error("register index out of range", span))?;
        *slot = Some(value);
        Ok(())
    }
    fn read(
        &self,
        operand: &Operand,
        frame: &Frame,
        span: Option<Span>,
    ) -> Result<Value, RuntimeError> {
        match operand {
            Operand::Constant(i) => self.constant(*i, span.unwrap_or(Span::new(0, 0))),
            Operand::Register(i) => frame
                .registers
                .get(*i as usize)
                .and_then(Clone::clone)
                .ok_or_else(|| self.error(format!("register {i} is uninitialized"), span)),
            Operand::Local(i) => frame
                .locals
                .get(*i as usize)
                .and_then(Clone::clone)
                .ok_or_else(|| self.error(format!("local {i} is uninitialized"), span)),
            Operand::Parameter(i) => frame
                .params
                .get(*i as usize)
                .cloned()
                .ok_or_else(|| self.error(format!("parameter {i} is missing"), span)),
            Operand::Global(i) => self
                .globals
                .get(*i as usize)
                .cloned()
                .ok_or_else(|| self.error(format!("global {i} is missing"), span)),
        }
    }
    fn constant(&self, i: u32, span: Span) -> Result<Value, RuntimeError> {
        match self
            .module
            .constants
            .get(i as usize)
            .ok_or_else(|| self.error(format!("constant {i} is missing"), Some(span)))?
        {
            Constant::Unit => Ok(Value::Unit),
            Constant::Boolean(v) => Ok(Value::Boolean(*v)),
            Constant::Integer(v) => Ok(Value::Integer(*v)),
            Constant::Float(v) => Ok(Value::Float(*v)),
            Constant::Character(v) => Ok(Value::Character(*v)),
            Constant::Text(v) => Ok(Value::Text(v.clone())),
        }
    }
    fn read_reference(
        &self,
        value: Value,
        frames: &[Frame],
        span: Option<Span>,
    ) -> Result<Value, RuntimeError> {
        let Value::Reference { frame_id, place } = value else {
            return Err(self.error("dereference operand is not a reference", span));
        };
        let owner = frames
            .iter()
            .find(|f| f.id == frame_id)
            .ok_or_else(|| self.error("reference outlived its call frame", span))?;
        match place {
            Place::Local(i) => owner
                .locals
                .get(i as usize)
                .and_then(Clone::clone)
                .ok_or_else(|| self.error("reference points to an uninitialized local", span)),
            Place::Parameter(i) => owner
                .params
                .get(i as usize)
                .cloned()
                .ok_or_else(|| self.error("reference points to a missing parameter", span)),
        }
    }
    fn write_reference(
        &self,
        reference: Value,
        value: Value,
        frames: &mut [Frame],
        span: Option<Span>,
    ) -> Result<(), RuntimeError> {
        let Value::Reference { frame_id, place } = reference else {
            return Err(self.error("store target is not a reference", span));
        };
        let owner = frames
            .iter_mut()
            .find(|f| f.id == frame_id)
            .ok_or_else(|| self.error("reference outlived its call frame", span))?;
        match place {
            Place::Local(i) => {
                let slot = owner
                    .locals
                    .get_mut(i as usize)
                    .ok_or_else(|| self.error("reference local index is invalid", span))?;
                *slot = Some(value);
                Ok(())
            }
            Place::Parameter(i) => {
                let slot = owner
                    .params
                    .get_mut(i as usize)
                    .ok_or_else(|| self.error("reference parameter index is invalid", span))?;
                *slot = value;
                Ok(())
            }
        }
    }
    fn resolve_storage_place(
        &self,
        place: &StoragePlace,
        current: &Frame,
        frames: &[Frame],
        span: Option<Span>,
    ) -> Result<(StorageRoot, Vec<Projection>), RuntimeError> {
        fn walk(
            vm: &Vm<'_>,
            place: &StoragePlace,
            current: &Frame,
            frames: &[Frame],
            projections: &mut Vec<Projection>,
            span: Option<Span>,
        ) -> Result<StorageRoot, RuntimeError> {
            match place {
                StoragePlace::Local(local) => Ok(StorageRoot::FrameLocal {
                    frame_id: current.id,
                    local: *local,
                }),
                StoragePlace::Parameter(parameter) => Ok(StorageRoot::FrameParameter {
                    frame_id: current.id,
                    parameter: *parameter,
                }),
                StoragePlace::Global(global) => Ok(StorageRoot::Global(*global)),
                StoragePlace::Deref(reference) => {
                    let value = vm.read(reference, current, span)?;
                    let Value::Reference { frame_id, place } = value else {
                        return Err(vm.error("assignment target is not a reference", span));
                    };
                    if !frames.iter().any(|frame| frame.id == frame_id) {
                        return Err(vm.error("assignment reference outlived its call frame", span));
                    }
                    Ok(match place {
                        Place::Local(local) => StorageRoot::FrameLocal { frame_id, local },
                        Place::Parameter(parameter) => StorageRoot::FrameParameter {
                            frame_id,
                            parameter,
                        },
                    })
                }
                StoragePlace::Field { base, name } => {
                    let root = walk(vm, base, current, frames, projections, span)?;
                    projections.push(Projection::Field(name.clone()));
                    Ok(root)
                }
                StoragePlace::Index { base, index } => {
                    let root = walk(vm, base, current, frames, projections, span)?;
                    let index = vm.read(index, current, span)?;
                    let Value::Integer(index) = index else {
                        return Err(
                            vm.error("list or array assignment index must be Integer", span)
                        );
                    };
                    let index = usize::try_from(index)
                        .map_err(|_| vm.error("list index is negative or too large", span))?;
                    projections.push(Projection::Index(index));
                    Ok(root)
                }
            }
        }

        let mut projections = Vec::new();
        let root = walk(self, place, current, frames, &mut projections, span)?;
        Ok((root, projections))
    }
    fn local_integer(
        &self,
        frame: &Frame,
        id: u32,
        span: Option<Span>,
    ) -> Result<i64, RuntimeError> {
        match frame.locals.get(id as usize).and_then(Clone::clone) {
            Some(Value::Integer(v)) => Ok(v),
            _ => Err(self.error("iterator cursor is not an initialized Integer", span)),
        }
    }
    fn current_span(&self, frames: &[Frame]) -> Option<Span> {
        let f = frames.last()?;
        self.function_indices
            .get(&f.function)
            .and_then(|i| self.module.functions.get(*i))
            .and_then(|fun| fun.code.get(f.pc))
            .map(|i| i.span)
    }
    fn error(&self, message: impl Into<String>, span: Option<Span>) -> RuntimeError {
        RuntimeError {
            message: message.into(),
            span,
        }
    }
}
fn constant_value(constant: &Constant) -> Value {
    match constant {
        Constant::Unit => Value::Unit,
        Constant::Boolean(value) => Value::Boolean(*value),
        Constant::Integer(value) => Value::Integer(*value),
        Constant::Float(value) => Value::Float(*value),
        Constant::Character(value) => Value::Character(*value),
        Constant::Text(value) => Value::Text(value.clone()),
    }
}
fn binary(op: BinOp, left: Value, right: Value, span: Option<Span>) -> Result<Value, RuntimeError> {
    let err = |msg: &str| RuntimeError {
        message: msg.into(),
        span,
    };
    use BinOp::*;
    let result = match op {
        Add => match (left, right) {
            (Value::Integer(a), Value::Integer(b)) => Value::Integer(
                a.checked_add(b)
                    .ok_or_else(|| err("integer addition overflow"))?,
            ),
            (Value::Float(a), Value::Float(b)) => Value::Float(a + b),
            _ => return Err(err("addition operands have incompatible runtime types")),
        },
        Sub => match (left, right) {
            (Value::Integer(a), Value::Integer(b)) => Value::Integer(
                a.checked_sub(b)
                    .ok_or_else(|| err("integer subtraction overflow"))?,
            ),
            (Value::Float(a), Value::Float(b)) => Value::Float(a - b),
            _ => return Err(err("subtraction operands have incompatible runtime types")),
        },
        Mul => match (left, right) {
            (Value::Integer(a), Value::Integer(b)) => Value::Integer(
                a.checked_mul(b)
                    .ok_or_else(|| err("integer multiplication overflow"))?,
            ),
            (Value::Float(a), Value::Float(b)) => Value::Float(a * b),
            _ => {
                return Err(err(
                    "multiplication operands have incompatible runtime types",
                ))
            }
        },
        Div => match (left, right) {
            (Value::Integer(_), Value::Integer(0)) => return Err(err("division by zero")),
            (Value::Integer(a), Value::Integer(b)) => Value::Integer(
                a.checked_div(b)
                    .ok_or_else(|| err("integer division overflow"))?,
            ),
            (Value::Float(a), Value::Float(b)) => Value::Float(a / b),
            _ => return Err(err("division operands have incompatible runtime types")),
        },
        Rem => match (left, right) {
            (Value::Integer(_), Value::Integer(0)) => return Err(err("remainder by zero")),
            (Value::Integer(a), Value::Integer(b)) => Value::Integer(
                a.checked_rem(b)
                    .ok_or_else(|| err("integer remainder overflow"))?,
            ),
            (Value::Float(a), Value::Float(b)) => Value::Float(a % b),
            _ => return Err(err("remainder operands have incompatible runtime types")),
        },
        Eq => Value::Boolean(left == right),
        Ne => Value::Boolean(left != right),
        Lt | Le | Gt | Ge => {
            let ordering = match (left, right) {
                (Value::Integer(a), Value::Integer(b)) => a.partial_cmp(&b),
                (Value::Float(a), Value::Float(b)) => a.partial_cmp(&b),
                (Value::Character(a), Value::Character(b)) => a.partial_cmp(&b),
                _ => return Err(err("comparison operands have incompatible runtime types")),
            }
            .ok_or_else(|| err("unordered floating-point comparison"))?;
            Value::Boolean(match op {
                Lt => ordering.is_lt(),
                Le => ordering.is_le(),
                Gt => ordering.is_gt(),
                Ge => ordering.is_ge(),
                _ => false,
            })
        }
        And | Or => {
            let (Value::Boolean(a), Value::Boolean(b)) = (left, right) else {
                return Err(err("boolean operation expected Boolean operands"));
            };
            Value::Boolean(if op == And { a && b } else { a || b })
        }
    };
    Ok(result)
}

#[cfg(test)]
mod graph_tests {
    use super::{Config, Value, Vm};
    use crate::compile_bytecode;

    const GRAPH_SOURCE: &str = r#"module graph
state source: Integer = 1
derive first: Integer depends (source) = source + 1
derive chain: Integer depends (first) = first + 1
derive sibling: Integer depends (source) = source * 2
derive combined: Integer depends (chain, sibling) = chain + sibling
fn main() {}
"#;

    #[test]
    fn derived_values_cache_and_updates_invalidate_all_transitive_dependents() {
        let module = compile_bytecode(GRAPH_SOURCE).unwrap();
        let mut vm = Vm::new(&module, Config::default()).unwrap();
        assert_eq!(vm.read_graph(2, None).unwrap(), Value::Integer(3));
        let fuel_after_first_read = vm.fuel;
        assert_eq!(vm.read_graph(2, None).unwrap(), Value::Integer(3));
        assert_eq!(
            vm.fuel, fuel_after_first_read,
            "a cache hit must not execute compute bytecode"
        );
        assert_eq!(vm.read_graph(3, None).unwrap(), Value::Integer(2));
        assert_eq!(vm.read_graph(4, None).unwrap(), Value::Integer(5));

        vm.update_graph(0, Value::Integer(5), None).unwrap();
        assert_eq!(vm.graph_values[0], Some(Value::Integer(5)));
        assert!(vm.graph_values[1..].iter().all(Option::is_none));
        assert_eq!(vm.read_graph(4, None).unwrap(), Value::Integer(17));
        assert_eq!(vm.read_graph(2, None).unwrap(), Value::Integer(7));
        assert_eq!(vm.read_graph(3, None).unwrap(), Value::Integer(10));
    }

    #[test]
    fn graph_state_and_caches_are_isolated_per_vm_instance() {
        let module = compile_bytecode(GRAPH_SOURCE).unwrap();
        let mut first = Vm::new(&module, Config::default()).unwrap();
        let mut second = Vm::new(&module, Config::default()).unwrap();
        first.update_graph(0, Value::Integer(9), None).unwrap();
        assert_eq!(first.read_graph(2, None).unwrap(), Value::Integer(11));
        assert_eq!(second.read_graph(2, None).unwrap(), Value::Integer(3));
    }

    #[test]
    fn failed_recomputation_stays_dirty_and_can_succeed_after_update() {
        let source = "module recovery\nstate divisor: Integer = 0\nderive quotient: Integer depends (divisor) = 10 / divisor\nfn main() {}";
        let module = compile_bytecode(source).unwrap();
        let mut vm = Vm::new(&module, Config::default()).unwrap();
        let error = vm.read_graph(1, None).unwrap_err();
        assert!(error.message.contains("division by zero"));
        assert!(vm.graph_values[1].is_none());
        vm.update_graph(0, Value::Integer(2), None).unwrap();
        assert_eq!(vm.read_graph(1, None).unwrap(), Value::Integer(5));
    }

    #[test]
    fn graph_invalidation_fuel_exhaustion_does_not_commit_any_cache_or_source_change() {
        let module = compile_bytecode(GRAPH_SOURCE).unwrap();
        let mut vm = Vm::new(&module, Config::default()).unwrap();
        assert_eq!(vm.read_graph(4, None).unwrap(), Value::Integer(5));
        let prior_graph = vm.graph_values.clone();
        vm.fuel = 1;
        let error = vm.update_graph(0, Value::Integer(100), None).unwrap_err();
        assert!(error.message.contains("fuel exhausted"));
        assert_eq!(vm.graph_values, prior_graph);
    }

    #[test]
    fn runtime_cycle_guard_reports_a_path_instead_of_recursing() {
        let module = compile_bytecode(GRAPH_SOURCE).unwrap();
        let mut vm = Vm::new(&module, Config::default()).unwrap();
        vm.graph_stack.push(2);
        let error = vm.read_graph(2, None).unwrap_err();
        assert!(
            error.message.contains("chain -> chain"),
            "{}",
            error.message
        );
    }
}

#[cfg(test)]
mod display_tests {
    use super::Value;

    #[test]
    fn composite_values_keep_their_display_format() {
        let value = Value::List(vec![
            Value::Struct {
                type_id: 7,
                fields: vec![("name".into(), Value::Text("Nimble".into()))],
            },
            Value::Map(vec![(Value::Boolean(true), Value::Integer(2))]),
        ]);
        let mut output = String::new();
        value.append_display(&mut output, 128).unwrap();
        assert_eq!(output, "[struct#7 { name: Nimble }, {true: 2}]");
    }

    #[test]
    fn oversized_nested_text_never_exceeds_the_formatting_budget() {
        let value = Value::List(vec![Value::Text("x".repeat(1_000_000))]);
        let mut output = String::new();
        assert!(value.append_display(&mut output, 32).is_err());
        assert!(output.len() <= 32);
    }
}
