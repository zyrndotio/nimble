# Phase 3 intermediate representation

The `nimble_compiler::ir` module defines a parser-independent module, function,
basic block, instruction, operand, and terminator model. It reuses the semantic
`Ty` representation. `analyze_with_info` runs the existing checker once and
returns expression types, name resolutions keyed by source span, function and
parameter signatures, global declarations, and struct/enum shapes. `ir::lower`
consumes that snapshot; it does not repeat type inference or name lookup. The
CLI `nimble ir <file>` runs analysis, lowering, and validation before printing
the result.

Lowering supports primitive constants, local/parameter/global reads and writes,
arithmetic/comparison/boolean expressions, direct calls, `console.write`,
returns, `when`, `while`, `each` over ranges/lists/arrays, structs, enum
variants, lists/maps, indexing, and local/parameter reference operations.
Unsupported cases include interpolated strings, global initializers beyond
constants and direct global references, field/index assignment, and borrowing
places other than locals or parameters. Unsupported constructs return
source-located diagnostics.

The validator checks identifiers and references, operand types, instruction
result types, calls, writes, returns, collection and aggregate operations,
terminators, and control-flow targets. SSA temporary uses must be defined in
the same block before use or be dominated by their defining block. Local
initialization is checked with a must-analysis over CFG predecessors, including
joins. Iterator operations are explicit IR instructions for a future backend.
There is no bytecode or execution engine.
