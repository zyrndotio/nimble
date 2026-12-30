# Phase 2 semantics

`nimble check` parses a file, resolves every name and type checks it, then runs
the Phase 5 ownership and borrowing analysis. Nothing is run by `check`.

## Types

| Type | Notes |
|---|---|
| `Integer` | signed 64-bit |
| `Float` | 64-bit |
| `Boolean`, `Text` | |
| `Character` | the type of `'a'` |
| `Unit` | the result of a function with no `->` |
| `List<T>` | any length; what `[..]` infers to |
| `Array<T, N>` | exactly `N` elements; needs an annotation |
| `Map<K, V>` | `K` is `Integer`, `Boolean`, `Text` or `Character` |
| `&T`, `&mut T` | references |
| `type`, `enum` | may be generic; variants are written `Enum.Variant(..)` |

A range `a..b` has `Integer` bounds and can be iterated. Its type cannot be written.

## Conversion rules

**There are no implicit conversions.** A value is accepted only where exactly its
type is expected.

- `Integer` and `Float` never mix, in either direction, including literals.
- Nothing converts to `Boolean`; conditions must already be `Boolean`.
- Nothing converts to `Text`. Interpolation (`"{x}"`) formats `Integer`, `Float`,
  `Boolean`, `Text` and `Character` explicitly.
- `&mut T` does not convert to `&T`, and `T` does not borrow or dereference itself.
- The one convenience: field access and indexing look through references.

Explicit casts do not exist yet.

## Operators

| Operators | Operands | Result |
|---|---|---|
| `+ - * / %` | two `Integer` or two `Float` | the same |
| unary `-` | `Integer` or `Float` | the same |
| `< <= > >=` | two `Integer`, `Float` or `Character` | `Boolean` |
| `== !=` | two of one primitive type, or one enum without payloads | `Boolean` |
| `&& \|\| !` | `Boolean` | `Boolean` |

## Scopes and names

- Module-level functions, types, ordinary values, graph cells and imports share one namespace and may
  be used before they are declared. Cyclic value definitions are rejected,
  including cycles through function calls.
- A function's parameters and the top level of its body are one scope.
- A nested block may shadow an outer name. Redeclaring in the same scope is an error.
- Locals are visible only after their declaration.

## Mutability

Only `var` bindings, their fields and elements, and places behind `&mut` can be
assigned or borrowed with `&mut`. Anything reached through `&` is read-only.

## Relationship cells (Phase 6)

`state name: Type = literal` declares VM-owned mutable source data. Change it only
with `update name = expression`; ordinary assignment and borrowing do not expose
graph cells as storage places. `derive name: Type depends (inputs) = expression`
declares a read-only derived value whose explicit dependency list may be empty.
Graph names are module-scoped and receive stable source-order IDs.

A derived expression must read every graph cell through its declared dependency
list. It may call user functions only when the compiler proves them pure and the
IR and bytecode verifiers independently confirm that proof. Helpers cannot read
graph cells or mutable ordinary globals, write, borrow, call builtins, or hide an
impure callee; direct graph reads remain in the derive expression. The source
checker also conservatively rejects all ordinary global reads, including
immutable values, and helper assignment statements. State initializers
must be literal constants. A source update evaluates its right-hand side first,
commits the owned value, and invalidates all transitive derived dependents. Dirty
derived values recompute synchronously and lazily on read; successful results are
cached per VM, while failures leave the value dirty. Dependency traversal and
normal bytecode execution share the VM fuel budget. The graph and cache persist
for one VM instance and are isolated from other VMs. Automatic dependency
tracking, observers, asynchronous work, and mutable projections are not
implemented; see [Phase 6/7 limitations](phase6-rop.md).

## Inference

Inference is local to one function or initializer and runs top to bottom.
Parameter and field types are always written; a missing `->` means `Unit`.
Generic arguments are inferred, or written as `name<Integer>(..)`. A generic
value inside its declaration supports no operators. An operation that needs a
type that is not known yet (such as `-x` or printing `x`) asks for an annotation,
even if a later line would settle it.

## Returns

A function with a result type must `give` on every path. A `when` counts if both
branches give; `while true` never falls through (there is no `break`).

## Modules

Only `standard.console` exists, with `write(value)` for one displayable value.
Importing anything else is an error.

## Provisional decisions (need approval)

1. The names `Character`, `Unit`, `List`, and `Integer` being 64-bit.
2. Variants are qualified (`State.On`); there is no bare form.
3. Shadowing is allowed in nested blocks only.
4. Module-level `var` is still accepted (an open question from Phase 1).
5. Field and index access look through references.
6. `standard.console.write` is the only built-in function.

## Not supported

- `?` is rejected: there are no `Result` or `Option` built-ins.
- No methods, function values, pattern matching or enum payload access.
- Only one file is checked at a time.
- An expression nested more than 2000 operations deep is rejected.
