use nimble_compiler::{
    analyze_with_info, bytecode, compile_bytecode, ir,
    vm::{Config, Vm},
};

fn execute(source: &str) -> String {
    let module = compile_bytecode(source).unwrap();
    let mut vm = Vm::new(&module, Config::default()).unwrap();
    vm.run_main().unwrap();
    vm.output().to_owned()
}

#[test]
fn rop_example_runs_and_recomputes_after_update() {
    assert_eq!(
        execute(include_str!("../../../examples/rop.nimble")),
        "2244"
    );
}

#[test]
fn graph_metadata_uses_source_order_and_lowering_emits_graph_operations() {
    let source = "module graph\nstate source: Integer = 2\nderive result: Integer depends (source) = source + 1\nfn main() { update source = 4 }";
    let (program, info) = analyze_with_info(source).unwrap();
    let typed_ir = ir::lower(&program, &info).unwrap();
    assert_eq!(
        typed_ir
            .graph_nodes
            .iter()
            .map(|node| node.id)
            .collect::<Vec<_>>(),
        vec![0, 1]
    );
    assert!(ir::validate(&typed_ir).is_empty());
    assert!(typed_ir
        .functions
        .iter()
        .flat_map(|f| &f.blocks)
        .flat_map(|b| &b.instructions)
        .any(|instruction| matches!(
            instruction.kind,
            ir::InstructionKind::GraphRead { node_id: 0 }
        )));
    assert!(typed_ir
        .functions
        .iter()
        .flat_map(|f| &f.blocks)
        .flat_map(|b| &b.instructions)
        .any(|instruction| matches!(
            instruction.kind,
            ir::InstructionKind::GraphUpdate { node_id: 0, .. }
        )));
    let bytecode = bytecode::generate(&typed_ir).unwrap();
    assert!(bytecode
        .functions
        .iter()
        .flat_map(|f| &f.code)
        .any(|instruction| matches!(
            instruction.instruction,
            bytecode::Instruction::GraphRead { node_id: 0, .. }
        )));
    assert!(bytecode
        .functions
        .iter()
        .flat_map(|f| &f.code)
        .any(|instruction| matches!(
            instruction.instruction,
            bytecode::Instruction::GraphUpdate { node_id: 0, .. }
        )));
}

#[test]
fn shared_dependencies_chains_and_multiple_updates_recompute_latest_values() {
    let source = r#"module graph
use standard.console
state source: Integer = 1
derive first: Integer depends (source) = source + 1
derive chain: Integer depends (first) = first + 1
derive sibling: Integer depends (source) = source * 2
derive combined: Integer depends (chain, sibling) = chain + sibling
fn main() {
    console.write(combined)
    update source = 3
    update source = 5
    console.write(combined)
}
"#;
    assert_eq!(execute(source), "517");
}

#[test]
fn repeated_execution_on_one_vm_persists_state_and_invalidates_cache() {
    let source = r#"module persistent
use standard.console
state source: Integer = 0
derive next: Integer depends (source) = source + 1
fn main() {
    update source = source + 1
    console.write(next)
}
"#;
    let module = compile_bytecode(source).unwrap();
    let mut vm = Vm::new(&module, Config::default()).unwrap();
    vm.run_main().unwrap();
    vm.run_main().unwrap();
    assert_eq!(vm.output(), "23");
}

#[test]
fn derived_cells_call_transitively_pure_helpers_and_recompute_after_updates() {
    let source = r#"module pure_calls
use standard.console
state source: Integer = 3
derive answer: Integer depends (source) = finish(source)
fn twice(value: Integer) -> Integer {
    let result = value * 2
    give result
}
fn finish(value: Integer) -> Integer { give twice(value) + 1 }
fn main() {
    console.write(answer)
    update source = 4
    console.write(answer)
}
"#;
    assert_eq!(execute(source), "79");
}

#[test]
fn invalid_dependencies_effects_types_and_updates_are_rejected() {
    let invalid_programs = [
        ("module m\nstate x: Integer = 1\nderive y: Integer depends () = x\n", "undeclared"),
        ("module m\nstate x: Integer = 1\nderive y: Integer depends (missing) = 1\n", "missing"),
        ("module m\nstate x: Integer = 1\nderive y: Integer depends (x, x) = x\n", "duplicate"),
        ("module m\nderive a: Integer depends (b) = b\nderive b: Integer depends (a) = a\n", "cyclic"),
        ("module m\nstate x: Integer = 1\nderive y: Boolean depends (x) = x\n", "expected"),
        ("module m\nstate x: Integer = 1\nderive y: Integer depends (x) = x\nfn main() { update y = 2 }\n", "cannot update"),
        ("module m\nfn initial() -> Integer { give 1 }\nstate x: Integer = initial()\n", "literal"),
        ("module m\nuse standard.console\nstate x: Integer = 1\nderive y: Unit depends (x) = console.write(x)\n", "builtins are not allowed"),
        ("module m\nuse standard.console\nstate x: Integer = 1\nfn noisy(n: Integer) -> Integer { console.write(n)\ngive n * 2 }\nderive y: Integer depends (x) = noisy(x)\n", "not proven pure"),
        ("module m\nuse standard.console\nstate x: Integer = 1\nfn noisy(n: Integer) -> Integer { console.write(n)\ngive n }\nfn wrapped(n: Integer) -> Integer { give noisy(n) }\nderive y: Integer depends (x) = wrapped(x)\n", "not proven pure"),
        ("module m\nstate x: Integer = 1\nfn hidden() -> Integer { give x }\nderive y: Integer depends (x) = hidden()\n", "not proven pure"),
        ("module m\nvar ordinary: Integer = 1\nfn hidden() -> Integer { give ordinary }\nderive y: Integer depends () = hidden()\n", "not proven pure"),
        ("module m\nstate x: Integer = 1\nfn hidden(n: Integer) -> Integer { update x = n\ngive n }\nderive y: Integer depends (x) = hidden(x)\n", "not proven pure"),
        ("module m\nstate x: Integer = 1\nfn hidden(n: Integer) -> Integer { var local = n\nlocal = local + 1\ngive local }\nderive y: Integer depends (x) = hidden(x)\n", "not proven pure"),
        ("module m\nvar ordinary: Integer = 1\nderive y: Integer depends () = ordinary\n", "mutable global"),
    ];
    for (source, expected) in invalid_programs {
        let errors = compile_bytecode(source).unwrap_err();
        assert!(
            errors
                .iter()
                .any(|error| error.message.to_lowercase().contains(expected)),
            "expected diagnostic containing {expected:?}, got {errors:?}"
        );
    }
}

#[test]
fn bytecode_verifier_rejects_bad_graph_operations_and_metadata() {
    let source = "module graph\nstate source: Integer = 2\nderive result: Integer depends (source) = source + 1\nfn main() { update source = 4 }";
    let mut bad_read = compile_bytecode(source).unwrap();
    let read = bad_read
        .functions
        .iter_mut()
        .flat_map(|f| &mut f.code)
        .find(|located| matches!(located.instruction, bytecode::Instruction::GraphRead { .. }))
        .unwrap();
    if let bytecode::Instruction::GraphRead { node_id, .. } = &mut read.instruction {
        *node_id = usize::MAX;
    }
    assert!(bytecode::validate(&bad_read)
        .iter()
        .any(|error| error.message.contains("missing node")));

    let mut bad_update = compile_bytecode(source).unwrap();
    let update = bad_update
        .functions
        .iter_mut()
        .flat_map(|f| &mut f.code)
        .find(|located| {
            matches!(
                located.instruction,
                bytecode::Instruction::GraphUpdate { .. }
            )
        })
        .unwrap();
    if let bytecode::Instruction::GraphUpdate { node_id, .. } = &mut update.instruction {
        *node_id = 1;
    }
    assert!(bytecode::validate(&bad_update)
        .iter()
        .any(|error| error.message.contains("not a state node")));

    let mut bad_graph = compile_bytecode(source).unwrap();
    bad_graph.graph_nodes[1].dependencies.push(1);
    assert!(bytecode::validate(&bad_graph)
        .iter()
        .any(|error| error.message.contains("cycle")));

    let mut bad_compute = compile_bytecode(source).unwrap();
    bad_compute.graph_nodes[1].compute = None;
    assert!(bytecode::validate(&bad_compute)
        .iter()
        .any(|error| error.message.contains("compute function")));
}

#[test]
fn a_user_function_may_still_be_named_update() {
    let source = "module legacy\nuse standard.console\nfn update(value: Integer) -> Integer { give value + 1 }\nfn main() { console.write(update(4)) }";
    assert_eq!(execute(source), "5");
}

#[test]
fn ir_and_bytecode_verifiers_reject_transitively_impure_derive_helpers() {
    let source = "module purity\nstate source: Integer = 2\nderive result: Integer depends (source) = helper(source)\nfn helper(value: Integer) -> Integer { give value * 2 }\nfn main() {}";
    let (program, info) = analyze_with_info(source).unwrap();
    let mut typed_ir = ir::lower(&program, &info).unwrap();
    let helper = typed_ir
        .functions
        .iter_mut()
        .find(|function| function.name == "helper")
        .unwrap();
    let next_value = helper
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter_map(|instruction| instruction.result.map(|value| value.0))
        .max()
        .unwrap_or(0)
        + 1;
    let span = helper.span;
    helper.blocks[0].instructions.push(ir::Instruction {
        result: Some(ir::ValueId(next_value)),
        ty: ir::Ty::Unit,
        kind: ir::InstructionKind::CallBuiltin {
            name: "console.write".into(),
            args: vec![ir::Operand::Parameter(0)],
        },
        span,
    });
    assert!(ir::validate(&typed_ir)
        .iter()
        .any(|error| error.message.contains("not proven pure")));

    let mut bytecode = compile_bytecode(source).unwrap();
    let helper = bytecode
        .functions
        .iter_mut()
        .find(|function| function.name == "helper")
        .unwrap();
    let destination = helper.register_types.len() as u32;
    helper.register_types.push(Some(ir::Ty::Unit));
    let insert_at = helper
        .code
        .iter()
        .position(|located| matches!(located.instruction, bytecode::Instruction::Return(_)))
        .unwrap();
    let span = helper.span;
    helper.code.insert(
        insert_at,
        bytecode::LocatedInstruction {
            instruction: bytecode::Instruction::CallBuiltin {
                destination,
                builtin: bytecode::Builtin::ConsoleWrite,
                args: vec![bytecode::Operand::Parameter(0)],
            },
            span,
        },
    );
    assert!(bytecode::validate(&bytecode)
        .iter()
        .any(|error| error.message.contains("not proven pure")));
}
