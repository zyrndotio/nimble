# Phase 5: Ownership and borrowing

## Compiler pass

Ownership analysis runs after the existing semantic checker has resolved names
and types. It consumes the AST together with `AnalysisInfo`, using declaration
spans as stable local identities. It does not repeat type inference or name
resolution. `nimble check`, IR compilation, bytecode compilation, and VM runs
all use this check through the shared semantic entry point.

The pass tracks each local's live, moved, or maybe-moved state and the source
location of its last move. It tracks loans by referent declaration and borrower
binding. Conditional branches analyze independent copies of state and join
them conservatively. A value is live after a join only when it is live on both
continuing paths; reinitializing it on each path restores a live state. Loops
iterate the state transfer to a fixed point, including the back edge and the
zero-iteration path. Early-returning branches do not contribute a continuing
state.

## Initial ownership rules

`Integer`, `Float`, `Boolean`, `Character`, `Unit`, integer ranges, and shared
references (`&T`) are Copy in this initial model. `Text`, lists, maps, arrays,
structs, enums, and mutable references (`&mut T`) are Move-only. Copy values may
be read repeatedly. Reading a Move-only local in a
value context transfers it; later reads, moves, or borrows are errors until a
mutable binding is assigned a new value. Assignment to a moved mutable binding
reinitializes it. Function arguments transfer Move-only values to the callee;
returning one transfers it to the caller. `console.write` borrows its display
argument and does not consume it.

Aggregate ownership is conservative. Moving a non-Copy field or indexed value
moves the containing local as a whole; partial moves are not represented. A
non-Copy element cannot be extracted through a reference. Struct and collection
construction transfer their owned inputs. Iterating a Move-only collection
consumes it; iteration over Copy element types is supported.

## Borrowing and lifetimes

`&T` permits multiple shared loans. `&mut T` permits an exclusive loan. While
shared loans are active, direct writes, mutable borrows, and moves are rejected.
While an exclusive loan is active, direct reads, writes, moves, and new borrows
are rejected. Access through the reference that owns the loan is permitted,
subject to the existing type check that prevents writes through `&T`.

Borrowed references stored in local bindings live to the end of their lexical
scope. This is intentionally conservative: the first implementation does not
end a loan at its last textual use. Inner-scope loans end at that scope's exit.
The checker rejects a reference binding that would outlive a local referent.
Direct references may be passed to functions. A function may return a direct
reference parameter; the compiler records that parameter relation for the
caller's lifetime check. Returning a reference to a local is rejected.

References nested in aggregates or collection types, references in global
storage, and reference-returning calls whose returned parameter cannot be
identified are rejected. Lifetimes remain inferred; there is no lifetime
annotation syntax.

## Initialization, cleanup, and runtime

Every current Nimble local declaration requires an initializer, so there is no
uninitialized-local syntax yet. The ownership pass tracks move state and
reinitialization; the IR validator independently checks definite initialization
for its lowered locals.

This phase does not add Nimble destructors or deterministic scope destruction.
The current VM stores aggregate values in Rust-owned frame/register/local slots;
Rust drops those values when the host values/frames are dropped. That behavior
is an implementation detail, not a Nimble resource-lifetime guarantee. Explicit
cleanup instructions and destructor semantics remain future work.

## Diagnostics and known limits

Ownership diagnostics are type-category diagnostics with the invalid use span,
the originating move/borrow/declaration as a note when available, and a
suggestion where practical. The analyzer relies on semantically valid input and
is run only after ordinary type errors are clear.

Known limits are explicit: partial moves are whole-value moves; reference
lifetimes are lexical for local bindings; references cannot be stored in
aggregates or globals; global ownership transfer is not supported; mutable
references cannot be copied into another binding; and uninitialized declarations
are not part of the current grammar. These restrictions are enforced rather
than silently accepted. The VM's existing reference representation is not a
borrow checker and does not independently enforce static ownership.

Phase 5 does not implement destructors, a new allocator, runtime borrow checks,
relationship behavior, reactive updates, async execution, or a native backend.
