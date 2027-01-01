# Where answers differ from Rails

loco-orm does what Rails 8.1 does unless a page of this guide says otherwise. The list below is for someone who moves code from Rails:
calls that look the same and answer, or write, something else. What is only spelled differently is on the page of its topic.

## 602. Calls that answer or write something else

Reading:

- `left_joins(x).eager_load(x)` joins the relation once. Rails joins it twice, and a `sum` is multiplied by the number of its rows.
- When two relations read one table, a condition stays with the join it was written for. In Rails, a `where` on the table of a `left_joins` moves to the inner join of another relation added later.
- Write `joins_sql` text before a `left_joins` of a table the text also names. The other way round, the database refuses the statement; Rails gives the relation an alias.
- `limit` and `offset` on a `disable_joins` relation with an ordered link take a page of the ordered records. Rails applies `offset` before it orders them, and `limit` there answers an array.
- `distinct` with `eager_load` on such a relation is an error on PostgreSQL. Rails orders the records after it has read them.
- `merge` on a `disable_joins` relation cannot replace the condition that ties the records to their owner.
- A query keeps no rows: `first`, `take` or `all` on it a second time asks the database again. Rails answers from the relation it loaded, until `reload`. Keep
  the rows, or the `Loaded` that `load()` answers; to read them anew, load the query again.
- `find` on the base of a single-table family answers the base type, not the subtype.
- A raw query through a subtype fails with `Error::Decode` when it returns a row of another type. Rails answers the record.
- A migration does not empty the cache of a `Cached` handle, which may answer rows it read before. Rails runs both on one connection and the migration empties the cache.
- A `where` on an included table is a typed condition only after `eager_load` or `joins`. With `includes` it is text, with `references`.
- `select_partial` with `includes` does not load the relation: a `Partial` holds no relations. Rails loads it onto the records.
- A scope of a model takes and answers a plain `Query<Model>`. One that adds an `includes` or a join changes the type of the query, so it comes last in a chain.
- A model has no default scope from another model. Where a Rails subclass inherits one, name it on both models.
- `first_or_create` with values the validations refuse is `Err(Error::Validation(..))`. Rails answers the record, unsaved.
- A validation error holds the attribute, the kind and the options, not the record. Rails has `error.base`.
- The event of a background query is delivered on the thread that ran it. Rails keeps it for the thread that reads the relation.
- `reload` of a strict record forgets what was preloaded. Rails preloads it again; read the record with `find` and the same `includes(..)`.
- An `includes(..)` in the scope of an association reads the rows, and the records have an accessor for them only when the query names the include too.
- A condition on a table that the scope of an association `includes` is an error: the include is a read of its own there. Use `left_joins` in the scope.
- `joins_sql` text is written after all typed joins, and a typed join cannot name a table that only a text brings in.
- A selected expression named like a column does not replace it on the record. It is read beside the record, or in a partial record (`select_partial(expr.read_as(..))`), which carries no associations.
- A relation's `scope` adds no column. Where Rails writes `-> { select("posts.*, 1 as marker") }`, name the column where you read the relation, with `select` or `select_as`, or in a method of the model.
- The `includes` in a relation's `scope` is read when the relation is preloaded. `post.related(Post::tags)` answers plain tags: name what it loads there, `.includes(Tag::tagging)`.
- A `Preloader` reads every relation it is given. Rails leaves out a nested relation that the records already hold.
- `to_sql` writes a decimal without a fraction as `1`. Rails writes `1.0`. The databases take the two for the same number.

Declaring a model:

- A model has the columns, `#[transient]` attributes, aliases and enum bindings it declares itself. In Rails a subclass, also one of a
  single-table family, has those of its parent. Validations and callbacks are taken over with one line
  ([section 542](callbacks-and-validations.md#542-saved-changes-inherited-and-skipped-callbacks-destroy-order)).
- A method that `#[db_enum(.., on(..))]` generates cannot be defined again on the model: the compiler refuses the second one. Rails lets
  `def published!` call the generated one with `super`. Give yours a name of its own and call `set_published` in it, or write
  `instance_methods = false` and define them all yourself.

Writing a row:

- A record keeps its id and its values when the transaction it was written in rolls back. Rails puts them back. Ask the `Saved` of the write:
  `create_saved()` answers one, with `persisted()`, `new_record()` and `current_key()`.
- An update of a row that is gone is `Error::NotFound`, and so is `update_columns`. Rails' `update` answers `true`, and `update_columns` `false`.
- `upsert_all(..).returning()` through a subtype fails with `Error::Decode` when it meets a row of another type, and writes nothing. Rails updates the row.
- A blank value `set` on a new record for a `secure_token(initialize)` column stays: `new()` has made the token by then, and `set` comes after it. In Rails
  this is `user.token = ""` after `new`; a blank token given to `User.new(token: "")` itself is replaced there.
- `upsert_all` with `update_all_columns` answers a target given twice once.

- `#[belongs_to(author: Author)]` does not check that the author exists. Rails does, and says "Author must exist". Add `required` for the
  same check and message. Without it a foreign key in the database refuses the row with `Error::ForeignKeyViolation`, and without that key the row is stored.
- `belongs_to` infers a key of one column. Over a composite key write `foreign_key = (a, b)`; Rails infers it from the target's key.
- `build` through a nested `through` answers a record, and saving it is refused. Rails refuses the `build`.
- `dependent = delete` destroys each child with its callbacks, as `dependent: :destroy` does in Rails. Rails' `dependent: :delete_all` is `delete_all`.

Saving a `Graph`:

- `targets` lists the records nested directly under the graph's own record. In Rails the records nested below those can be read before the save too.
- The `before_add` and `after_add` callbacks of a record attached to a graph run when the save starts. Rails runs them when the record is built.
- Attached records are saved in the order you attached them. Rails uses the order in which the associations are declared.
- A stored record you attach is saved, with its callbacks and rules, even when it has no change of its own or its relation has no `autosave`. Rails leaves such a record out, and the new records under it.
- When a callback refuses a new `belongs_to` parent, the save fails with `Error::Aborted`. Rails saves the child without a parent.
- `before_save_in` runs before the validations. In a transaction of your own, what it wrote stays when the record is then refused.

Counters, touches and lock versions:

- A child does not carry its parent. `child.destroy()` moves the count of the parent and touches it, but not the parent's own `touch` parent; `post.assoc(Post::comments).destroy(&comment)`
  does all of it, with an `inverse_of`. Rails touches the grandparent when the parent happens to be loaded.
- A parent with callbacks, or with a `touch` parent of its own, is touched by each write. Rails touches it once, at the commit. Its lock version moves once in a transaction, as in Rails.
- A child touches its parent also when the same transaction saved that parent through another record. Rails then forgets the touch.
- Children taken out of a collection move every count they keep on its owner, also when the relation names no counter. Rails then leaves the count too high.
- A child removed by `delete_all` counts down on its other parents too. Rails leaves those counts too high.
- `counter_cache` with `active: false` on a column no `belongs_to` keeps is never moved. Rails lowers it when children leave.
- `post.assoc(Post::comments).delete(&comment)` leaves a comment of another post alone. Rails destroys it when the relation says `dependent: :destroy`.
- `create` on a `has_one` replaces the old record in the same transaction, so the owner is touched once. Rails saves the new record first and removes the old one after that commit.
- Emptying a collection that is empty writes nothing. Rails sends an update that moves the owner's lock version.
- A bulk insert stamps `created_at` and `updated_at` with the time of `clock::now()`. Rails takes it from the database (`CURRENT_TIMESTAMP`).
- `destroy_all` answers the records it destroyed. Rails also answers one that a `before_destroy` callback kept, and `destroyed?` on it is false.
- A `destroy` that is refused inside an open transaction puts every row back, also the children an earlier `dependent` relation had already removed. Rails leaves those children deleted.
- `dependent = restrict_with_error` and `restrict_with_exception` look at the rows. Rails looks at the counter column of the record in memory, so a wrong count can refuse the delete, or leave children without an owner.

Log events:

- The event of `on_statement` does not have the name of the prepared statement (Rails' `payload[:statement_name]`). PostgreSQL lists the names in `pg_prepared_statements`.

Connections:

- A statement on a PostgreSQL connection that was closed tries to connect until the checkout times out. Rails tries `connection_retries` times more, once by default.

## 603. Not in loco-orm

These parts of the Rails guides on Active Record have no counterpart:

| Rails | Instead |
|---|---|
| dynamic finders: `find_by_name("x")`, `find_by_name!` | `Post::find_by(Post::name.eq("x"))`, and `.await.required()?` for the second; see section 16 of [Querying](querying.md#16-dynamic-finders) |
| `extract_associated` | load the records and take the relation from each one |
| `after_commit` and the other callbacks on a model without a primary key | give the table a key, or register `tx.after_commit(..)` where you write |
| rules, callbacks and scopes of an abstract parent class | write them on each model; share the code as a function or a macro |
| `delegate` | a method of your own on the model |
| `new` and `create` with a block | set the values, then call `create()` |
| `invalid?` | `valid()` returns the errors as an `Err` |
| `automatic_scope_inversing` | name the inverse with `inverse_of` |
| `create_table .. options: "ENGINE=.."` | MySQL is not supported; for PostgreSQL, `t.options("..")` in the table |
| the generator option `primary_key_type: :uuid` | declare the key in the migration and the model |
| `remove_foreign_key :books` with nothing else, the first key found | name the table, `remove_foreign_key("books", "authors")`, or the column, `remove_foreign_key_on("books", "author_id")` |
| `migrations_paths` | one list of migrations for each database, in Rust |
| `payload[:statement_name]` | sqlx keeps the name of a prepared statement to itself; PostgreSQL lists them in `pg_prepared_statements` |
| `field_with_errors` | the errors of a field are in the form's data; the template marks them |
