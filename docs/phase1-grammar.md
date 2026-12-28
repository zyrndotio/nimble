# Phase 1 grammar

## Supported
`module`, `use ... as`, `public`/`private`, `const`/`let`/`var`, `fn` (with generics),
`type`, `enum` (with payloads), `&T`/`&mut T`, `give`, `when`/`otherwise [when]`,
`while`, `each ... in`, assignment, calls, fields, indexing, `?`, list/map/struct
literals, ranges, string interpolation, character literals, comments.

## Not yet supported (rejected with an error)
`system state derive rule on emit event output run match async await spawn unsafe`
and lifetime annotations.

## Provisional decisions (not in LDS 0.1.0; need approval)
1. A new line ends a statement, except inside `()` `[]`, after a trailing operator,
   or before a leading `.`.
2. Logical operators are `&&`, `||`, `!`. `%` is remainder.
3. Precedence, lowest first: `..`, `||`, `&&`, comparisons (no chaining), `+ -`,
   `* / %`, unary, postfix.
4. In `when`/`while`/`each` headers `{` opens the body; parenthesize struct literals.
5. `\{` and `\}` write literal braces in strings.
6. `otherwise when` chains conditions.
7. Reserved words cannot be used as names, including `state`, `output`, `run`, `on`.
8. `name<T>(...)` is a generic call; this wins over reading it as comparisons.
9. Every file starts with `module`; all `use` lines precede other declarations.
10. Limits: nesting 64, operators or postfix steps per chain 256.

## Open questions
- Is `1..10` inclusive of 10?
- Are module-level `var` bindings (LDS 17.2) allowed? They are shared mutable state.
- Must `console` be imported? LDS 17.2 and 17.3 use it without `use`.
- How are lifetimes written, given `'a'` is a character literal?
