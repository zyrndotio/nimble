# Phase 5: Ownership and borrowing

Nimble's ownership checks are a compiler-enforced safety layer. A value has
one owner unless its type is Copy; moving transfers that ownership. Borrows
provide temporary access without transferring ownership. These rules currently
apply to the compiler's supported source pipeline; they do not define resource
destruction or runtime borrow checking.

## Analysis and identity

Ownership analysis runs only after semantic analysis succeeds. It consumes the
AST together with `AnalysisInfo`, using resolved declaration spans as local
identities and semantic expression types as type facts. It does not resolve
names or infer types again. Each function is checked with local state for
initialization/moves, partial struct-field moves, and active loans.

Branch bodies are checked from cloned incoming states. Joins preserve a move
when every continuing path moves the value and mark it maybe-moved when only
some paths do. Reinitialization on every path restores availability. Loops
include the zero-iteration path and iterate their state transfer over the back
edge. This applies to both `while` and `each`, so moves and loans in one
iteration are visible to the next. Early-returning paths do not join a
continuing path.

An `each` over a range with literal bounds where the start is not below the
end (such as `0..0` or `5..2`) never runs. Its body is still checked, but
contributes no moves, loans, or reference uses to the code around it. Other
ranges, including a range held in a local, are assumed to possibly run zero or
more times. A literally nonempty range is treated the same way, so a move in
its body is reported as "may have been moved".
If a reference local has different referents on incoming paths, its joined
state is marked ambiguous and later use is rejected until it is assigned a
known referent again.

## Copy and move-only types

The current Copy types are `Integer`, `Float`, `Boolean`, `Character`, `Unit`,
`Range<T>` when `T` is Copy, and shared references `&T`. These values may be
read repeatedly. `Text`, lists, maps, arrays, structs, enums, and mutable
references `&mut T` are Move-only. No user-defined Copy trait exists.

Using a Move-only local in a value context transfers it. A moved local cannot
be read, borrowed, or moved again. Assigning a complete new value to a mutable
local reinitializes it. Function parameters of Move-only types take ownership;
returning an owned value transfers it to the caller. `console.write` borrows
its argument for the call and does not consume it.

Struct fields are tracked independently when reached through a local struct
place. Moving a non-Copy field leaves unrelated fields available. Reading the
moved field again is rejected. Using the containing struct, or a nested
aggregate that contains a moved field, as a whole is rejected as incomplete.
Assigning the moved field restores that field; assigning the whole mutable
local restores the complete aggregate. Nested named struct fields are
supported. Enum values remain whole-value moves because the active variant
payload is not represented in the ownership state. Dynamic collection/array
indices also remain whole-value ownership places because an index expression
is not a stable element identity. Moving a non-Copy value through a reference
is rejected.

Mutable struct-field stores and list/array element stores are lowered through
typed IR `StorePlace` operations. A place has a local, parameter, global, or
mutable-reference root and explicit field/index projections. IR validation
checks root mutability, struct fields, integer index type, collection element
type, and stored value type. Bytecode preserves the projection structure and
verifies its operands and roots before execution. The VM updates the selected
slot and returns a source-located runtime error if an index is negative or
outside the current list/array. Nested struct fields and field/index
combinations work where their root is a supported mutable place. Map index
assignment remains rejected: Nimble has not specified whether the syntax
inserts a missing key or replaces an existing one, so the VM does not guess.

```nimble
type Person { name: Text, age: Integer }

fn main() {
    var person = Person { name: "Ari", age: 12 }
    let name = person.name
    console.write(person.age)  # valid: the age field is unaffected
    person.name = "Bea"       # valid: reinitializes the moved field
    person.age = 13           # valid: writes another mutable field
    console.write(person.name)
}
```

Using `person` as a whole value between the move and reinitialization is an
error. So is a second read of `person.name` before it is restored.

Lists and arrays support replacement of an existing element through a mutable
place:

```nimble
fn main() {
    var values: List<Integer> = [2, 3]
    values[1] = 5
    console.write(values[1])
}
```

The index must be an `Integer`; the value must match the element type. A
negative or out-of-range index is a runtime error with the assignment's source
location. Map index assignment is currently rejected because the language has
not defined insertion versus replacement behavior.

## Borrowing and lifetimes

`&T` creates a shared loan. Several shared loans may coexist, and they prevent
direct mutation or moving of the referent. `&mut T` creates an exclusive loan;
it conflicts with every other loan and with direct access that could alias it.
Access through the reference that owns a loan is permitted. The existing type
checker independently disallows writes through `&T`. Mutable references are
Move-only and cannot be aliased by copying or assigning the reference.

The compiler computes reference liveness backward over the supported
structured control flow. Each statement records reference locals live before
and after it. A loan remains active while its holder is live, including when
that reference is used to derive another live reference. Once the last
reachable use has passed, the associated loan expires. The loan is still
active during the statement containing its last use.

Branch liveness unions the references needed by each reachable successor.
Before analyzing a branch body, the checker prunes loans that are dead on that
specific branch. A use on one branch therefore does not keep a loan active on
an unrelated branch, while a use after the join keeps it live on every
continuing path. Early-return paths contribute their own uses but do not make
loans live on a continuing path. If a reference has different possible
referents at a join, its origin is marked ambiguous and later use is rejected
until it is assigned a known referent.

Loop liveness iterates the body/back-edge transfer to a fixed point, including
uses in the loop condition, and retains the zero-iteration exit path. The
ownership-state loop also iterates until equivalent states are reached; if a
repeated non-equivalent state is detected, analysis reports a diagnostic
rather than silently accepting the loop. This analysis does not use
source-order last-use guesses.

Each active loan stores its referent declaration, shared/mutable kind,
creation span, borrower binding (when stored), and parent reference binding
for derived borrows. The creation span and holder distinguish static loan
sites; a loop iteration reuses its static site in the dataflow state. A live
derived reference keeps the parent reference's loan active transitively.

Lexical scopes remain a separate lifetime boundary. A reference stored in a
longer-lived local is rejected when its referent leaves scope even if the
reference happens to be dead at that point. This keeps assignment and
reference escape rules stable independently of whether a later optimization
could erase the dead value.

References can be passed as direct function parameters. A function can return
a direct reference parameter when all its reference return paths identify the
same parameter; this relation is checked at call sites. Returning a reference
to a local or to a temporary is rejected. Global reference storage and
references nested in structs, enum payloads, arrays, lists, maps, or ranges
remain prohibited. This avoids an incomplete lifetime model where aggregate
mutation, replacement, or collection reallocation could invalidate a stored
reference. Globals have no caller-owned lifetime to tie a reference to, so
global references remain prohibited.

```nimble
fn identity(value: &Integer) -> &Integer {
    give value
}

fn main() {
    var number = 7
    let view = identity(&number)
    console.write(*view)
}
```

After a last use, direct access is permitted in the same scope:

```nimble
fn main() {
    var number = 7
    let view = &number
    console.write(*view)
    number = 8
}
```

If `view` is used after the assignment, the assignment is rejected because
the shared loan is still live:

```nimble
fn main() {
    var number = 7
    let view = &number
    number = 8
    console.write(*view)  # error: shared borrow is still needed
}
```

Returning `&local`, storing it in an aggregate, or keeping a reference past
the referent's lexical scope is rejected. Lifetime annotations are not part of
the language syntax.

## Initialization

Every local binding currently requires an initializer. There is no
uninitialized-local syntax, so the analyzer begins each binding in the
initialized state and tracks subsequent moves and reinitialization. This
avoids adding a new declaration form before definite-initialization behavior
is specified across branch joins, early returns, and loops. If uninitialized
locals are introduced later, they must use a distinct `Uninitialized` state
and be accepted only when every reaching path initializes the value before
read. Moved values must not count as initialized.

Projected assignment does not introduce uninitialized declarations. Writing a
field or collection element first requires the containing local to be
initialized. A moved field can be restored directly without invalidating
unrelated fields; until it is restored, using the whole aggregate is still
rejected. For dynamic indices, ownership remains collection-wide because the
checker cannot prove a stable element identity across mutation.

## Cleanup and destruction

Nimble does not currently specify deterministic destruction, user-defined
destructors, or scope cleanup instructions. Rust drops the VM's internal host
values when their host containers are dropped, but that is not a Nimble
resource-lifetime promise and must not be relied on by Nimble programs.

The design direction for a future cleanup phase is lexical cleanup in reverse
initialization order on normal scope exit, early return, and loop exit. A
partially moved struct would clean up only its still-owned fields, and cleanup
would not access moved fields. User-defined destructors should remain deferred
until their effects, panic behavior, and interaction with borrowing can be
specified. No cleanup guarantee is made until the compiler and VM implement
and test these paths explicitly.

## Compiler and VM boundary

Source compilation invokes ownership analysis before IR lowering, bytecode
generation, or VM execution. Therefore programs accepted through `check`,
`ir`, `bytecode`, and `run` share the same static ownership gate. IR and
bytecode validators check their own structural and type invariants. The VM is
not a borrow checker and does not independently reconstruct source ownership
state; callers must not treat arbitrary hand-built IR/bytecode as having passed
source ownership analysis. Runtime values are Rust-owned implementation
objects, not a specification of Nimble's future ownership representation.

## Diagnostics and remaining limits

Ownership diagnostics identify the invalid operation, point back to a move or
active borrow when available, explain the conflict, and suggest a repair.
Current deliberate restrictions are:

- enum payloads and dynamic collection/array elements are not partially moved;
- map index assignment is rejected until insertion/replacement semantics are
  specified;
- projected stores require an initialized mutable local/global or a valid
  mutable reference; direct parameter assignment is not supported;
- list/array bounds are checked at runtime because an index may be dynamic;
- last-use precision applies to local reference loans, while storing a
  reference beyond the referent's lexical scope remains rejected;
- borrowing global storage is unsupported, including a field or index
  projection rooted in a global;
- references cannot be stored in aggregates, collections, or globals;
- reference-return summaries support one identifiable direct reference
  parameter, not arbitrary relationships between inputs and outputs;
- local bindings cannot be declared without an initializer;
- Nimble-level deterministic cleanup and destructors are not implemented.

Unsupported ownership cases are diagnosed rather than treated as safe. Phase 5
does not implement runtime borrow checks, relationship behavior, reactive
updates, async execution, or a native backend.
