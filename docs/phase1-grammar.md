# Phase 1 grammar

## Supported
`module`, `use ... as`, `public`/`private`, `const`/`let`/`var`, `fn` (with generics),
`type`, `enum` (with payloads), `&T`/`&mut T`, `give`, `when`/`otherwise [when]`,
`while`, `each ... in`, module-level `state`/`derive`, `depends (...)`, `update`,
assignment, calls, fields, indexing, list/map/struct
literals, ranges, string interpolation, character literals, comments.

## Not yet supported (rejected with an error)
`?` propagation (there are no `Result` or `Option` built-ins), `system rule on emit
event output run match async await spawn unsafe`, and lifetime annotations.
Relationship cells are described in [Phase 6](phase6-rop.md).

## Provisional decisions (not in LDS 0.1.0; need approval)
1. A new line ends a statement, except inside `()` `[]`, after a trailing operator,
   or before a leading `.`.
2. Logical operators are `&&`, `||`, `!`. `%` is remainder.
3. Precedence, lowest first: `..`, `||`, `&&`, comparisons (no chaining), `+ -`,
   `* / %`, unary, postfix.
4. In `when`/`while`/`each` headers `{` opens the body; parenthesize struct literals.
5. `\{` and `\}` write literal braces in strings.
6. `otherwise when` chains conditions.
7. Reserved words cannot be used as names, including `output`, `run`, `on`. The
   ROP words `state`, `derive`, `depends`, and `update` are accepted as names in
   identifier positions; `update name = ...` is recognized as a statement form.
8. `name<T>(...)` is a generic call; this wins over reading it as comparisons.
9. Every file starts with `module`; all `use` lines precede other declarations.
10. Limits: nesting 64, operators or postfix steps per chain 256.

## ROP forms

```text
state_decl  := "state" IDENT ":" Type "=" literal
derive_decl := "derive" IDENT ":" Type "depends" "(" [ident_list] ")" "=" Expr
update_stmt := "update" IDENT "=" Expr
ident_list  := IDENT { "," IDENT } [","]
```

Dependencies are explicit and may be empty. See the [Phase 6 architecture](phase6-rop.md)
for name resolution, type/effect rules, and runtime behavior.

## Open questions
- Is `1..10` inclusive of 10?
- Are module-level `var` bindings (LDS 17.2) allowed? They are shared mutable state.
- Must `console` be imported? LDS 17.2 and 17.3 use it without `use`.
- How are lifetimes written, given `'a'` is a character literal?
