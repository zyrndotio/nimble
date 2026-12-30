# Phase 4: Bytecode and Virtual Machine

## Execution pipeline

The CLI compiles source through lexing, parsing, semantic analysis, typed IR
lowering, IR validation, bytecode generation, bytecode validation, and VM
execution. The generator accepts only the Phase 3 IR and reports unsupported IR
operations as diagnostics. The bytecode is an in-memory Rust data structure;
there is no persisted binary format yet.

## Bytecode representation

A module contains a deterministic constant pool, functions, globals, and type
declarations. Functions have stable numeric IDs, signatures, local/register
metadata, block entry PCs, source spans, and located instructions. Registers
hold temporary results, locals are explicitly read and written, and operands
may refer to constants, registers, locals, parameters, or globals.

Instructions cover constant loading and movement; local/global storage;
integer/float arithmetic, comparisons, boolean operations, and negation;
function and `console.write` calls; struct and enum construction; field reads;
lists, maps, indexing, ranges and iterator steps; references and dereferences;
branches; and returns. The VM implements the generated operations in this
subset. Conversion instructions are emitted only for conversions the IR has
already validated; unsupported IR kinds fail generation.

## Translation and verification

The generator first validates IR, assigns each IR block a bytecode PC range,
then translates instructions and terminators. Branches point to the first PC
of a target block. Constants are interned in first-use order, and functions,
globals, fields, and block order follow deterministic IR order.

The verifier checks identifier uniqueness, block boundaries, jump targets,
constant/global/local/register references, call targets and arities, terminator
placement, register definitions and dominance, and key operation, call, and
return types. Verification runs at generation and again when constructing a VM,
so hand-built bytecode is checked too. Diagnostics carry source spans wherever
an instruction came from source.

## VM and runtime values

The VM uses a dispatch loop over verified bytecode. Each call frame owns its
register slots, locals, parameters, current PC, and return destination. Calls
push frames; returns pop them and transfer the result into the caller. Recursive
calls are supported. Configurable instruction fuel and maximum call depth bound
execution. `Config::max_total_frame_slots` bounds the combined register, local,
and parameter slots across active frames (default: 1,048,576), with the check
performed before frame-vector allocation and call-argument cloning.
`Config::max_output_bytes` bounds total UTF-8 bytes appended by `console.write`
across a VM instance (default: 1 MiB). A write that would exceed the remaining
budget fails with a source-located runtime error and does not append a partial
value. Runtime errors include source locations when available.

Runtime values include unit, booleans, integers, floats, characters, text,
structs, enum variants, lists, maps, ranges, and frame-scoped references.
Aggregate values are currently owned Rust values and are cloned in operations
that copy a value. This is an initial execution model only: it does not enforce
Nimble ownership or borrowing rules. References cannot safely outlive their
frame. `console.write` appends display text to VM output subject to the configured
output budget; the CLI writes that output to stdout after successful execution.
Frame-slot and output limits do not bound aggregate value sizes, all heap use,
source/module size, or all host work, so the VM is not a general-purpose sandbox.

## Supported examples

`examples/hello.nimble`, `arithmetic.nimble`, `flow.nimble`, `recursion.nimble`,
and `ir.nimble` execute through the VM. They cover builtin output, arithmetic,
boolean operations, branches, loops, direct/nested/recursive calls, and the
current struct, enum, list/map, indexing, and reference subset.

## Limitations and later phases

There is no binary bytecode serialization, external bytecode loader, optimizer,
garbage collector, async execution, or native backend. Phase 6 adds a statically
declared ROP graph with explicit dependencies, lazy caching, and invalidation;
Phase 7 allows verified pure helper calls in derives. Dynamic dependency
capture and mutable projections remain future work; see
[`phase6-rop.md`](phase6-rop.md). Static ownership checks are described in
`phase5-ownership.md`; the VM itself does not enforce borrow rules. Runtime map
storage is a deterministic linear list of key/value pairs rather than a hash
table. Iterator lowering currently covers the checked range/list subset. These
constraints are explicit; unsupported IR is not skipped.
