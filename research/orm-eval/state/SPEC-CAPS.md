# SPEC-CAPS — Rails feature → loco-orm SPEC capability lookup

A lookup table for triage agents. It answers one question: **can a Rails ActiveRecord or
Arel test be written against `loco-orm/SPEC.md` as the SPEC stands?** It is not a design
document, and it does not replace the SPEC. When a row decides a test, cite the SPEC § it
names. When no row fits, read that § of the SPEC.

Basis: SPEC.md (F1 draft, with patches D54–D64), DECISIONS D61, the slug backlog in TRIAGE-T1c §3,
TRIAGE-T1d-1…4, and the slugs already in `loco-orm-conformance/manifest/**`.

## Triage rules (read first)

1. **`port` means the test can be written with the SPEC as written.** "Rails has it and it
   sounds ORM-shaped" is not enough. The row must be **IN**, or **PARTIAL** where the
   test touches only the part that is present.
2. **`compile-fail`**: a Rails runtime error that rustc rejects in loco-orm. This includes
   rollback-state restoration (`new_record?`/`id` reset after rollback, a record "frozen"
   after destroy). A record cannot escape a failed transaction closure (§7.2), and
   `delete(self)` consumes the record (§2.7).
3. **Allowed `na` reasons**, one example each:
   - **R02** dynamic finder / method_missing — `Post.find_by_title("x")`, `find_or_create_by_name`.
   - **R03** a string or hash condition is the subject — `where("title = ?", x)`, `where(title: "x")` when the test is about hash parsing, `select("posts.*")`.
   - **R04** runtime coercion, where no single expression can be made to fail — `where(id: "1abc")`, assigning `"12"` to an integer attribute.
   - **R07** ambient connection handling — `connected_to(role: :reading) { … }`, `while_preventing_writes`, `connection` per thread.
   - **R09** Ruby object protocol — `dup`, `freeze`, `respond_to?`, mocks/stubs, Enumerable blocks (`sum { }`), `Marshal`, internal transaction objects (`current_transaction`, `add_transaction_record`).
   - **R12** Arel node or manager internals, even when they emit SQL — `Arel::Nodes::Equality.new(..)`, `Arel::UpdateManager`, visitor dispatch.
   - **R15** an adapter outside SQLite/Postgres — MySQL index hints, `ENGINE=InnoDB`, Trilogy, `oid` (D58).
   - **R16** deprecated behaviour or a compatibility shim — `Migration[5.2]` compat layers, deprecation-warning tests.
   - **R17** Ruby-only with no typed equivalent — needs `decision = "D61"` and an `r17:` tag (e.g. `r17:strong-parameters` for `where(params)`).
   - **R19** a duplicate run of a shared module.
4. **Any other absent feature is `deferred(<slug>)`.** Use the slug in this table. A new
   slug is kebab-case and names the missing capability, not the test.

Legend. **IN** = expressible; the cell gives the SPEC § and the spelling.
**PART** = partly expressible; the cell says what is missing, and the slug covers the
missing part. **NOT** = absent; the last column gives the slug or the na reason.
`cf` = the Rails error case is compile-fail.
`Q` = a `Query<M>`. `db` = any executor. `tx` = a transaction.

---

## 1. Querying — finders, conditions, ordering, calculations, batches

| Rails | St | SPEC § / loco spelling, or what is missing | Slug / na |
|---|---|---|---|
| `find(id)` | IN | §2.7 `M::find(id, &db)` | |
| `find(id)` raises `RecordNotFound` | IN | §8 `Err(NotFound)` | |
| `find(id1, id2)`, `find([ids])` | IN | §2.7 `M::find_many(ids, &db)`, input order | |
| `find([])` (empty) | PART | `find_many` of empty input is not specified | |
| `find` on a composite key `find([a, b])` | IN | §2.2 `key = (a,b)`; `find((a,b), &db)` | |
| `find` with a block | NOT | Enumerable block | na(R09) |
| `find(id)` on a scoped relation | IN | §4.2 `Q.find(key, &db)` | |
| `find_by(attr: v)` | IN | §2.7 `M::find_by(cond, &db)` → `Option` | |
| `find_by!` | IN | §11.1 `.filter(c).one(&db)` | |
| `find_by` with nil arg / `find_by(nil)` | NOT | runtime argument shape | na(R04) |
| `find_by_<attr>`, `find_all_by_*`, `find_or_create_by_<attr>` | NOT | dynamic finder | na(R02) |
| `find_by_sql` | IN | §4.12 `raw::query::<M>(sql).bind(..)` | |
| `count_by_sql` | IN | §4.12 `raw::query::<(i64,)>` | |
| `take`, `take!` | IN | §11.1 `.limit(1).all`; `.limit(1).one` | |
| `take(n)` | IN | §4.1 `.limit(n).all(&db)` | |
| `first`, `first!` | IN | §4.2 `.first(&db)`; key order when unordered | |
| `first(n)` | IN | §4.1 `.order_by(M::id).limit(n).all` | |
| `last` | IN | §4.2 `.last(&db)` | |
| `last(n)` | PART | `reverse_order().limit(n)` then `Vec::reverse`; `reverse_order` on an unordered query is unspecified | |
| `second` … `fifth`, `forty_two` | IN | §4.1 `.order_by(key).offset(k).first` | |
| `second_to_last`, `third_to_last` | IN | §4.1 `.reverse_order().offset(k).first` | |
| `sole`, `find_sole_by` | IN | §4.2 `.one(&db)` NotFound/MultipleRows | |
| `exists?`, `exists?(conditions)` | IN | §4.2 `.exists(&db)` | |
| `exists?(id)` | IN | §2.7 `filter(M::key_is(id)).exists` | |
| `exists?("string")` / `exists?(["sql", ..])` | NOT | string condition | na(R03) |
| `exists?(false)` / `exists?(params)` | NOT | runtime argument / strong params | na(R04) / na(R17) `r17:strong-parameters` |
| `any?`, `none?`, `empty?`, `blank?`, `present?` on a relation | IN | §4.2 `.exists(&db)` / `!exists` | |
| `many?`, `one?` on a relation | IN | §4.2 `.limit(2).ids(&db)` then `len()` | |
| `include?`, `member?` | IN | §2.7 `filter(key_is(id)).exists` (T1c) | |
| `size`, `length`, `count` on a loaded relation | IN | `.all(&db)` then `Vec::len` | |
| `load`, `loaded?`, `reset`, `records`, `to_a`, `to_ary` | IN | `.all(&db)` (the `Vec` is the loaded state) | |
| relation result memoised (no 2nd query) | IN | hold the `Vec`; queries are inert values (§4.1) | |
| relation `inspect`, `pretty_print`, `==`, `structurally_compatible?` | NOT | Ruby protocol | na(R09) |
| `where(col: v)` | IN | §3.2 `.filter(M::col.eq(v))` | |
| `where("sql ?", v)`, `where("a = :x", x:)` | NOT | string condition; typed escape `Cond::raw` §4.12 | na(R03) |
| `where(col: nil)` | IN | §3.2 `.is_null()` / `.is(None)`; `eq(None)` is cf | |
| `where(col: [a, b])` | IN | §3.2 `.in_list([a, b])` | |
| `where(col: [])` | IN | §3.2 empty `in_list` = false, no SQL | |
| `where(col: [a, nil])` | IN | §3.3 `in_list(..) \| is_null()` | |
| `where(col: a..b)`, `a...b`, `a..`, `..b` | IN | §3.2 `between` / `ge & lt` / `ge` / `le` | |
| `where(col: relation)` (subquery) | IN | §4.9 `.in_query(select)` | |
| `where(assoc: record)` (belongs_to) | IN | §3.2 `filter(Post::author_id.eq(u.id))` | |
| `where(assoc: record)` polymorphic | IN | §5.5 `commentable.eq(Commentable::Post(id))` | |
| `where(table: { col: v })` on a joined table | IN | §4.4 `.join(rel).filter(Other::col.eq(v))` | |
| `where([:a, :b] => [[1, 2], ..])` tuple | IN | §3.2 `(A, B).in_list(keys)` row values | |
| `where.not(..)` | IN | §3.3 `!cond`, `ne`, `is_not` | |
| `where.not` NAND semantics with several keys | IN | §3.3 `!(a & b)` | |
| `where.associated(:a)` | IN | §5.4 `rel.exists()` | |
| `where.missing(:a)` | IN | §5.4 `rel.none()` (NOT EXISTS) | |
| `or` | IN | §3.3 `a \| b` | |
| `or` with structurally incompatible relations (ArgumentError) | NOT | no relation-level `or`; conditions only | deferred(relation-merge) |
| `and` | IN | §3.3 `a & b` / `both` | |
| `invert_where` | IN | §3.3 `!cond` (T1c) | |
| `rewhere` | NOT | | deferred(rewhere) |
| `unscope(:where/:order/:limit/..)` | NOT | | deferred(unscope) |
| `only`, `except` | NOT | | deferred(relation-only-except) |
| `merge` (relation or scope) | NOT | | deferred(relation-merge) |
| `extending`, `extending!` | NOT | | deferred(relation-extending) |
| `regroup` | NOT | | deferred(regroup) |
| `reselect`, `distinct(false)` | NOT | queries are rebuilt, not edited | deferred(unscope) |
| `scoping { }`, `unscoped { }` blocks | NOT | | deferred(scoping) |
| `default_scope` | NOT | §4.5 none | deferred(default-scope) |
| `unscoped` (escape a default scope) | PART | §6.7 `with_deleted()` for soft delete only | deferred(default-scope) |
| `scope :name, -> { }` | IN | §4.5 `fn name(q) -> Q`; `.scope(f)` | |
| scope with arguments, chained class-method scopes | IN | §4.5 plain functions | |
| scope returning `nil` (falls back to `all`) | NOT | Ruby-only | na(R09) |
| `all` | IN | §2.7 `M::all(&db)` / `M::query()` | |
| `none` | IN | §2.7 `M::none()`; sends no SQL | |
| `none` chained then `.count`/`.exists?` | IN | §3.3 `Cond::never()`; no SQL | |
| `order(:col)`, `order(col: :desc)` | IN | §4.3 `.order_by(M::col.desc())` | |
| `order("sql")`, `order(Arel.sql(..))` | NOT | string order; typed `Expr::raw` | na(R03) |
| `order(col: :asc).nulls_first/last`, `NULLS LAST` | IN | §4.3 `.desc().nulls_last()` | |
| `order` by expression / aggregate | IN | §4.3 `order_by(count())` in `Grouped` | |
| `order` by a joined column | IN | §4.4 `join(rel).order_by(Other::col)` | |
| `in_order_of(:col, values)` | IN | §4.3 `in_order_of(col, values)` | |
| `in_order_of(.., filter: true)` (drops other rows) | IN | §4.3 `in_order_of` plus `in_list` | |
| `reorder` | IN | §4.1 `.reorder(..)` | |
| `reverse_order` | IN | §4.1 `.reverse_order()` | |
| `reverse_order` with no order (pk desc) | PART | default key order not stated for `reverse_order` | |
| `reverse_order` of a complex SQL order (`IrreversibleOrderError`) | NOT | string order | na(R03) |
| `implicit_order_column` | NOT | | deferred(implicit-order-column) |
| `limit`, `offset` | IN | §4.1 `.limit(n)`, `.offset(n)` | |
| `distinct` | IN | §4.1 `.distinct()` | |
| `select(:a, :b)` | IN | §4.6 `.select((M::a, M::b))` → tuple | |
| reading an unselected attribute (`MissingAttributeError`) | IN | cf: the tuple has no such field | |
| `select` into a named shape | IN | §4.6 `#[projection(M)]`, `select_as::<T>()` | |
| `select("a AS b")`, `select("posts.*")` | NOT | string select | na(R03) |
| `select { \|r\| .. }` (Enumerable) | NOT | | na(R09) |
| `select` computed column with alias read back as attribute | PART | tuple only; `#[projection]` cannot name a computed expr | deferred(virtual-attributes) |
| `pluck(:col)`, `pluck(:a, :b)` | IN | §4.6 `.select(col).all(&db)` | |
| `pluck` on a joined table / expression | IN | §4.6 tuple over scope | |
| `pluck("sql")` | NOT | | na(R03) |
| `pick` | IN | §4.6 `.select(..).first(&db)` | |
| `ids` | IN | §4.2 `.ids(&db)` | |
| `count` | IN | §4.2 `.count(&db)` | |
| `count(:col)` | IN | §3.1 `select(count_of(col)).one` | |
| `count(:all)` with `distinct` / `distinct.count(:col)` | IN | §3.1 `count_distinct(col)`; §4.2 distinct count | |
| `count` with `limit`/`offset` | IN | §4.6 `select(M::id).limit(n).count_rows` | |
| `count` with `group` → Hash | IN | §4.6 `group_by(g).select((g, count()))` | |
| `count` with `includes`/`joins` | IN | §4.4 join then `select(count_distinct(M::id))` | |
| `sum`, `average`, `minimum`, `maximum` | IN | §3.1 `select(sum(col)).one(&db)` | |
| `average` of integers returns BigDecimal | PART | §3.1 `avg` of integers is `f64` | |
| `sum` on empty → 0; `maximum` on empty → nil | IN | §3.1 nullable result; `coalesce(sum(c), 0)` | |
| `calculate(:sum, :col)` | IN | §3.1 the specific aggregate function | |
| `sum { }`, `count { }`, `minimum` with a block | NOT | Enumerable | na(R09) |
| `group(:a)`, `group(:a, :b)`, group by expression | IN | §4.6 `.group_by(expr_tuple)` | |
| `having` | IN | §4.6 `.having(cond)` | |
| `having("sql")` / `having(params)` | NOT | | na(R03) / na(R17) `r17:strong-parameters` |
| conditional aggregate (`count(CASE WHEN ..)`) | IN | §3.1 `count().filter(cond)` | |
| `async_count`, `async_sum`, `async_pluck`, `load_async`, `async_find_by` | NOT | | deferred(async-load) |
| `find_each`, `find_in_batches` | IN | §4.10 `.batches(size, &db)` | |
| `batch_size:` / `of:` | IN | §4.10 `size` arg | |
| `start:`, `finish:` | NOT | | deferred(batches-range) |
| `order: :desc` on batches | NOT | keyset is ascending only | deferred(batches-order) |
| `error_on_ignore`, order-ignored warning | NOT | | deferred(batches-order-check) |
| `cursor: [cols]` (custom batch columns) | NOT | key only | deferred(batches-custom-columns) |
| `find_each` honouring `limit` | PART | `batches` with a limit is unspecified | deferred(batches-range) |
| `in_batches` yielding relations; `.update_all`/`.delete_all` per batch; `load:`, `use_ranges:` | NOT | | deferred(in-batches-relation) |
| streaming rows (`find_each` without materialising) | IN | §4.10 `.stream(&db)` | |
| `joins(:assoc)`, nested `joins(a: :b)` | IN | §4.4 `.join(rel)` chained | |
| `joins("sql")` / `joins(Arel join)` | NOT | typed alternative `join_on` §4.4 | na(R03) / na(R12) |
| join on a condition with no FK | IN | §4.4 `.join_on::<N, _>(cond)` | |
| `left_outer_joins`, `left_joins` | IN | §4.4 `.left_join(rel)` → `Opt<T>` | |
| RIGHT / FULL OUTER join | NOT | §4.4 INNER and LEFT only | deferred(full-join) |
| self join with table alias | IN | §4.4 `alias!` + `join_as` | |
| `joins` through a `has_many :through` / polymorphic | PART | §4.4 join on a `through` relation not specified | |
| `includes`, `preload` | IN | §5.3 `.with(rel)` separate statement | |
| nested preload `includes(a: { b: :c })` | IN | §5.3 `.with(rel.with(nested))` | |
| `eager_load` / `includes` + `references` (single JOIN query) | PART | same rows via `with` + `join`; single-statement plan absent | deferred(eager-load-join) |
| preload with an association scope / order | IN | §5.3 `rel.filter(..)`, `rel.order_by(..)` | |
| preload with limit per owner | IN | §5.3 `rel.limit_per_parent(n)` | |
| `Preloader.new(records:, associations:).call` | IN | §5.3 `M::preload(rows, rel)`, `rel.load_for` | |
| Preloader `available_records`, reuse of already-loaded targets | NOT | | deferred(preload-available-records) |
| `extract_associated(:a)` | IN | §5.3 `with(rel)` then flatten accessor | |
| lazy association read (`post.comments`) | IN | §5.2 `post.related(rel).all(&db)` | |
| `strict_loading` raising on a lazy load | IN | cf: unloaded accessor (§5.3, p5) | |
| `strict_loading!`, `strict_loading_by_default`, `:n_plus_one_only` mode | NOT | | deferred(strict-loading) |
| `lock`, `lock(true)` | IN | §4.8 `.for_update()` (PG; SQLite `Unsupported`) | |
| `lock("FOR SHARE")`, `"FOR UPDATE NOWAIT/SKIP LOCKED"` | IN | §4.8 `for_share`, `nowait`, `skip_locked` | |
| `lock("LOCK IN SHARE MODE")` | NOT | MySQL | na(R15) |
| `lock!`, `with_lock` | IN | §11.2 `filter(key_is).for_update().one(tx)` | |
| `readonly`, `readonly?`, `ReadOnlyRecord` | NOT | | deferred(readonly-records) |
| `from(subquery)` (derived table) | PART | §4.11 a `#[cte]` type only; no inline FROM-subquery | deferred(from-subquery) |
| `from("sql")` | NOT | | na(R03) |
| `with(cte: rel)`, `with_recursive` | IN | §4.11 `#[cte]`, `X::from`, `X::recursive` | |
| `union`, `union_all` | IN | §4.1 `.union(q)`, `.union_all(q)` | |
| `annotate`, query comments | NOT | | deferred(annotate) |
| `optimizer_hints` | NOT | | deferred(optimizer-hints) |
| `explain` | IN | §4.2 `.explain(&db)` → String | |
| `explain(:analyze, :verbose)` options | NOT | | deferred(explain) |
| `to_sql` | PART | §4.2 `.to_sql(dialect)`; text equals Loco's rendering, not Rails' | |
| `create_with` | NOT | | deferred(create-with) |
| relation `.new`/`.build`/`.create` taking scope attributes | NOT | | deferred(create-with) |
| `find_or_create_by`, `find_or_create_by!` | IN | §6.1 `Q.first_or_create(new, &db)` | |
| `create_or_find_by`, `create_or_find_by!` | IN | §6.1 `new.create_or_find(by, &db)` | |
| `find_or_initialize_by`, `first_or_initialize`, `first_or_create` without save | NOT | | deferred(find-or-initialize) |
| `where` with a LIKE pattern | IN | §3.2 `like`, `not_like`, `ilike` | |
| `sanitize_sql_like` | IN | §3.2 `escape_like(s)` | |
| `sanitize_sql`, `sanitize_sql_array`, `sanitize_sql_for_order` | NOT | string SQL | na(R03) |
| starts/ends-with / contains helpers | IN | §3.2 `starts_with`, `ends_with`, `contains` | |
| regex match (`~`, `REGEXP`) | NOT | | deferred(regexp-match) |
| `IS DISTINCT FROM` against a value | PART | §3.2 `is_not(Some(v))`; column-to-column absent | deferred(is-distinct-from) |
| JSON path conditions (`->>`, `json_extract`) | IN | §3.1 `col.path(..).as_text()` | |
| PG array `@>` / `&&` | IN | §3.1 `contains`, `overlaps` | |
| enum scopes `Post.published`, `not_published` | IN | §2.4 `filter(status.eq(Status::Published))` | |
| `where(status: "published")` (string → enum) | NOT | runtime coercion | na(R04) |
| `where(id: "1")` and other string-to-type coercions | NOT | | na(R04) |
| `where(created_at: date_range)` / Time values | IN | §3.2 `between(t1, t2)` | |
| window functions in select | IN | §3.1 `row_number().over(Window)` | |
| scalar subquery in select / where | IN | §4.9 `.scalar()` | |
| correlated `EXISTS` / `NOT EXISTS` | IN | §4.9 `exists(q)`, `correlated::<O>()` | |
| `query_constraints` | NOT | | deferred(query-constraints) |
| `delete_by`, `destroy_by` | IN | §4.2 `filter(c).delete_all(&db)` | |
| relation `update(attrs)` (per-record callbacks) | NOT | | deferred(relation-update) |
| relation `destroy_all` (per-record callbacks) | IN | §6.6 loop `.all` then `record.delete(tx)` | |
| `touch_all` | NOT | | deferred(touch-all) |
| relation `update_all` with joins / joined expression | NOT | §6.3 correlated scalar only | deferred(update-all-joined-expr) |
| `select_all`, `select_one`, `select_value(s)`, `select_rows`, `exec_query` | IN | §4.12 `raw::query::<T>(sql)` | |
| `ActiveRecord::Result` columns, `column_types`, `cast_values` | PART | rows typed by `T`; no column metadata | deferred(schema-reflection) |
| query cache (`cache { }`, `uncached`) | NOT | | deferred(query-cache) |
| `pluck` / `select` reading enum, JSON, decimal as typed values | IN | §4.6 typed tuple | |

## 2. Associations

| Rails | St | SPEC § / loco spelling, or what is missing | Slug / na |
|---|---|---|---|
| `belongs_to :a` | IN | §5.1 `#[belongs_to(a: A)]` | |
| `belongs_to optional: true` / `required:` | IN | §5.1 `Option<Id<A>>` key field | |
| belongs_to missing key at create | IN | cf: required setter (§6.1, p4) | |
| belongs_to "must exist" validation message | PART | DB FK gives `ForeignKeyViolation`; no "must exist" error | deferred(association-validation) |
| `class_name:` | IN | §5.1 the target type | |
| `foreign_key:`, `primary_key:` | IN | §5.1 `foreign_key = f`, `primary_key = f` | |
| composite `foreign_key: [:a, :b]` | IN | §5.1 `foreign_key = (a, b)` | |
| `inverse_of:` (declaration) | IN | §5.1 `inverse = relation` | |
| inverse instance identity (`post.comments.first.post` same object, no query) | NOT | | deferred(inverse-of) |
| `polymorphic: true` | IN | §5.5 `#[morph_to(A, B)]` closed enum | |
| polymorphic unknown type string | IN | §5.5 `Error::Decode` | |
| `foreign_type:` custom column, polymorphic class-name mapping hooks | NOT | §5.5 `<field>_type` only (value override exists) | deferred(polymorphic) |
| `counter_cache: true` / `counter_cache: :col` | IN | §6.6 `counter_cache = field`, requires `Atomic` | |
| counter cache moved on FK change | IN | §6.6 "a change of `post_id` moves 1" | |
| counter cache on a polymorphic belongs_to | PART | not specified for `morph_to` | |
| `reset_counters`, `counter_cache` `active:` option | NOT | | deferred(reset-counters) |
| `touch: true` | IN | §6.6 `touch` | |
| `touch: :column` | NOT | | deferred(touch-columns) |
| `dependent: :destroy` | IN | §6.6 `dependent = delete` (multi-statement) | |
| `dependent: :delete` / `:delete_all` (no child callbacks) | PART | whether children's hooks run under `dependent = delete` is unspecified; DB `ON DELETE CASCADE` covers it | |
| `dependent: :nullify` | IN | §6.6 `dependent = nullify` | |
| `dependent: :restrict_with_exception` | IN | §6.6 `restrict` → `ForeignKeyViolation` | |
| `dependent: :restrict_with_error` | NOT | | deferred(restrict-with-error) |
| `dependent: :destroy_async`, `ensuring_owner_was` | NOT | | deferred(dependent-destroy-async) |
| `autosave:` / saving parent saves children | NOT | | deferred(autosave) |
| `accepts_nested_attributes_for` | NOT | | deferred(nested-attributes) |
| `validate:` on an association, `validates_associated` | NOT | | deferred(validates-associated) |
| `default: -> { }` on belongs_to | NOT | | deferred(association-default) |
| `strict_loading:` option | NOT | | deferred(strict-loading) |
| `deprecated: true` (8.1) | NOT | | deferred(deprecated-associations) |
| `disable_joins: true` | NOT | | deferred(disable-joins) |
| `query_constraints:` | NOT | | deferred(query-constraints) |
| `has_one :a` | IN | §5.1 `#[has_one(a: A)]` | |
| `has_one required: true` | NOT | | deferred(required-has-one) |
| `has_many :as` | IN | §5.1 `#[has_many(c: C)]` | |
| `has_many through:` | IN | §5.1 `through = relation` | |
| `has_one through:` | IN | §5.1 `#[has_one(.., through = r)]` | |
| `source:`, `source_type:` | IN | §5.1 `source = r`, `source_type = M` | |
| nested through (through a through) | PART | depth of `through` chains not specified | |
| `has_many as:` / `has_one as:` (polymorphic inverse) | IN | §5.1 `as = field` | |
| `has_and_belongs_to_many`, `join_table:` | NOT | D61 reopens D47 | deferred(habtm) |
| `has_many -> { where(..) }` (static association scope) | PART | §5.1 `order_by =` only; filters at call site | deferred(association-scope) |
| association scope taking the owner (`->(owner) { }`) | NOT | | deferred(instance-dependent-association-scope) |
| `-> { distinct }` / `-> { order(..) }` on the association | PART | `order_by =` IN; distinct at call site `related(r).distinct()` | deferred(association-scope) |
| `extend:` / association extension block | NOT | | deferred(association-extensions) |
| `before_add`, `after_add`, `before_remove`, `after_remove` | NOT | | deferred(association-callbacks) |
| STI (`type` column, subclass finders, `becomes`) | NOT | | deferred(sti) |
| `delegated_type` | NOT | | deferred(delegated-type) |
| self-referential `belongs_to :parent` / `has_many :children` | IN | §5.6 `foreign_key = parent_id` | |
| ancestors / descendants (recursive) | IN | §5.6 `rel.ancestors(id)`, `rel.descendants(id)` | |
| `post.comments` reader | IN | §5.2 `post.related(Post::comments)` | |
| `post.author` reader (belongs_to) | IN | §5.2 `post.related(Post::author).one(&db)` | |
| `collection.find(id)`, `.where`, `.order`, `.exists?` | IN | §5.2 `related(r).find/filter/order_by/exists` | |
| `collection.size`, `.count`, `.empty?`, `.any?` | IN | §5.2 `related(r).count/exists` | |
| `collection_singular_ids` (reader) | IN | §5.2 `related(r).ids(&db)` | |
| `collection.create`, `create!`, `create_<assoc>` (belongs_to/has_one) | IN | §5.2 `Comment::new().post_id(p.id)…create` | |
| `collection.build`, `.new`, `build_<assoc>` (unsaved, in-memory) | NOT | | deferred(collection-proxy) |
| `collection << rec`, `push`, `concat` | PART | §5.2 `attach` for a `PureJoin` through only | deferred(association-collection-writes) |
| `collection.delete(rec)`, `clear`, `delete_all`, `destroy_all` on the association | PART | `related(r).delete_all` IN; through join-row removal = `detach` | deferred(association-collection-writes) |
| `collection = [..]`, `collection_singular_ids = [..]`, `replace` | NOT | §11.3 `sync` not provided | deferred(association-collection-writes) |
| habtm/through `attach`/`detach` | IN | §5.2 `rec.attach(rel, id, &db)`, `detach` | |
| `post.author = user` / `has_one` assignment with implicit save | NOT | | deferred(association-writers) |
| belongs_to assignment by key | IN | §6.3 `change().author_id(id)` | |
| `association(:a)` proxy, `loaded?`, `reset`, `reload`, `target` | NOT | | deferred(collection-proxy) |
| `reflect_on_association`, `reflect_on_all_associations`, `klass` | NOT | | deferred(association-reflection) |
| string/unknown association name (`NameError`, `AssociationNotFoundError`) | IN | cf: relation is a constant (§2.5) | |
| `insert_all` / `upsert_all` through an association | NOT | | deferred(association-insert-all) |
| preload of a polymorphic belongs_to | IN | §5.5 `.with(Comment::commentable)` | |
| preload of a missing polymorphic target | IN | §5.5 `NotFound`, or `.optional()` | |
| `has_many through:` with polymorphic `source_type` | IN | §5.5 `through, source, source_type` | |
| `with_count` / `counter` of children | IN | §5.3 `.with_count(rel)`, `count_for` | |
| `load_for` rows already held | IN | §5.3 `rel.load_for(&rows, &db)` | |
| `has_many dependent:` through a join model | PART | dependent on `through` relations unspecified | |
| `primary_key` other than id on the owner | IN | §5.1 `primary_key = field` | |
| `composed_of` | NOT | | deferred(composed-of) |

## 3. Persistence, attributes and types

| Rails | St | SPEC § / loco spelling, or what is missing | Slug / na |
|---|---|---|---|
| `Model.new` + `save`, `create`, `create!` | IN | §6.1 `M::new().col(v)….create(&db)` | |
| `create` missing NOT NULL column (DB error) | IN | cf: type-state create (p4) | |
| `create(col: nil)` on NOT NULL | IN | cf: setter rejects `None` (p6) | |
| `create` with a block / `new { \|r\| }` | NOT | | na(R09) |
| `create([h1, h2])` (array of hashes) | IN | §6.2 `insert_many` or a loop of creates | |
| `save` returning false / `save!` raising | IN | §8 one `Result` (§12.9) | |
| `save(validate: false)` | IN | §6.8 `skip_validation()` | |
| `save(touch: false)` | IN | §6.3 `no_touch()` | |
| `update(attrs)`, `update!` | IN | §6.3 `rec.change().col(v).update(&db)` | |
| partial writes (only changed columns) | IN | §6.3 changed columns only | |
| no-op update sends no SQL, leaves `updated_at` | IN | §6.3 | |
| `update_attribute` (skips validation) | IN | §6.3 `.skip_validation().update` | |
| `update_column(s)` (no validation, callbacks, timestamp) | PART | §11.2 `no_touch().skip_validation()`; whether hooks run is unspecified | |
| `assign_attributes`, `attributes=` with a hash | NOT | hash is the subject; typed setters on `change()` | na(R03) |
| attribute type casting on assignment (`"12"` → 12) | NOT | | na(R04) |
| `attribute_before_type_cast`, `*_came_from_user?` | NOT | | na(R04) |
| `destroy`, `destroy!` | IN | §6.6 `rec.delete(&db)` (hooks, dependents) | |
| `delete` (instance, no callbacks) | IN | §4.2 `filter(key_is(k)).delete_all` | |
| `Model.delete(id)`, `Model.destroy(id)`, `destroy([ids])` | IN | §4.2 `filter(key_is/in_list).delete_all` / loop | |
| modifying a destroyed record (`FrozenError`) | IN | cf: `delete(self)` consumes it | |
| `destroyed?`, `persisted?`, `new_record?`, `previously_new_record?` | NOT | type-level (`NewPost` vs `Post`); predicates are Ruby state | na(R09) |
| `reload` | IN | §2.7 `rec.reload(&db)` → new value | |
| `reload(lock: true)` | IN | §4.8 `filter(key_is).for_update().one(tx)` | |
| `touch` | IN | §6.6 `rec.touch(&db)` | |
| `touch(:col)`, `touch(time:)` | NOT | | deferred(touch-columns) |
| `no_touching { }` | NOT | | deferred(suppress) |
| `touch_later` | NOT | | deferred(touch-later) |
| `increment`, `decrement`, `toggle` (in memory) | IN | plain struct field mutation | |
| `increment!`, `decrement!`, `update_counters`, `toggle!` | IN | §6.3 `change().col(M::col + n).update` | |
| `becomes`, `becomes!` | NOT | | deferred(sti) |
| `dup`, `clone`, `freeze`, `frozen?`, `==`/`eql?`/`hash` by id | NOT | | na(R09) |
| `insert`, `insert_all`, `insert!`, `insert_all!` | IN | §6.2 `M::insert_many(rows).run(&tx)` | |
| bulk insert past the bind limit | IN | §6.2 chunked, `Atomic` required | |
| bulk insert outside a transaction | IN | cf: `run<E: Atomic>` | |
| `insert_all(returning: ..)` all columns | IN | §6.2 `.returning(&tx)`, `.returning_keys` | |
| `insert_all(returning: [cols])` / `Arel.sql` returning | NOT | | deferred(insert-returning-columns) |
| `insert_all` empty array | PART | empty input to `insert_many` unspecified | |
| `insert_all` duplicate-skip (`ON CONFLICT DO NOTHING`) | IN | §6.2 `.on_conflict_ignore()` | |
| `upsert`, `upsert_all` | IN | §6.2 `M::upsert(row).on_conflict(cols).update(..)` | |
| `unique_by: :index_name` / expression target | NOT | | deferred(upsert-expression-target) |
| `update_only:` | IN | §6.2 `.update(cols)` | |
| `on_duplicate: Arel.sql(..)` | IN | §6.4 `.set(col, expr with excluded(col))` | |
| `on_duplicate: :skip`, update with WHERE | IN | §6.2 `.ignore()`, `.filter(cond)` | |
| `record_timestamps:` on bulk / `record_timestamps = false` | NOT | | deferred(record-timestamps) |
| `insert_all` from a relation (`INSERT … SELECT`) | IN | §6.2 `M::insert_into(cols).from(select)` | |
| bulk paths skip callbacks | IN | §6.2/§6.9 no hooks on bulk | |
| bulk insert runs validations | IN | §6.2 (Rails does not; §12.17) | |
| automatic `created_at`/`updated_at` | IN | §2.3 managed `Timestamp` fields | |
| explicit timestamp kept on create | IN | §6.1 "unless they were set explicitly" | |
| `created_on`/`updated_on`, custom timestamp names | NOT | | deferred(record-timestamps) |
| timestamp precision (microseconds) | IN | §9.1 truncated to µs | |
| `attr_readonly` | NOT | | deferred(attr-readonly) |
| `readonly!` on a record | NOT | | deferred(readonly-records) |
| changeset `changed?`, `changes`, `attribute_changed?` before save | IN | §6.3 `changes.is_empty()`, `changed(col)` | |
| `*_was`, `previous_changes`, `saved_change_to_*`, `restore_attributes`, model dirty state | NOT | | deferred(dirty-tracking) |
| optimistic locking `lock_version` | IN | §6.5 `#[lock_version]` → `Error::Stale` | |
| `locking_column =` custom name | IN | §2.3 `#[lock_version]` on any field | |
| stale delete | IN | §6.5 delete adds the version check | |
| `update_all` with lock column set by caller | IN | §6.5 (T1c) | |
| `enum` declaration | IN | §2.4 `#[db_enum(text\|int\|native)]` | |
| enum predicates/bang methods (`published?`, `published!`) | IN | `==`/`match`; `change().status(V).update` | |
| assigning an invalid enum value (`ArgumentError`) / `validate: true` | IN | cf: closed Rust enum | |
| enum `_prefix`/`_suffix`, `scopes: false`, `instance_methods: false` | NOT | Ruby method generation | na(R09) |
| enum stored value outside the set | IN | §2.4 `Error::Decode` | |
| `serialize`, `store`, `store_accessor` (JSON) | IN | §2.4 `Json<T>` | |
| `serializable_hash` / `to_json(only:, except:, methods:, include:)` | IN | §4.9.2 `Serializable`, `Spec` | typed columns and relations; key order is serde's (D396) |
| `serialize :x, coder: C`, `attribute :x, CustomType` over a text column | IN | §4.9.3 `Codec`, `Coded<C>` | the app names the value type and dump/load (D396) |
| `store_accessor` dirty tracking | NOT | | deferred(dirty-tracking) |
| `encrypts` | NOT | D61 backlog | deferred(encryption) |
| `normalizes` | PART | §6.9 `before_create/before_update` `Draft::set`; no `normalize_value_for` | deferred(attribute-normalization) |
| `has_secure_token` | NOT | | deferred(secure-token) |
| `generates_token_for` | NOT | | deferred(token-for) |
| `signed_id`, `find_signed` | NOT | | deferred(signed-id) |
| `has_secure_password` | NOT | | deferred(secure-password) |
| `attribute :x, :type` (virtual attribute) | NOT | | deferred(virtual-attributes) |
| `alias_attribute` | NOT | | deferred(alias-attribute) |
| `ignored_columns` | IN | omit the field; §7.7 extra column harmless | |
| `column_names`, `columns_hash`, `attribute_names`, `has_attribute?` | NOT | | deferred(schema-reflection) |
| defaults visible on `new` before save | NOT | §2.3 DB default read back after insert only | deferred(schema-reflection) |
| DB default returned after insert | IN | §2.3 `#[column(default)]`, `RETURNING` | |
| `table_name =` | IN | §2.2 `#[model(table = "..")]` | |
| `table_name_prefix/suffix`, `pluralize_table_names` | NOT | | deferred(table-name-prefix) |
| `primary_key_prefix_type` | NOT | | deferred(primary-key-prefix-type) |
| custom primary key name | IN | §2.3 `#[key]` | |
| composite primary key (`primary_key: [..]`) | IN | §2.2 `key = (a, b)` | |
| table without a primary key | IN | §2.2 `key = none`; no `find` (cf) | |
| UUID primary key generated by app / DB | IN | §2.3 `#[key(generate = ..)]` / `#[column(default)]` | |
| PG schema-qualified table | IN | §2.2 `#[model(schema = "s")]` | |
| decimal precision and scale | IN | §9.2 `#[column(decimal(p, s))]`; no rounding | |
| decimal rounding on write (Rails rounds) | IN | §9.2 `ValueOutOfRange`; divergent result | |
| string `limit:` exceeded | IN | §2.3 `max_len` → `ValueTooLong` | |
| integer out of range | IN | §9.6 `ValueOutOfRange` | |
| float NaN/Infinity stored | IN | §6.8 refused → `ValueOutOfRange` | |
| `char(n)` padding | IN | §9.3 trimmed both dialects | |
| binary / bytea round trip | IN | §9.5 `Vec<u8>` | |
| boolean, date, time, datetime, uuid, json/jsonb | IN | §2.4 field types | |
| PG array column | IN | §2.4 `Vec<T>` (PG) | |
| `time_zone_aware_attributes`, `Time.zone` conversion on read, `default_timezone :local` | PART | `ConnectOptions::default_timezone(DefaultTimezone::Local)` (guide §530, D2500); `time_zone_aware_attributes` / `Time.zone` conversion on read still deferred(time-zone-aware) | |
| PG `interval` | NOT | D58 | deferred(interval) |
| PG `oid` | NOT | D58 | na(R15) |
| PG range types (`daterange`, `int4range`, `tsrange`) | NOT | | deferred(pg-range) |
| PG `hstore` | NOT | | deferred(pg-hstore) |
| PG `inet`/`cidr`/`macaddr` | NOT | | deferred(pg-network) |
| PG `point`/`line`/geometric | NOT | | deferred(pg-geometric) |
| PG `money` | NOT | | deferred(pg-money) |
| PG `bit`/`bit varying` | NOT | | deferred(pg-bit-string) |
| PG `xml` | NOT | | deferred(xml-column) |
| PG `citext` | NOT | | deferred(pg-citext) |
| PG `ltree`, `tsvector`/full text | NOT | | deferred(pg-full-text) |
| PG domain types | NOT | | deferred(pg-domain) |
| unsigned integers | NOT | §2.4 deliberately absent; MySQL concept | na(R15) |

## 4. Transactions

| Rails | St | SPEC § / loco spelling, or what is missing | Slug / na |
|---|---|---|---|
| `transaction { }` (model or connection) | IN | §7.2 `db.transaction(async \|tx\| ..)` | |
| exception inside → rollback, re-raise | IN | §7.2 `Err` rolls back and returns | |
| `raise ActiveRecord::Rollback` | IN | §7.2 `tx.set_rollback_only()` | |
| `transaction(requires_new: true)` | IN | §7.2 `tx.savepoint(async \|sp\| ..)` | |
| `joinable: false` | IN | §7.2 inner work uses `tx.savepoint` | |
| nested `transaction` without `requires_new` (joins outer; inner `Rollback` swallowed) | PART | pass the same `tx`; Rails' silent swallow has no analogue | |
| savepoint `create_savepoint`/`rollback_to_savepoint`/`release_savepoint` | IN | §7.2 `begin_savepoint`, `rollback`, `commit` | |
| `begin_db_transaction`/`commit_db_transaction`/`rollback_db_transaction` | IN | §7.2 `db.begin()`, `tx.commit()`, `tx.rollback()` | |
| `isolation:` | IN | §7.3 `TxOptions::new().isolation(..)` | |
| isolation on a nested transaction (`TransactionIsolationError`) | IN | cf: `savepoint` takes no options | |
| isolation on SQLite (Rails raises for some levels) | IN | §7.3 accepted, serializable used (divergent) | |
| read-only transaction | IN | §7.3 `.read_only()` → `ReadOnly` | |
| deferrable (PG) | IN | §7.3 `.deferrable()` | |
| retry on deadlock / serialization failure | IN | §7.3 `transaction_with(.. .retry(..))` | |
| `Deadlocked`, `SerializationFailure`, `LockWaitTimeout` | IN | §8 variants | |
| statement after an error in PG (`InFailedSqlTransaction`) | IN | §7.2 `TransactionAborted` | |
| record state restored after rollback (`id`, `new_record?`, `destroyed?`, `previously_new_record?`) | IN | cf: the record cannot escape the closure | |
| attribute values restored after rollback | IN | cf: same | |
| `after_commit` | IN | §6.9 `Hooks::after_commit(op)` | |
| `after_create_commit`, `after_update_commit`, `after_destroy_commit`, `after_save_commit`, `on:` | IN | §6.9 `after_commit(&self, op: Op)` | |
| `after_commit` with no open transaction runs immediately | IN | §6.9 "on a pool it runs immediately" | |
| `current_transaction.after_commit`, `ActiveRecord.after_all_transactions_commit` | IN | §7.2 `tx.after_commit(\|\| ..)` | |
| `after_rollback`, `before_commit`, `after_rollback` state restore | NOT | | deferred(transaction-callbacks) |
| exception raised inside `after_commit` | IN | §6.9 cannot fail the write | |
| commit failure / unknown outcome | IN | §8 `ConnectionLost { phase: Commit }` | |
| `transaction_open?`, `open_transactions`, `current_transaction`, `add_transaction_record` | NOT | | na(R09) |
| lazy BEGIN (no SQL until the first statement) | NOT | | deferred(lazy-transactions) |
| `return`/`break`/`throw` out of a transaction block | NOT | Ruby control flow; R16 for the deprecation tests | na(R09) / na(R16) |
| a transaction used from two threads/fibers | NOT | | na(R07) |
| concurrent statements on one tx | IN | §7.2 serialised in poll order | |
| implicit transaction around `save`/`destroy` | PART | none; `Atomic` bound only for multi-statement writes (§6.6) | |
| dependent destroy rolled back together with the parent | IN | §6.6 `Suits<MultiStatement>` requires tx | |
| `with_lock` / `lock!` inside a transaction | IN | §11.2 `for_update().one(tx)` | |
| SQLite `BEGIN IMMEDIATE` | IN | §7.3 `.immediate()` | |
| transaction cancelled (Timeout / thread kill) | IN | §7.4 dropped future rolls back | |
| per-transaction `statement_timeout` / `lock_timeout` | IN | §7.3 `TxOptions` timeouts | |
| two-phase commit / prepared transactions | NOT | | deferred(prepared-transactions) |

## 5. Callbacks

| Rails | St | SPEC § / loco spelling, or what is missing | Slug / na |
|---|---|---|---|
| `before_validation` | IN | §6.9 `before_create`/`before_update` run before validation | |
| `after_validation` | NOT | | deferred(callback-chain) |
| `before_save` | IN | §6.9 `before_create` + `before_update` | |
| `before_create`, `before_update` | IN | §6.9 `fn before_create(&mut Draft)` | |
| `after_create`, `after_update`, `after_save` | IN | §6.9 `after_write(op, db)` | |
| `before_destroy` | IN | §6.9 `before_delete(&self)` | |
| `after_destroy` | IN | §6.9 `after_write(Op::Delete, db)` | |
| `around_save`, `around_create`, `around_update`, `around_destroy` | NOT | | deferred(callback-chain) |
| `after_initialize`, `after_find` | NOT | | deferred(callback-chain) |
| `after_touch`, callbacks run by `touch` | PART | whether `touch` runs hooks is unspecified | deferred(callback-chain) |
| halting with `throw(:abort)` | IN | §6.9 return `Err` from `before_*` | |
| halted chain makes `save` false / `destroy` false | IN | §8 `Err` (one `Result`) | |
| `destroy` returning false without raising | NOT | | deferred(destroy-returns-false) |
| `if:`/`unless:` conditions | IN | §6.9 a condition inside the hook body | |
| several callbacks of one kind, declaration order, `prepend: true` | NOT | | deferred(callback-chain) |
| `skip_callback`, `set_callback`, `reset_callbacks`, `define_model_callbacks`, `run_callbacks` | NOT | | deferred(callback-chain) |
| callback objects/classes, inheritance of callbacks | NOT | | deferred(callback-chain) |
| `suppress { }` | NOT | | deferred(suppress) |
| callbacks not run by `update_all`/`delete_all`/`insert_all` | IN | §6.9 bulk paths run no hooks | |
| callbacks on `update_column(s)` | PART | §11.2 does not say hooks are skipped | |
| callback order relative to `dependent:` deletes | PART | order of `before_delete` vs dependents unspecified | |
| hook modifying the row (`self.slug = ..`) | IN | §6.9 `Draft::set(col, v)` | |
| hook issuing other writes in the same tx | IN | §6.9 `after_write` gets `db` | |
| association callbacks (`before_add` …) | NOT | | deferred(association-callbacks) |
| `after_commit`/`after_rollback` | see §4 | | |
| callback reading a mock/stub | NOT | | na(R09) |

## 6. Validations

| Rails | St | SPEC § / loco spelling, or what is missing | Slug / na |
|---|---|---|---|
| `validates :a, presence: true` | IN | §6.8 `#[validate(presence)]` | |
| `absence: true` | IN | §6.8 `with = fn` | |
| `length: { minimum, maximum, is, in }` | IN | §6.8 `length(min, max, is)` | |
| `length` on an array/association | NOT | | deferred(association-validation) |
| `numericality` (range, greater_than, odd/even) | PART | `range(min,max)` inclusive; strict bounds/odd via `with` | |
| `numericality` on a string input / `only_integer` | NOT | | na(R04) |
| `inclusion: { in: }` | IN | §6.8 `one_of(a, b, ..)` | |
| `exclusion: { in: }` | IN | §6.8 `with = fn` | |
| `format: { with: /re/ }` | IN | §6.8 `with = fn` (no regex rule, §12.29) | |
| `uniqueness` | IN | §6.8 `unique` (SELECT before write) | |
| `uniqueness: { scope: }` | IN | §6.8 `unique(scope = col)` | |
| `uniqueness: { case_sensitive: false }` | NOT | | deferred(unique-case-insensitive) |
| `uniqueness: { conditions: -> { } }` | NOT | | deferred(unique-conditions) |
| uniqueness query-count with a unique index | NOT | | deferred(unique-validation-index) |
| uniqueness race → DB unique error | IN | §8 `UniqueViolation` | |
| `acceptance`, `confirmation` (virtual attribute) | NOT | | deferred(virtual-attributes) |
| `comparison: { greater_than: :other }` | IN | §6.8 `#[model(validate = f)]` | |
| `validate :method`, `validates_with`, `validates_each`, custom validator class | IN | §6.8 model-level `fn(&Validator<M>)` | |
| `errors.add(:attr, ..)`, `errors.add(:base, ..)` | IN | §6.8 `v.error(col, msg)`, `v.base(msg)` | |
| `errors[:attr]`, `errors.details`, `errors.of_kind?` | IN | §6.8 `ValidationErrors::on(col)`, `.rule` | |
| `errors.full_messages`, i18n messages, `human_attribute_name` | NOT | | deferred(i18n-messages) |
| `message:` option | PART | §6.8 only stated for `with`; built-in rules' message not configurable | |
| `on: :create` / `:update` / custom contexts | NOT | | deferred(validation-contexts) |
| `if:`/`unless:` on a validation | PART | model-level fn with the condition; per-field attribute has no condition | |
| `allow_nil` | IN | §2.4 `Option<T>` field skips rule | |
| `allow_blank` | PART | not specified for field rules | |
| `strict: true` (raise) | IN | §6.8 always `Err(Validation)` | |
| `valid?`, `invalid?`, `validate` without saving | IN | §6.1 `new.validate()` | |
| validating a changeset without saving | PART | `validate()` stated only on `NewPost<Ready>` | |
| update validates changed columns only | IN | §6.8 | |
| `save(validate: false)` | IN | §6.8 `skip_validation()` | |
| `validates_associated` | NOT | | deferred(validates-associated) |
| `validators`, `validators_on` | NOT | | deferred(validation-reflection) |
| `errors.clear`, `errors.dup`, `Errors` object protocol | NOT | | na(R09) |
| validation of bulk `insert_all` | IN | §6.2 bulk inserts validate | |
| column limits (`max_len`, decimal) independent of validation | IN | §6.8 `ValueTooLong`/`ValueOutOfRange` | |
| `belongs_to` required validation (presence of record) | PART | key presence is type-level; existence not checked | deferred(association-validation) |

## 7. Migrations and schema

| Rails | St | SPEC § / loco spelling, or what is missing | Slug / na |
|---|---|---|---|
| `create_table` | IN | §10.2 `s.create_table(name, \|t\| ..)` | |
| `create_table id: false` | IN | §10.3 omit `t.id()` | |
| `create_table primary_key: :custom` / `id: :uuid` | IN | §10.3 `primary_key()`, `uuid_id()` | |
| composite `primary_key: [..]` | IN | §10.3 `t.primary_key([cols])` | |
| `create_table force: true/:cascade` | NOT | | deferred(create-table-force-cascade) |
| `create_table if_not_exists:` / `drop_table if_exists:` | NOT | | deferred(ddl-if-exists) |
| `create_table temporary: true` | NOT | | deferred(temporary-table) |
| `create_table as:` | NOT | | deferred(create-table-as) |
| `create_table options: "ENGINE=.."` | NOT | MySQL | na(R15) |
| PG partitioned tables (`options: "PARTITION BY"`) | NOT | | deferred(partitioned-tables) |
| table `comment:` | NOT | | deferred(schema-comments) |
| `create_join_table` | IN | §10.2 `create_join_table(a, b, \|t\| ..)` | |
| `drop_table` | IN | §10.2 irreversible; `drop_table_with` reversible | |
| `drop_table :a, :b` (several) | IN | §10.2 one call each (T1c) | |
| `rename_table` | IN | §10.2 `rename_table(from, to)` | |
| `rename_table` renaming pk sequence and indexes | PART | not specified | |
| `change_table` (`t.remove`, `t.rename`, `t.change`) | NOT | individual ops are IN | deferred(change-table) |
| `change_table bulk: true` | NOT | | deferred(change-table-bulk) |
| `add_column` | IN | §10.2 `add_column(t, name, \|c\| ..)` | |
| `add_column if_not_exists:` / `remove_column if_exists:` | NOT | | deferred(ddl-if-exists) |
| `remove_column`, `remove_columns` | IN | §10.2 `remove_column` / `remove_column_with` | |
| `rename_column` | IN | §10.2 `rename_column(t, from, to)` | |
| `rename_column` renaming dependent indexes | PART | not specified | |
| `change_column` | IN | §10.2 `.from(..)` makes it reversible | |
| `change_column_null` (with default backfill) | IN | §10.2 `change_null(..).backfill(v)` | |
| `change_column_default` (`from:`/`to:`) | IN | §10.2 `change_default(t, c, from, to)` | |
| `change_column_comment`, `change_table_comment` | NOT | column `comment(text)` at create only | deferred(schema-comments) |
| `add_timestamps`, `remove_timestamps` | IN | §10.2 two `add_column`s | |
| `t.timestamps` | IN | §10.3 `t.timestamps()` | |
| `t.timestamps null: true / precision:` | PART | modifiers on `timestamps()` unspecified | |
| `t.timestamps index: true` | NOT | | deferred(timestamps-index) |
| `t.string limit:`, `t.text`, `t.integer limit: 2/8` | IN | §10.3 `string(..).limit(n)`, `small_integer`, `big_integer` | |
| `t.decimal precision:, scale:` | IN | §10.3 `decimal(name, p, s)` | |
| `t.datetime precision:` other than 6 | NOT | µs only | deferred(datetime-precision) |
| `t.float`, `t.boolean`, `t.binary`, `t.date`, `t.time`, `t.uuid`, `t.json`/`jsonb` | IN | §10.3 per-type methods | |
| `t.column :x, :custom_sql_type` | NOT | | deferred(custom-column-type) |
| `array: true` (PG) | IN | §10.3 `array(name, element)` | |
| `default:` / `default: -> { "now()" }` | IN | §10.3 `default(v)`, `default_sql(expr)` | |
| `null: false` (and Rails' nullable default) | IN | §10.3 NOT NULL by default; `null()` | |
| `collation:` | IN | §10.3 `collation(Collation)` | |
| column `comment:` | IN | §10.3 `comment(text)` | |
| generated column `virtual(stored: true)` | IN | §10.3 `generated(sql)` stored | |
| generated column `stored: false` (virtual) | IN (SQLite; PG16 Unsupported) | §10.3 `generated_virtual(sql)` | D790 |
| `t.references`, `add_reference`, `add_belongs_to` | IN | §10.2/§10.3 `references(name, table)`, `add_reference` | |
| `references polymorphic: true` | IN | §10.3 `t.morph(name)` | |
| `references foreign_key: true / index: false / null:` | IN | §10.3 builder `index(false)`, `null()` | |
| `references type: :uuid` | PART | key type of `references` not specified | |
| `remove_reference` | IN | §10.2 | |
| `add_index` | IN | §10.2 `add_index(t, cols)` | |
| index `unique:`, `name:`, `where:`, `using:` | IN | §10.3 `unique()`, `name(n)`, `where_(sql)`, `using(m)` | |
| expression index | IN | §10.3 `expression(sql)` | |
| index `nulls_not_distinct:` | IN | §10.3 (PG 15) | |
| index `algorithm: :concurrently` | IN | §10.3 `concurrently()` (non-transactional) | |
| index `order: { col: :desc }` | NOT | | deferred(index-order) |
| index `opclass:` | NOT | | deferred(index-opclass) |
| index `include:` | NOT | | deferred(index-include) |
| index `length:`, `type: :fulltext`, `lock:` | NOT | MySQL | na(R15) |
| `add_index if_not_exists:` / `remove_index if_exists:` | NOT | | deferred(ddl-if-exists) |
| `remove_index` (by column or name) | IN | §10.2 needs same definition | |
| `rename_index` | NOT | | deferred(rename-index) |
| index name over 63 bytes | IN | §10.3 truncated with a hash suffix | |
| `add_foreign_key` | IN | §10.2 `add_foreign_key(t, cols, ref, cols)` | |
| FK `on_delete:`, `on_update:`, `name:`, `deferrable:` | IN | §10.3 `on_delete(..)`, `deferrable()`, `name(n)` | |
| FK `validate: false`, `validate_foreign_key` | NOT | | deferred(foreign-key-validate) |
| `remove_foreign_key` | IN | §10.2 | |
| add FK on SQLite existing table | IN | §10.6 table rebuild | |
| `add_check_constraint`, `remove_check_constraint` | IN | §10.2 `add_check`, `remove_check` | |
| check `validate: false`, `validate_check_constraint` | NOT | | deferred(check-validate) |
| `add_unique_constraint` (PG, deferrable) | NOT | | deferred(unique-constraint) |
| `add_exclusion_constraint` | NOT | | deferred(exclusion-constraint) |
| `create_enum`, `drop_enum`, `add_enum_value` | IN | §10.2 same names | |
| `rename_enum`, `rename_enum_value` | NOT | | deferred(enum-rename) |
| `enable_extension`, `disable_extension` | NOT | | deferred(pg-extensions) |
| `create_schema`, `drop_schema` | NOT | | deferred(pg-schemas) |
| `create_view` / `drop_view` (not in Rails core) | IN | §10.2 | |
| `execute` | IN | §10.2 irreversible; `execute_with_down` | |
| `reversible { \|dir\| dir.up/down }` | IN | §10.2 `execute_with_down`, `run_with_down` | |
| `revert` / `revert OtherMigration` | IN | §10.1 `s.revert(\|s\| ..)` | |
| `up`/`down` methods | IN | §10.1 `Change::up/down` | |
| `IrreversibleMigration` | IN | §10.2 `Error::Irreversible` before any SQL | |
| data step inside a migration (model use) | IN | §10.2 `run(step)` with `&Transaction` | |
| `disable_ddl_transaction!` | IN | §10.1 `transactional() -> false` | |
| failed non-transactional migration left partial | IN | §10.4 dirty row, `MigrationDirty`, `repair` | |
| `Migration[x.y]` compatibility layers | NOT | | na(R16) |
| `db:migrate`, `rollback`, `redo`, `migrate:status` | IN | §10.4 `Migrator::up/down/redo/status` | |
| `migrate VERSION=` up/down to a version | IN | §10.4 `up_to`, `down_to` | |
| `db:reset` | IN | §10.4 `reset()` replays migrations | |
| unknown target version (`UnknownMigrationVersionError`) | PART | `up_to` with an unknown version unspecified | |
| pending check (`needs_migration?`, `CheckPending`, `PendingMigrationError`) | IN | §10.4 `status()` → `State::Pending` | |
| migrations recorded in `schema_migrations` | IN | §10.4 versions table | |
| out-of-order (late merged) migration | IN | §10.4 runs in version order | |
| advisory lock / `ConcurrentMigrationError` | IN | §10.4 `MigrationLocked` | |
| `DuplicateMigrationVersionError` | IN | cf: `migrations!` duplicate version | |
| `DuplicateMigrationNameError` | PART | duplicate names not stated | |
| migration timestamp format validation | NOT | | deferred(migration-timestamp-validation) |
| `ar_internal_metadata` (environment protection) | NOT | | deferred(internal-metadata) |
| multiple `migrations_paths` | NOT | | deferred(migration-paths) |
| engine migration copy (`railties:install:migrations`) | NOT | | deferred(migration-copy) |
| migration `verbose`, `say`, `say_with_time`, `announce` | NOT | §10.4 `on_event` only | deferred(database-tasks) |
| `db:create`, `db:drop`, `db:purge`, `db:seed`, `db:prepare` | NOT | | deferred(database-tasks) |
| `schema.rb` / `structure.sql` dump and load | NOT | §11.4 not provided | deferred(schema-dump) |
| `table_exists?`, `column_exists?`, `index_exists?`, `foreign_key_exists?`, `columns`, `indexes` | NOT | | deferred(schema-reflection) |
| SQLite alter needing rebuild (type, null, constraint) | IN | §10.6 rebuild from recorded ops | |
| SQLite rebuild after raw DDL | IN | §10.6 `Error::Unsupported` | |
| dry run / SQL without a database | IN | §10.4 `Migrator::plan(direction, dialect)` | |
| `table_name_prefix`/`suffix` applied in migrations | NOT | | deferred(table-name-prefix) |
| model schema vs DB check | IN | §7.7 `db.check_schema::<M>()` | |
| `t.check_constraint` in `create_table` | IN | §10.3 `t.check(name, sql)` | |
| SQLite integer range / varchar length enforced | IN | §9.6 `loco_range_*`, `loco_len_*` checks | |

## 8. Arel and SQL rendering

| Rails | St | SPEC § / loco spelling, or what is missing | Slug / na |
|---|---|---|---|
| `arel_table[:col]` as a value | IN | §2.5 column constant `M::col` | |
| `Arel::Nodes::*` construction, `Arel::SelectManager`/`UpdateManager`/`DeleteManager`/`InsertManager` | NOT | | na(R12) |
| visitor internals (`Arel::Visitors::ToSql` dispatch, `Dot`) | NOT | | na(R12) |
| `Arel.sql`, `SqlLiteral` | NOT | | na(R03) |
| `eq`, `not_eq` | IN | §3.2 `eq`, `ne` | |
| `gt`, `gteq`, `lt`, `lteq` | IN | §3.2 `gt`, `ge`, `lt`, `le` | |
| `eq` against nil → `IS NULL` | IN | §3.2 `is(None)`; `eq(None)` cf | |
| `in`, `not_in` (list, empty list, range) | IN | §3.2 `in_list`, `not_in_list`, `between` | |
| `in`/`not_in` with a subquery | IN | §3.2 `in_query`, `not_in_query` | |
| `between` / `not_between` (incl. infinite ranges) | IN | §3.2 `between`, `!between`, `ge`/`le` | |
| `eq_any`, `eq_all`, `in_any`, `matches_any`, `*_any`/`*_all` | IN | §3.3 `Cond::any/all` over a list | |
| `matches`, `does_not_match` (escape, case_sensitive) | IN | §3.2 `like`, `not_like`, `ilike` (ESCAPE always) | |
| `matches_regexp`, `does_not_match_regexp` | NOT | | deferred(regexp-match) |
| `is_distinct_from`, `is_not_distinct_from` | PART | value form via `is_not`/`is`; column form absent | deferred(is-distinct-from) |
| `and`, `or`, `not`, `Grouping` | IN | §3.3 `&`, `\|`, `!` | |
| `Nodes::True`/`False` | IN | §3.3 `Cond::always/never` | |
| `Case`/`when`/`else` | IN | §3.1 `case().when(c, e).otherwise(e)` | |
| infix `+ - * /` | IN | §3.1 arithmetic on columns | |
| bitwise `& \| ^ << >> ~` | NOT | | deferred(bitwise-ops) |
| string concat `\|\|` | IN | §3.1 `concat((a, b))` | |
| unary minus | IN | §3.1 unary `-` | |
| `count`, `sum`, `maximum`, `minimum`, `average`, `count(distinct)` | IN | §3.1 aggregates | |
| `NamedFunction` (listed functions) | IN | §3.1 `lower`, `coalesce`, `abs`, `length`, … | |
| `NamedFunction` (any other) | PART | §4.12 `Expr::raw(sql, binds)` only | |
| `extract` (date part) | NOT | §3.1 `date(e)` only | deferred(date-extract) |
| `cast` | IN | §3.1 `cast::<T>(e)` | |
| `Over`, `Window` with `partition`/`order` | IN | §3.1 `.over(Window::new()…)` | |
| window frame `ROWS UNBOUNDED PRECEDING` | IN | §3.1 `rows_unbounded_preceding()` | |
| other frames (`RANGE`, `ROWS n PRECEDING`, `FOLLOWING`) | NOT | | deferred(window-frames) |
| named `WINDOW w AS (..)` | NOT | | deferred(named-window) |
| `FILTER (WHERE ..)` on an aggregate | IN | §3.1 `.filter(cond)` (CASE form) | |
| `lateral` | NOT | | deferred(lateral) |
| `With`, `WithRecursive` (CTE) | IN | §4.11 | |
| `Union`, `UnionAll` | IN | §4.1 | |
| `Intersect`, `Except` | NOT | | deferred(set-ops) |
| `DistinctOn` | IN | §4.6 `distinct_on` (PG) | |
| `Lock` (`FOR UPDATE`, `SKIP LOCKED`, `NOWAIT`) | IN | §4.8 | |
| `Limit`, `Offset`, `Top` | IN | §4.1 | |
| `Ascending`/`Descending`, `NullsFirst`/`NullsLast`, `reverse` | IN | §4.3 | |
| `Exists` | IN | §3.1 `exists(q)`, `not_exists(q)` | |
| `Comment` node, `annotate` | NOT | T1c judged Arel `comment` R12 | na(R12) / deferred(annotate) |
| optimizer hints node | NOT | | deferred(optimizer-hints) |
| `Collate` / `collate` in a query | IN | `sql::collate(expr, Collation)` | D791 |
| `Fragments`, `BoundSqlLiteral`, `Arel.sql` with binds | NOT | | na(R03) |
| identifier quoting (reserved words, mixed case) | IN | §2.6 every identifier quoted | |
| bind params and `$n` numbering | IN | §4.12 `?` renumbered for PG | |
| long `IN` list past the bind limit | IN | §13 single bind (`ANY`/`json_each`) | |
| `to_sql` text equal to Rails' text | PART | §4.2 `to_sql` renders Loco's SQL | |
| PG `@>`, `&&`, `contains`/`overlaps` nodes | IN | §3.1 array ops | |
| JSON operators | IN | §3.1 `path`, `as_text`, `exists` | |
| table alias (`Nodes::TableAlias`, `alias`) | IN | §4.4 `alias!`, `join_as` | |
| `StringJoin`, raw join SQL | NOT | | na(R03) |
| `InnerJoin`, `OuterJoin` | IN | §4.4 `join_on`, `left_join_on` | |
| `RightOuterJoin`, `FullOuterJoin` | NOT | | deferred(full-join) |
| `Quoted`/`Casted` value nodes | NOT | | na(R12) |
| MySQL visitor output | NOT | | na(R15) |

## 9. Connection, config, errors

| Rails | St | SPEC § / loco spelling, or what is missing | Slug / na |
|---|---|---|---|
| `establish_connection(url)` | IN | §7.1 `Db::connect(url)` | |
| connection config hash (pool, timeout, …) | IN | §7.1 `ConnectOptions` | |
| `pool:` size | IN | §7.1 `max_connections(n)` | |
| `checkout_timeout`, `ConnectionTimeoutError` | IN | §7.1 `acquire_timeout` → `PoolTimeout` | |
| `idle_timeout`, reaper, `max_lifetime` | IN | §7.1 `idle_timeout`, `max_lifetime` | |
| `pool.stat` | IN | §7.1 `db.pool_status()` | |
| `disconnect!`, `clear_all_connections!`, `remove_connection` | IN | §7.1 `db.close()` | |
| using a closed pool | IN | §8 `PoolClosed` | |
| `active?`, `verify!` | IN | §7.1 `db.ping()` | |
| `reconnect!`, automatic reconnect + retry of idempotent reads | PART | §8 `ConnectionLost` retryable classification; no auto-retry outside `transaction_with` | |
| `with_connection`, `lease_connection`, `connection` per thread/fiber | NOT | | na(R07) |
| dedicated connection checkout | IN | §7.1 `db.acquire()` → `Connection` | |
| `connected_to(role:)`, `connected_to(shard:)`, `while_preventing_writes` | NOT | | na(R07) |
| explicit read replica | IN | §7.6 `db.replica()` | |
| write through a replica | IN | cf: `Replica` not `Primary` (D54) | |
| `connects_to database: {writing:, reading:}` (several databases) | PART | §10.4 one `Db` per database; no role registry | deferred(multi-db) |
| horizontal sharding | NOT | | deferred(multi-db) |
| `variables: { statement_timeout: }` | IN | §7.1 `statement_timeout(d)` | |
| `variables: { lock_timeout: }` | IN | §7.1 `lock_timeout(d)` | |
| `QueryCanceled`, `StatementTimeout` | IN | §8 `StatementTimeout { by }` | |
| SQLite busy → `StatementTimeout` (Rails) | IN | §8 `LockTimeout` (divergent, D22) | |
| `schema_search_path` | IN | §7.1 `search_path(s)` (PG) | |
| `prepared_statements: false`, `statement_limit` | IN | §7.1 `statement_cache(capacity)` | |
| SQLite `journal_mode: wal` | IN | §7.1 `sqlite_wal(true)` | |
| other SQLite pragmas (`synchronous`, `mmap_size`, `strict`) | NOT | | deferred(sqlite-pragmas) |
| SQLite `foreign_keys: false` | NOT | T1c | na(R15) |
| `default_timezone`, connection time zone | IN | `ConnectOptions::default_timezone(DefaultTimezone::Local)`, per connection (guide §530, D2500) | |
| error translation `RecordNotUnique`, `InvalidForeignKey`, `NotNullViolation`, `CheckViolation`, `ExclusionViolation` | IN | §8 matching variants | |
| `ValueTooLong`, `RangeError`, `NumericValueOutOfRange` | IN | §8 `ValueTooLong`, `ValueOutOfRange` | |
| `Deadlocked`, `LockWaitTimeout`, `SerializationFailure` | IN | §8 | |
| `ConnectionNotEstablished`, `ConnectionFailed`, `AdapterError` | IN | §8 `ConnectionLost`, `Configuration` | |
| `NoDatabaseError`, `DatabaseAlreadyExists` | NOT | | deferred(database-tasks) |
| `StatementInvalid` with SQL and binds | PART | §8 `Database(DatabaseError)` carries code and message; no SQL text | |
| constraint name on the error | IN | §8 `err.constraint()` (PG only) | |
| `select_value`, `exec_query`, `execute`, `exec_update`/`exec_delete` | IN | §4.12 `raw::query`, `raw::execute(..).run` | |
| `connection.quote`, `quote_table_name`, `quote_column_name` | NOT | | na(R03) |
| `raw_connection` / driver handle | NOT | §1.3 no sqlx type in API | deferred(raw-connection) |
| `connection.tables`, `columns`, `primary_key`, `indexes`, `schema_cache` | NOT | | deferred(schema-reflection) |
| `sql.active_record` notifications, log subscriber | NOT | | deferred(instrumentation) |
| `query_log_tags` / marginalia | NOT | | deferred(query-logs) |
| query cache middleware, `cache`, `uncached` | NOT | | deferred(query-cache) |
| statement cache internals (`StatementCache`) | NOT | | deferred(statement-cache) |
| `async_query_executor`, `load_async` pool | NOT | | deferred(async-load) |
| encryption config (`active_record_encryption`) | NOT | | deferred(encryption) |
| MySQL/Trilogy adapter, `mysql2` options | NOT | | na(R15) |
| database URL formats (`sqlite3:`, `postgresql://`, `:memory:`) | PART | §7.1 `connect(url)`; accepted schemes unspecified | |
| fixed clock / time travel in tests | IN | §7.1 `ConnectOptions::clock(c)` | |
| dialect query (`adapter_name`) | IN | §7.1 `db.dialect()` | |
| capability probes (`supports_*?`) | PART | §13 table is static; no runtime query | deferred(schema-reflection) |
| `ActiveRecord::Base.logger` / SQL logging | NOT | | deferred(instrumentation) |

---

## SPEC ambiguities that affect triage

Where one of these decides a test, triage it as **PART** and add tag `spec-ambiguous:<§>`.

**Resolved by D68 (DECISIONS.md), patched into SPEC.md.** The tags stay as provenance; re-judge tagged rows against the patched SPEC at their area gate.

1. §4.11 vs §4.12: `Cond::raw` says "§4.11"; raw SQL is §4.12.
2. §2.7 `Model::record() -> Record<Self>` reuses the name of the trait `Record`.
3. `first_or_create` (§6.1, §11.2) has no signature in §4.1/§4.2. `restore` and
   `force_delete` (§6.7) are not on the `Record` trait. `Migrator::on_event` (§10.4)
   is not in the `impl`.
4. §11.2 `update_column` → `no_touch().skip_validation()`: nothing says whether hooks run.
5. §6.6: an orphan sentence ("so `create`, `update` and `delete` …") follows the D54 note.
6. Not specified: `reverse_order` on an unordered query; `batches` with `limit`/`offset`;
   `count` with `limit`; joining a `through` relation; children's hooks under
   `dependent = delete`.
7. `ValidationErrors::on(&str)` names a column by string, against §1.3 rule 5.
8. `validate()` exists only on `NewPost<Ready>`, not on `Changes`; `message =` is
   stated only for `with`.
9. Empty inputs to `find_many`, `insert_many` and `upsert_many` are not specified.
10. §12.17 says bulk inserts validate. §6.8 lists `upsert` but not `upsert_many` or
    `insert_into`.

## T1e additions (slugs introduced by the re-sort, all NOT IN)

| Feature | Status | Slug |
|---|---|---|
| `group(:association)` grouping by an association name | NOT | deferred(group-by-association) |
| `valid?` on a persisted record re-running validations without a change set | NOT | deferred(validate-changeset) |
| models over SQLite virtual tables (FTS5) | NOT | deferred(virtual-table) |
| `LIKE ... ESCAPE` with a custom escape character | NOT | deferred(like-escape-char) |
| `average` returning a decimal for decimal columns | NOT | deferred(average-decimal) |
| running a filtered subset of migrations | NOT | deferred(migration-filter) |

Reconcile note: a collection write (`<<`, `push`, `ids =`) used only as test setup does not make a row deferred; it can be rewritten as plain inserts. Only rows that assert the write's behaviour are deferred(association-collection-writes).

## D66 corrections (SPEC wins; see DECISIONS D66)

- `average` of a decimal: IN (§3.1 returns `Decimal`); slug average-decimal withdrawn.
- uniqueness query count with an index / unchanged column: IN (§6.8 validates changed columns only); unique-validation-index applies only to rows asserting an index-backed skip.
- RIGHT join: IN as LEFT with sides swapped (§4.4). FULL join stays deferred(full-join).
- `find_by!`: IN as `find_by_or_not_found` / `.required()` (§11.1).
- `change_table` block: IN as its individual ops; change-table only for `bulk: true` semantics.
- association scopes / extensions: IN as call-site refinements (§11.3) when asserted rows are expressible.
- `dependent: :destroy` asserting child hooks: deferred(dependent-child-hooks); asserting rows gone: IN.
- schema-reflection, instrumentation, sti: deferred only when the introspection API, notification API or STI behaviour is the subject (D66.1).

## G2 re-judge additions
- `grouping-sets`: GROUPING SETS / ROLLUP / CUBE (Arel grouping nodes with SQL semantics). Deferred.
- `cte-materialized`: `WITH .. AS MATERIALIZED / NOT MATERIALIZED` (Postgres). Deferred.
- `reference-key-type`: `references(type: :uuid)`, i.e. a non-integer key type on a reference column. Deferred.
- `identifier-length-check`: an over-long table or index name raises a typed error before reaching the database. Deferred (G2 audit).
