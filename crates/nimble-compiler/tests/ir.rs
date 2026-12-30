use nimble_compiler::{analyze_with_info, ir};

#[test]
fn lowers_typed_function_and_expression() {
    let (program, info) =
        analyze_with_info("module t\nfn add(a: Integer, b: Integer) -> Integer { give a + b }\n")
            .unwrap();
    let module = ir::lower(&program, &info).unwrap();
    let function = &module.functions[0];
    assert_eq!(function.return_type, ir::Ty::Integer);
    assert_eq!(function.params.len(), 2);
    assert!(matches!(
        function.blocks[0].instructions[0].kind,
        ir::InstructionKind::Binary { .. }
    ));
    assert!(
        ir::validate(&module).is_empty(),
        "{:?}",
        ir::validate(&module)
    );
}

#[test]
fn lowers_and_validates_field_and_index_stores() {
    let source = "module stores\ntype Point { x: Integer }\nfn main() { var point = Point { x: 1 }\nvar values: List<Integer> = [2]\npoint.x = 3\nvalues[0] = point.x }";
    let (program, info) = analyze_with_info(source).unwrap();
    let module = ir::lower(&program, &info).unwrap();
    let stores = module.functions[0]
        .blocks
        .iter()
        .flat_map(|block| &block.instructions)
        .filter(|instruction| matches!(instruction.kind, ir::InstructionKind::StorePlace { .. }))
        .count();
    assert_eq!(stores, 2);
    assert!(
        ir::validate(&module).is_empty(),
        "{:?}",
        ir::validate(&module)
    );

    let mut invalid = module;
    let store = invalid.functions[0]
        .blocks
        .iter_mut()
        .flat_map(|block| &mut block.instructions)
        .find(|instruction| matches!(instruction.kind, ir::InstructionKind::StorePlace { .. }))
        .unwrap();
    if let ir::InstructionKind::StorePlace { value, .. } = &mut store.kind {
        *value = ir::Operand::Constant(ir::Constant::Boolean(true));
    }
    assert!(ir::validate(&invalid)
        .iter()
        .any(|diagnostic| diagnostic.message.contains("assignment value has type")));
}

#[test]
fn lowers_branch_control_flow() {
    let (program, info) = analyze_with_info(
        "module t\nfn f(test: Boolean) { when test { let x = 1 } otherwise { let y = 2 } }\n",
    )
    .unwrap();
    let module = ir::lower(&program, &info).unwrap();
    assert_eq!(module.functions[0].blocks.len(), 4);
    assert!(ir::validate(&module).is_empty());
}

#[test]
fn unsupported_constructs_report_source_diagnostic() {
    let (program, info) = analyze_with_info(
        r#"module t
use standard.console
fn f() { console.write("value {1}") }
"#,
    )
    .unwrap();
    let errors = ir::lower(&program, &info).unwrap_err();
    assert!(errors[0].message.contains("interpolation"));
    assert!(errors[0].span.end > errors[0].span.start);
}

#[test]
fn validator_rejects_missing_terminator_and_call_target() {
    let module = ir::Module {
        functions: vec![ir::Function {
            id: ir::FunctionId(0),
            name: "f".into(),
            span: nimble_compiler::diagnostic::Span::new(0, 1),
            generics: vec![],
            params: vec![],
            locals: vec![],
            return_type: ir::Ty::Unit,
            entry: ir::BlockId(0),
            blocks: vec![ir::BasicBlock {
                id: ir::BlockId(0),
                instructions: vec![ir::Instruction {
                    result: None,
                    ty: ir::Ty::Unit,
                    kind: ir::InstructionKind::Call {
                        function: ir::FunctionId(99),
                        args: vec![],
                    },
                    span: nimble_compiler::diagnostic::Span::new(3, 4),
                }],
                terminator: None,
            }],
        }],
        globals: vec![],
        graph_nodes: vec![],
        types: vec![],
    };
    let errors = ir::validate(&module);
    assert!(errors
        .iter()
        .any(|e| e.message.contains("has no terminator")));
    assert!(errors
        .iter()
        .any(|e| e.message.contains("missing function")));
}

#[test]
fn validator_rejects_undefined_temporaries_and_non_dominating_join_uses() {
    use nimble_compiler::diagnostic::Span;
    let span = Span::new(10, 11);
    let module = ir::Module {
        functions: vec![ir::Function {
            id: ir::FunctionId(0),
            name: "join".into(),
            span: nimble_compiler::diagnostic::Span::new(0, 1),
            generics: vec![],
            params: vec![ir::Parameter {
                name: "condition".into(),
                ty: ir::Ty::Boolean,
            }],
            locals: vec![],
            return_type: ir::Ty::Unit,
            entry: ir::BlockId(0),
            blocks: vec![
                ir::BasicBlock {
                    id: ir::BlockId(0),
                    instructions: vec![],
                    terminator: Some(ir::Terminator::Conditional {
                        condition: ir::Operand::Parameter(0),
                        then_block: ir::BlockId(1),
                        else_block: ir::BlockId(2),
                    }),
                },
                ir::BasicBlock {
                    id: ir::BlockId(1),
                    instructions: vec![ir::Instruction {
                        result: Some(ir::ValueId(0)),
                        ty: ir::Ty::Integer,
                        kind: ir::InstructionKind::Load(ir::Constant::Integer(1)),
                        span,
                    }],
                    terminator: Some(ir::Terminator::Branch(ir::BlockId(3))),
                },
                ir::BasicBlock {
                    id: ir::BlockId(2),
                    instructions: vec![],
                    terminator: Some(ir::Terminator::Branch(ir::BlockId(3))),
                },
                ir::BasicBlock {
                    id: ir::BlockId(3),
                    instructions: vec![ir::Instruction {
                        result: Some(ir::ValueId(1)),
                        ty: ir::Ty::Integer,
                        kind: ir::InstructionKind::Binary {
                            op: ir::BinOp::Add,
                            left: ir::Operand::Value(ir::ValueId(0)),
                            right: ir::Operand::Value(ir::ValueId(99)),
                        },
                        span,
                    }],
                    terminator: Some(ir::Terminator::Return(None)),
                },
            ],
        }],
        globals: vec![],
        graph_nodes: vec![],
        types: vec![],
    };
    let errors = ir::validate(&module);
    assert!(
        errors
            .iter()
            .any(|error| error.message.contains("definition dominates")),
        "{:?}",
        errors
    );
    assert!(errors
        .iter()
        .any(|error| error.message.contains("used but never defined")));
}

#[test]
fn validator_checks_call_and_return_types_and_local_references() {
    use nimble_compiler::diagnostic::Span;
    let span = Span::new(20, 25);
    let module = ir::Module {
        functions: vec![
            ir::Function {
                id: ir::FunctionId(0),
                name: "callee".into(),
                span,
                generics: vec![],
                params: vec![ir::Parameter {
                    name: "number".into(),
                    ty: ir::Ty::Integer,
                }],
                locals: vec![],
                return_type: ir::Ty::Integer,
                blocks: vec![ir::BasicBlock {
                    id: ir::BlockId(0),
                    instructions: vec![],
                    terminator: Some(ir::Terminator::Return(Some(ir::Operand::Parameter(0)))),
                }],
                entry: ir::BlockId(0),
            },
            ir::Function {
                id: ir::FunctionId(1),
                name: "caller".into(),
                span,
                generics: vec![],
                params: vec![],
                locals: vec![],
                return_type: ir::Ty::Integer,
                blocks: vec![ir::BasicBlock {
                    id: ir::BlockId(0),
                    instructions: vec![
                        ir::Instruction {
                            result: Some(ir::ValueId(0)),
                            ty: ir::Ty::Integer,
                            kind: ir::InstructionKind::Call {
                                function: ir::FunctionId(0),
                                args: vec![ir::Operand::Constant(ir::Constant::Text(
                                    "wrong".into(),
                                ))],
                            },
                            span,
                        },
                        ir::Instruction {
                            result: Some(ir::ValueId(1)),
                            ty: ir::Ty::Integer,
                            kind: ir::InstructionKind::Read(ir::LocalId(7)),
                            span,
                        },
                    ],
                    terminator: Some(ir::Terminator::Return(Some(ir::Operand::Constant(
                        ir::Constant::Text("wrong".into()),
                    )))),
                }],
                entry: ir::BlockId(0),
            },
        ],
        globals: vec![],
        graph_nodes: vec![],
        types: vec![],
    };
    let errors = ir::validate(&module);
    assert!(errors.iter().any(|e| e.message.contains("argument 1")));
    assert!(errors.iter().any(|e| e.message.contains("return type")));
    assert!(errors.iter().any(|e| e.message.contains("unknown local")));
    assert!(errors.iter().all(|e| e.span == span));
}

#[test]
fn lowering_is_deterministic() {
    let (program, info) = analyze_with_info("module t\nfn f() -> Integer { give 7 }\n").unwrap();
    let first = ir::lower(&program, &info).unwrap();
    let second = ir::lower(&program, &info).unwrap();
    assert_eq!(first, second);
    assert_eq!(first.to_string(), second.to_string());
}

#[test]
fn semantic_snapshot_and_extended_lowering_preserve_types() {
    let source = r#"module t
use standard.console
const BASE: Integer = 2
var COUNTER: Integer = 0
type Point { x: Integer }
enum Flag { Off
 On(Integer) }
fn inc(a: Integer) -> Integer { give a + 1 }
fn increment(reference: &mut Integer) { *reference = *reference + 1 }
fn bump_global() { COUNTER = COUNTER + 1 }
fn refs() -> Integer { var mutable = 4
 increment(&mut mutable)
 give mutable }
fn f() -> Integer {
    let p = Point { x: inc(BASE) }
    let xs: List<Integer> = [p.x, 3]
    let x = xs[0]
    let status = Flag.Off
    let active = Flag.On(2)
    let reference_value = refs()
    when x > 0 { console.write(x) } otherwise {}
    each value in xs { console.write(value) }
    give x
}
"#;

    let (program, info) = analyze_with_info(source).unwrap();
    assert_eq!(info.functions[0].result, ir::Ty::Integer);
    assert_eq!(info.globals[0].ty, ir::Ty::Integer);
    assert!(!info.resolved_names.is_empty());
    let module = ir::lower(&program, &info).unwrap();
    assert_eq!(module.globals.len(), 2);
    assert_eq!(module.types.len(), 2);
    assert!(module
        .functions
        .iter()
        .flat_map(|f| &f.blocks)
        .flat_map(|b| &b.instructions)
        .any(|i| matches!(i.kind, ir::InstructionKind::BorrowPlace { .. })));
    assert!(module
        .functions
        .iter()
        .flat_map(|f| &f.blocks)
        .flat_map(|b| &b.instructions)
        .any(|i| matches!(i.kind, ir::InstructionKind::StoreThrough { .. })));
    assert!(module
        .functions
        .iter()
        .flat_map(|f| &f.blocks)
        .flat_map(|b| &b.instructions)
        .any(|i| matches!(i.kind, ir::InstructionKind::WriteGlobal { .. })));
    assert!(module.functions[4]
        .blocks
        .iter()
        .flat_map(|b| &b.instructions)
        .any(|i| matches!(i.kind, ir::InstructionKind::MakeList { .. })));
    assert!(module.functions[4]
        .blocks
        .iter()
        .flat_map(|b| &b.instructions)
        .any(|i| matches!(i.kind, ir::InstructionKind::IterHasNext { .. })));
    assert!(module
        .functions
        .iter()
        .flat_map(|f| &f.blocks)
        .flat_map(|b| &b.instructions)
        .any(|i| matches!(i.kind, ir::InstructionKind::StoreThrough { .. })));
    assert!(
        ir::validate(&module).is_empty(),
        "{:?}",
        ir::validate(&module)
    );
}
