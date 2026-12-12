# Compile errors a Rails habit produces (XA, D1847)

`loco-orm/tests/ui/xa_*.rs` are the probes: each is one Rails-shaped mistake. `before` is the first error line on rustc 1.98 at the start of D1847, `after` the same line now. A row marked = was already clear or has no hook (a missing field or associated function cannot carry a message).

| probe | mistake | before | after |
|---|---|---|---|
| xa_01 | `where("title = 'x'")` (text condition) | `error[E0277]: the trait bound `&str: loco_orm::expr::IntoCond<Post, _>` is not satisfied` | `error[E0277]: `&str` is not a condition over `Post`` |
| xa_02 | `Post.find_by_title("x")` (dynamic finder) | `error[E0599]: no associated function or constant named `find_by_title` found for struct `Post` in the current scope` | `error[E0599]: no associated function or constant named `find_by_title` found for struct `Post` in the current scope (=)` |
| xa_03 | `Post.where(id: 1)` with an integer for an `Id` | `error[E0277]: column `post::id` is `Id<Post>`; it cannot be compared with `{integer}`` | `error[E0277]: column `post::id` is `Id<Post>`; it cannot be compared with `{integer}` (=)` |
| xa_04 | `Post.find("abc")` | `error[E0277]: the trait bound `loco_orm::Id<Post>: From<&str>` is not satisfied` | `error[E0277]: the trait bound `loco_orm::Id<Post>: From<&str>` is not satisfied (=)` |
| xa_05 | `title: nil` on a NOT NULL column | `error[E0277]: column `post::title` is `std::string::String` and NOT NULL; it cannot take `Option<std::string::String>`` | `error[E0277]: column `post::title` is `std::string::String` and NOT NULL; it cannot take `Option<std::string::String>` (=)` |
| xa_06 | create without a required column | `error[E0277]: cannot create `Post`: required column `post::user_id` (`Id<User>`) is not set` | `error[E0277]: cannot create `Post`: required column `post::user_id` (`Id<User>`) is not set (=)` |
| xa_07 | `post.comments` as a field (lazy association) | `error[E0609]: no field `comments` on type `Post`` | `error[E0609]: no field `comments` on type `Post` (=)` |
| xa_08 | forgetting `.await` | `error[E0609]: no field `title` on type `impl Future<Output = Result<Post, loco_orm::Error>> + Send`` | `error[E0609]: no field `title` on type `impl Future<Output = Result<Post, loco_orm::Error>> + Send` (=)` |
| xa_09 | `post.title = ..; post.save` | `error[E0599]: no method named `save` found for struct `Post` in the current scope` | `error[E0277]: a record has no `save`: it is a value, and a change is a statement` |
| xa_10 | `post.update(db)` with nothing to change | `error[E0599]: no method named `update` found for struct `Post` in the current scope` | `error[E0277]: a record has no `update(db)`: say what changes first` |
| xa_11 | `Post.all` with no executor | `error[E0061]: this function takes 1 argument but 0 arguments were supplied` | `error[E0061]: this function takes 1 argument but 0 arguments were supplied (=)` |
| xa_12 | `order("title")` | `error[E0277]: `&str` cannot order a `Post` query` | `error[E0277]: `&str` cannot order a `Post` query (=)` |
| xa_13 | `includes("comments")` | `error[E0277]: the trait bound `&str: Relation` is not satisfied` | `error[E0277]: `&str` is not a relation` |
| xa_14 | `joins("comments")` | `error[E0277]: the trait bound `&str: Relation` is not satisfied` | `error[E0277]: `&str` is not a relation` |
| xa_15 | `Post.destroy_all` | `error[E0599]: no associated function or constant named `destroy_all` found for struct `Post` in the current scope` | `error[E0277]: `destroy_all` is not a method of the model` |
| xa_16 | `Post.pluck("title")` | `error[E0599]: no method named `pluck` found for struct `Query<M, S, L>` in the current scope` | `error[E0277]: `pluck` takes no column name text here` |
| xa_17 | `transaction { sync block }` | `error[E0277]: `Result<(), loco_orm::Error>` is not a future` | `error[E0277]: `Result<(), loco_orm::Error>` is not a future (=)` |
| xa_18 | `let tx = db.begin();` (no `.await`) | `error[E0277]: the trait bound `impl Future<Output = Result<loco_orm::Transaction<'_>, loco_orm::Error>>: loco_orm::Executor` is not satisfied` | `error[E0277]: `impl Future<Output = Result<loco_orm::Transaction<'_>, loco_orm::Error>>` is not something statements can run on` |
| xa_19 | `where(..).update_all` | `error[E0599]: no method named `update_all` found for struct `Query<M, S, L>` in the current scope` | `error[E0277]: a query has no `update_all(db)`: say what to set` |
| xa_20 | `has_many` with no inverse column | `error[E0599]: no associated function or constant named `owner_id` found for struct `Item` in the current scope` | `error[E0599]: no associated function or constant named `owner_id` found for struct `Item` in the current scope (=)` |
| xa_21 | assign a readonly column | `error[E0599]: no method named `code` found for struct `ProductChanges<T>` in the current scope` | `error[E0599]: no method named `code` found for struct `ProductChanges<T>` in the current scope (=)` |

Hooks: `#[diagnostic::on_unimplemented]` on `IntoCond`, `Relation` and `Executor`; `loco_orm::model::hints` (`RailsMethods`, `QueryMethods`) gives `save`, `update(db)`, `destroy_all`, `pluck(text)` and `update_all` on a query a method that resolves and fails on a bound whose message names the Loco form. A missing field (`post.comments`) and a missing associated function (`find_by_title`) cannot carry a hint: rustc has no hook for them. `sa_upsert_set_then_update.stderr` gained candidate-method noise from the shims; its first error line is unchanged.
