use nimble_compiler::{
    bytecode, compile_bytecode,
    vm::{Config, Vm},
};

fn execute(source: &str) -> (String, String) {
    let module = compile_bytecode(source).unwrap();
    let mut vm = Vm::new(&module, Config::default()).unwrap();
    let value = vm.run_main().unwrap();
    (vm.output().to_owned(), format!("{value:?}"))
}

#[test]
fn generated_bytecode_is_deterministic_and_disassemblable() {
    let source = include_str!("../../../examples/hello.nimble");
    let first = compile_bytecode(source).unwrap();
    let second = compile_bytecode(source).unwrap();
    assert_eq!(first, second);
    let listing = first.to_string();
    assert!(listing.contains("CallBuiltin"));
    assert!(listing.contains("Return"));
}

#[test]
fn vm_executes_builtin_arithmetic_branches_and_loops() {
    let hello = include_str!("../../../examples/hello.nimble");
    let arithmetic = include_str!("../../../examples/arithmetic.nimble");
    let flow = include_str!("../../../examples/flow.nimble");
    assert_eq!(execute(hello).0, "Hello, Nimble!");
    assert_eq!(execute(arithmetic).0, "5");
    assert_eq!(execute(flow).0, "3");
}

#[test]
fn vm_executes_nested_and_recursive_calls() {
    let source = include_str!("../../../examples/recursion.nimble");
    assert_eq!(execute(source).0, "120");
}

#[test]
fn bytecode_verifier_rejects_invalid_jump_and_register_use() {
    let mut module = compile_bytecode(include_str!("../../../examples/hello.nimble")).unwrap();
    let function = &mut module.functions[0];
    function.code[0].instruction = bytecode::Instruction::Jump { target: u32::MAX };
    assert!(bytecode::validate(&module)
        .iter()
        .any(|d| d.message.contains("invalid target")));

    let mut module = compile_bytecode(include_str!("../../../examples/hello.nimble")).unwrap();
    module.functions[0].code[0].instruction = bytecode::Instruction::Move {
        destination: 0,
        source: bytecode::Operand::Register(u32::MAX),
    };
    assert!(!bytecode::validate(&module).is_empty());
}

#[test]
fn bytecode_verifier_checks_call_arguments_and_returns() {
    let mut module = compile_bytecode(include_str!("../../../examples/arithmetic.nimble")).unwrap();
    let main = module
        .functions
        .iter_mut()
        .find(|f| f.name == "main")
        .unwrap();
    let call = main
        .code
        .iter_mut()
        .find_map(|located| match &mut located.instruction {
            bytecode::Instruction::Call { args, .. } => Some(args),
            _ => None,
        })
        .unwrap();
    call.clear();
    assert!(bytecode::validate(&module)
        .iter()
        .any(|d| d.message.contains("argument count")));

    let mut module = compile_bytecode(include_str!("../../../examples/hello.nimble")).unwrap();
    let main = &mut module.functions[0];
    let last = main.code.last_mut().unwrap();
    last.instruction = bytecode::Instruction::Return(Some(bytecode::Operand::Constant(0)));
    assert!(bytecode::validate(&module)
        .iter()
        .any(|d| d.message.contains("return value")));
}

#[test]
fn vm_reports_runtime_errors_and_execution_limits() {
    let division = "module bad\nfn main() { let x = 1 / 0 }\n";
    let module = compile_bytecode(division).unwrap();
    let mut vm = Vm::new(&module, Config::default()).unwrap();
    let error = vm.run_main().unwrap_err();
    assert!(error.message.contains("division by zero"));
    assert!(error.span.is_some());

    let loop_source = "module endless\nfn main() { while true { } }\n";
    let module = compile_bytecode(loop_source).unwrap();
    let mut vm = Vm::new(
        &module,
        Config {
            fuel: 20,
            max_call_depth: 20,
            max_output_bytes: Config::default().max_output_bytes,
            max_total_frame_slots: Config::default().max_total_frame_slots,
        },
    )
    .unwrap();
    assert!(vm
        .run_main()
        .unwrap_err()
        .message
        .contains("execution fuel exhausted"));
}

#[test]
fn vm_bounds_console_output_by_utf8_bytes_and_rolls_back_a_rejected_write() {
    let exact = compile_bytecode(
        "module exact_output\nuse standard.console\nfn main() { console.write(\"ab\")\nconsole.write(\"cd\") }",
    )
    .unwrap();
    let mut vm = Vm::new(
        &exact,
        Config {
            max_output_bytes: 4,
            ..Config::default()
        },
    )
    .unwrap();
    vm.run_main().unwrap();
    assert_eq!(vm.output(), "abcd");

    let crossing = compile_bytecode(
        "module crossing_output\nuse standard.console\nfn main() { console.write(\"abc\")\nconsole.write(\"def\") }",
    )
    .unwrap();
    let mut vm = Vm::new(
        &crossing,
        Config {
            max_output_bytes: 5,
            ..Config::default()
        },
    )
    .unwrap();
    let error = vm.run_main().unwrap_err();
    assert!(error.message.contains("output byte limit exceeded"));
    assert!(error.span.is_some());
    assert_eq!(vm.output(), "abc", "a rejected write must be atomic");
    assert!(vm.output().len() <= 5);
}

#[test]
fn vm_output_limit_counts_utf8_bytes() {
    let module = compile_bytecode(
        "module unicode_output\nuse standard.console\nfn main() { console.write(\"é\") }",
    )
    .unwrap();
    let mut vm = Vm::new(
        &module,
        Config {
            max_output_bytes: 1,
            ..Config::default()
        },
    )
    .unwrap();
    assert!(vm
        .run_main()
        .unwrap_err()
        .message
        .contains("output byte limit exceeded"));
    assert!(vm.output().is_empty());
}

#[test]
fn vm_enforces_total_live_frame_slot_budget() {
    let single_frame =
        compile_bytecode("module frame_slot_limit\nfn main() { let first = 1\nlet second = 2 }")
            .unwrap();
    let main = single_frame
        .functions
        .iter()
        .find(|function| function.name == "main")
        .unwrap();
    let main_slots = main.register_types.len() + main.locals.len() + main.params.len();
    assert!(main_slots > 0);

    let mut exact = Vm::new(
        &single_frame,
        Config {
            max_total_frame_slots: main_slots,
            ..Config::default()
        },
    )
    .unwrap();
    exact.run_main().unwrap();

    let mut too_small = Vm::new(
        &single_frame,
        Config {
            max_total_frame_slots: main_slots - 1,
            ..Config::default()
        },
    )
    .unwrap();
    let error = too_small.run_main().unwrap_err();
    assert!(error.message.contains("active frame slot limit exceeded"));
    assert!(error.span.is_some());

    let nested = compile_bytecode(
        "module nested_frame_slot_limit\nfn helper(value: Integer) { let copy = value }\nfn main() { helper(1) }",
    )
    .unwrap();
    let slots = |name: &str| {
        let function = nested
            .functions
            .iter()
            .find(|function| function.name == name)
            .unwrap();
        function.register_types.len() + function.locals.len() + function.params.len()
    };
    let main_slots = slots("main");
    let helper_slots = slots("helper");
    let total_nested_slots = main_slots + helper_slots;
    let limit = main_slots.max(helper_slots);
    assert!(total_nested_slots > limit);

    let mut vm = Vm::new(
        &nested,
        Config {
            max_total_frame_slots: limit,
            ..Config::default()
        },
    )
    .unwrap();
    let error = vm.run_main().unwrap_err();
    assert!(error.message.contains("active frame slot limit exceeded"));
    assert!(error.span.is_some());
}

#[test]
fn vm_executes_the_minimum_signed_integer_literal() {
    let local = "module minimum_local\nuse standard.console\nfn main() { console.write(-9223372036854775808) }\n";
    assert_eq!(execute(local).0, "-9223372036854775808");
}

#[test]
fn vm_reports_checked_integer_overflow_for_every_integer_operator() {
    for (expression, expected) in [
        ("9223372036854775807 + 1", "integer addition overflow"),
        ("-9223372036854775808 - 1", "integer subtraction overflow"),
        ("9223372036854775807 * 2", "integer multiplication overflow"),
        ("-9223372036854775808 / -1", "integer division overflow"),
        ("-9223372036854775808 % -1", "integer remainder overflow"),
        ("-(-9223372036854775808)", "integer negation overflow"),
    ] {
        let source = format!(
            "module overflow\nuse standard.console\nfn main() {{ let result = {expression}\nconsole.write(result) }}\n"
        );
        let module = compile_bytecode(&source).unwrap();
        let mut vm = Vm::new(&module, Config::default()).unwrap();
        let error = vm.run_main().unwrap_err();
        assert!(error.message.contains(expected), "{expression}: {error:?}");
        assert!(error.span.is_some(), "{expression}: {error:?}");
    }
}

#[test]
fn vm_executes_structs_enums_and_collections_when_supported() {
    let source = include_str!("../../../examples/ir.nimble");
    let (output, _) = execute(source);
    assert_eq!(output, "442");
}

#[test]
fn vm_executes_nested_field_and_indexed_assignments() {
    let source = include_str!("../../../examples/mutation.nimble");
    let (output, _) = execute(source);
    assert_eq!(output, "oldnew79");
    let bytecode = compile_bytecode(source).unwrap();
    let listing = bytecode.to_string();
    assert!(listing.contains("StorePlace"));
}

#[test]
fn indexed_assignment_reports_runtime_bounds_errors() {
    let module = compile_bytecode(
        "module bounds\nfn main() { var values: List<Integer> = [1]\nlet index = 4\nvalues[index] = 2 }",
    )
    .unwrap();
    let mut vm = Vm::new(&module, Config::default()).unwrap();
    let error = vm.run_main().unwrap_err();
    assert!(error.message.contains("out of bounds"));
    assert!(error.span.is_some());
}

#[test]
fn array_assignment_works_and_map_assignment_is_rejected() {
    assert_eq!(
        execute("module array_store\nuse standard.console\nfn main() { var values: Array<Integer, 2> = [3, 4]\nvalues[0] = 8\nconsole.write(values[0]) }").0,
        "8"
    );
    let errors = nimble_compiler::compile_bytecode(
        "module map_store\nfn main() { var values: Map<Text, Integer> = { \"one\": 1 }\nvalues[\"one\"] = 2 }",
    )
    .unwrap_err();
    assert!(errors
        .iter()
        .any(|error| error.message.contains("map index assignment")));
}

#[test]
fn bytecode_verifier_rejects_fixed_array_construction_with_wrong_length() {
    let source = "module fixed_array_length\nfn main() { let values: Array<Integer, 2> = [3, 4] }";
    let valid = compile_bytecode(source).unwrap();
    assert!(bytecode::validate(&valid).is_empty());

    let mut too_short = valid.clone();
    let elements = too_short.functions[0]
        .code
        .iter_mut()
        .find_map(|located| match &mut located.instruction {
            bytecode::Instruction::MakeList { elements, .. } => Some(elements),
            _ => None,
        })
        .unwrap();
    elements.pop();
    assert!(bytecode::validate(&too_short)
        .iter()
        .any(|diagnostic| diagnostic.message.contains("array construction length")));

    let mut too_long = valid;
    let elements = too_long.functions[0]
        .code
        .iter_mut()
        .find_map(|located| match &mut located.instruction {
            bytecode::Instruction::MakeList { elements, .. } => Some(elements),
            _ => None,
        })
        .unwrap();
    let duplicate = elements[0].clone();
    elements.push(duplicate);
    assert!(bytecode::validate(&too_long)
        .iter()
        .any(|diagnostic| diagnostic.message.contains("array construction length")));
}

#[test]
fn bytecode_verifier_rejects_invalid_projected_stores() {
    let mut module = compile_bytecode(
        "module invalid_store\nfn main() { var values: List<Integer> = [1]\nvalues[0] = 2 }",
    )
    .unwrap();
    let store = module.functions[0]
        .code
        .iter_mut()
        .find_map(|located| match &mut located.instruction {
            bytecode::Instruction::StorePlace { place, .. } => Some(place),
            _ => None,
        })
        .unwrap();
    *store = bytecode::StoragePlace::Local(u32::MAX);
    assert!(bytecode::validate(&module)
        .iter()
        .any(|diagnostic| diagnostic.message.contains("local index")));
}

#[test]
fn mutable_reference_can_update_a_field_but_shared_reference_cannot() {
    let source = "module reference_store\nuse standard.console\ntype Point { x: Integer }\nfn update(point: &mut Point) { point.x = point.x + 5 }\nfn main() { var point = Point { x: 1 }\nupdate(&mut point)\nconsole.write(point.x) }";
    assert_eq!(execute(source).0, "6");
    let invalid = "module shared_store\ntype Point { x: Integer }\nfn update(point: &Point) { point.x = 6 }\nfn main() { var point = Point { x: 1 }\nupdate(&point) }";
    assert!(nimble_compiler::compile_bytecode(invalid).is_err());

    let list_source = "module list_reference\nuse standard.console\nfn update(values: &mut List<Integer>) { values[0] = values[0] + 1 }\nfn main() { var values: List<Integer> = [2]\nupdate(&mut values)\nconsole.write(values[0]) }";
    assert_eq!(execute(list_source).0, "3");
}

#[test]
fn projected_stores_execute_across_branches_and_loop_back_edges() {
    let source = "module control_store\nuse standard.console\ntype Point { x: Integer }\nfn main() { var point = Point { x: 1 }\nwhen true { point.x = 4 } otherwise { point.x = 9 }\nvar index = 0\nwhile index < 2 { point.x = point.x + 1\nindex = index + 1 }\nconsole.write(point.x) }";
    assert_eq!(execute(source).0, "6");
}
