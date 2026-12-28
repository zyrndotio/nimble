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
fn vm_executes_structs_enums_and_collections_when_supported() {
    let source = include_str!("../../../examples/ir.nimble");
    let (output, _) = execute(source);
    assert_eq!(output, "442");
}
