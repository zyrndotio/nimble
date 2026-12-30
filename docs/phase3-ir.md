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
Mutable field and list/array element assignment lowers to `StorePlace`, which
preserves a root plus field/index projections through validation and bytecode
generation. Stores require an initialized mutable local/global root or a valid
mutable reference; direct parameter assignment and map index assignment remain
unsupported. Interpolated strings and global initializers beyond constants
remain unsupported. Borrowing is limited to locals and parameters. Unsupported
constructs return source-located diagnostics.

The validator checks identifiers and references, operand types, instruction
result types, calls, writes, returns, collection and aggregate operations,
terminators, and control-flow targets. SSA temporary uses must be defined in
the same block before use or be dominated by their defining block. Local
initialization is checked with a must-analysis over CFG predecessors, including
joins. Iterator operations are explicit IR instructions. Phase 4 implements
bytecode generation, verification, and VM execution for the supported subset;
see [the Phase 4 architecture](phase4-bytecode.md). Unsupported IR operations
still produce source-located diagnostics rather than being silently skipped.
