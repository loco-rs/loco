# V2 strict clippy lints (deferred)

Source: `verify.sh unit --through V2 --strict` at 0ba5714e plus the loco-inflector fix (cc28ec76), which was the only thing fixed. Deduplicated by (message, file, line, column); the two clippy invocations print each error twice.

Total distinct located errors: 230

## By lint

| count | message |
|---|---|
| 46 | pub(crate) function inside private module |
| 31 | use Option::map_or_else instead of an if let/else |
| 21 | you seem to be trying to use `match` for destructuring a single pattern. Consider using `if let` |
| 21 | usage of wildcard import |
| 15 | pub(crate) struct inside private module |
| 11 | used `unwrap()` on a `Result` value |
| 8 | first doc comment paragraph is too long |
| 7 | the following explicit lifetimes could be elided: 'a |
| 6 | this argument is passed by value, but not consumed in the function body |
| 5 | consider adding a `;` to the last statement for consistent formatting |
| 5 | pub(crate) enum inside private module |
| 4 | binding's name is too similar to existing binding |
| 4 | used `expect()` on an `Option` value |
| 4 | `match` on a boolean expression |
| 3 | item in documentation is missing backticks |
| 3 | implicit borrow as raw pointer |
| 3 | casting `usize` to `i32` may truncate the value on targets with 64-bit wide pointers |
| 3 | casting `usize` to `i32` may wrap around the value on targets with 32-bit wide pointers |
| 3 | pub(crate) constant inside private module |
| 2 | hidden lifetime parameters in types are deprecated |
| 2 | this could be a `const fn` |
| 2 | `if _ { .. } else { .. }` is an expression |
| 2 | used `expect()` on a `Result` value |
| 2 | used `unwrap_err()` on a `Result` value |
| 1 | unnested or-patterns |
| 1 | code link adjacent to code text |
| 1 | this function could have a `#[must_use]` attribute |
| 1 | temporary with significant `Drop` can be early dropped |
| 1 | some fields in `ReadConn` are not safe to be sent to another thread |
| 1 | casting `i32` to `u8` may truncate the value |
| 1 | unused `self` argument |
| 1 | these match arms have identical bodies |
| 1 | used `unwrap()` on an `Option` value |
| 1 | avoid using `collect()` when not needed |
| 1 | you seem to be trying to use `match` for an equality check. Consider using `if` |
| 1 | implicitly cloning a `String` by calling `to_string` on its dereferenced type |
| 1 | this `else { if .. }` block can be collapsed |
| 1 | redundant closure |
| 1 | it is more concise to loop over references to containers instead of using explicit iteration methods |
| 1 | variables can be used directly in the `format!` string |
| 1 | all if blocks contain the same code at the start |

## By file

| count | file |
|---|---|
| 33 | `loco-orm-macros/src/gen_relations.rs` |
| 31 | `loco-orm-macros/src/field_info.rs` |
| 25 | `loco-orm-macros/src/lib.rs` |
| 23 | `loco-orm-macros/src/enums.rs` |
| 15 | `loco-orm-macros/src/field_parse.rs` |
| 14 | `loco-orm-macros/src/gen_model.rs` |
| 14 | `loco-orm-macros/src/args.rs` |
| 13 | `loco-orm-sqlite-ffi/src/direct.rs` |
| 11 | `loco-orm-macros/src/relation_parse.rs` |
| 7 | `loco-orm-macros/src/model.rs` |
| 6 | `loco-orm-macros/src/row.rs` |
| 6 | `loco-orm-macros/src/gen_shape.rs` |
| 5 | `loco-orm-macros/src/gen_parts.rs` |
| 5 | `loco-orm-macros/src/scopes.rs` |
| 4 | `loco-orm-macros/src/gen_consts.rs` |
| 4 | `loco-orm-macros/src/gen_module.rs` |
| 3 | `loco-orm-sqlite-ffi/src/interrupt.rs` |
| 3 | `loco-orm-macros/src/terminals.rs` |
| 2 | `loco-orm-sqlite-ffi/src/strict.rs` |
| 2 | `loco-orm-macros/src/gen_changes.rs` |
| 2 | `loco-orm-macros/src/static_sql.rs` |
| 1 | `loco-orm-sqlite-ffi/src/lib.rs` |
| 1 | `loco-orm-macros/src/inline_fns.rs` |
