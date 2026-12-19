# Architecture: loco-orm's own SQL writer (D142, batch 7)

Architect: Opus (D135). Status: design, no code changed. Inputs: DECISIONS D141, D142, D145;
`loco-orm/src/render/` (all files); callers in `query.rs`, `query/{compose,batches}.rs`,
`load.rs`, `write.rs`, `write/assoc.rs`, `upsert.rs`, `insert_select.rs`, `migrate/`;
`driver/copy.rs`; SPEC §1.2, §1.3, §4.9, §7.9, §10.5, §10.6, §13; sea-query 1.0.2 source
(`backend/query_builder.rs`, `backend/{sqlite,postgres}/`).

## 0. What exists today

| File | Lines | sea-query use | Callers |
|---|---|---|---|
| `render/mod.rs` | 1309 | all of `select`/`insert`/`update`/`delete`; `Expr`, `Func`, `Condition`, `OnConflict`, `WithClause`, `LockType`, `UnionType`, the two `QueryBuilder`s | `query.rs` (6), `query/compose.rs` (2), `query/batches.rs`, `load.rs`, `write.rs` (21), `write/assoc.rs` (2), `upsert.rs` (4) |
| `render/insert_select.rs` | 24 | `InsertStatement::select_from` | `insert_select.rs` |
| `render/ddl.rs` | 911 | `Table::create/drop/rename/alter`, `ColumnDef` (custom type + `extra`), PK `Index`, inline `ForeignKey`, `Check`; everything else is already text | `migrate/mod.rs` (`render`), `migrate/runner.rs` (`quote`), `migrate/schema.rs` (`short_name`) |
| `render/reflect.rs`, `reflect_table.rs` | 427 | none (static catalog SQL) | `migrate/` |
| `render/PANIC_AUDIT.md` | 170 | the 94-site audit | guard tests in `render/mod.rs` |

Facts the design rests on:

- `Statement { sql: String, binds: Vec<Bind>, reports, skip_cache }` (`ast.rs:709`) is the only
  output. Every value is a bind: `LIMIT`/`OFFSET` (as `BigUnsigned`, mapped back to `I64`), the
  `0`/`1` of `instr(..) > 0` / `substr(x, 1, ..)`, `ESCAPE` chars, `Contains` literals. Window
  frame offsets and DDL values are text. `Bind` goes `Bind -> sq::Value -> Bind`, which is
  lossy on purpose: arrays become `Text` (`{1,2}`) under `CAST($n AS integer[])`,
  `Null(Array)` becomes `Null(Text)`.
- The sea-query quirks the conformance traces now depend on (they must be reproduced exactly
  in phase A and are fixed, if at all, only in phase B):
  Q1 `ON CONFLICT  DO NOTHING` (two spaces, no target); Q2 PG `DEFAULT VALUES` is a
  `replacen` patch over `VALUES (DEFAULT)`; Q3 SQLite `OFFSET` alone gets
  `LIMIT 9223372036854775807` (a bind); Q4 parentheses follow `binary_expr`
  (`query_builder.rs:1740`): the left operand drops them only if well-known higher precedence
  or same left-associative op (`AND OR + - * %`); a `Custom` operand (every `tpl`, `TRUE`,
  `COUNT(*)`, `(1 = 0)`) is always parenthesised; `<>` for `Ne`; `ASC` always written;
  Q5 `NOT` follows the same precedence test (`query_builder.rs:418`); Q6 a custom function
  name is written raw, a built-in one upper-case (`COUNT`, `LOWER`); Q7 SQLite drops
  `CONSTRAINT "name"` before an inline foreign key, PG keeps it; Q8 `CREATE TABLE` ends
  with ` )`; Q9 `insert_select` and the rebuild's `DROP`/`RENAME` quote `schema.t` as one
  identifier (`Alias::new(table)`, not `table_ref`); Q10 a foreign key name containing `"`
  is `Unsupported` (sea-query does not double it).
- `driver/copy.rs` (D145.6) re-parses `render::insert` text byte for byte and declines on any
  shape change: the INSERT text is a contract with the driver.
- The conformance oracle compares rendered SQL with Rails 8.1.4.1 traces modulo a closed
  list of reasons (`loco-orm-conformance/src/sql.rs:295`: `redundant-parentheses`,
  `explicit-asc`, `not-equal-spelling`, `explicit-as`, ...). D141: about 100 Arel rows pass
  only through those reasons.

## 1. Module layout after the port

```
render/
  mod.rs          public entry points (unchanged signatures) + dialect dispatch
  sql.rs          SqlBuf, Sink, identifier quoting, placeholders, literals
  dialect.rs      trait SqlDialect; Sqlite, Postgres
  expr.rs         Node -> SQL, precedence (`Prec`)
  select.rs       SELECT: columns, FROM/derived, joins, WHERE, GROUP, HAVING, ORDER, LIMIT
  compound.rs     UNION/INTERSECT/EXCEPT arms, WITH [RECURSIVE], OVER (..), FILTER, locks
  dml.rs          INSERT (multi-row, DEFAULT VALUES), ON CONFLICT (upsert), UPDATE, DELETE,
                  INSERT .. SELECT, RETURNING
  ddl.rs          all DDL as text (no sea-query)
  shape.rs        rendered-SQL cache per query shape (§3)
  reflect.rs, reflect_table.rs   unchanged
  legacy/         (migration only) the current sea-query renderer, moved verbatim
  dual.rs         (migration only) the dual-render comparison
```

Public signatures stay exactly as now, so no caller changes during the port:

```rust
pub fn select(ast: &SelectAst, dialect: Dialect) -> Result<Statement>;
pub fn insert(ast: &InsertAst, dialect: Dialect) -> Result<Statement>;
pub fn update(ast: &UpdateAst, dialect: Dialect) -> Result<Statement>;
pub fn delete(ast: &DeleteAst, dialect: Dialect) -> Result<Statement>;
pub fn insert_select(table: &'static str, columns: &[&'static str], select: &SelectAst,
                     dialect: Dialect) -> Result<Statement>;
pub mod ddl { pub fn render(op: &DdlOp, d: Dialect) -> Result<Vec<String>>;
              pub fn quote(i: &str) -> String; pub fn quote_table(n: &str) -> String;
              pub fn short_name(n: &str) -> String; pub fn literal(b: &Bind, d: Dialect) -> Result<String>;
              pub fn type_sql(t: &ColType, p: Precision, d: Dialect) -> Result<String>; }
```

## 2. Core types

### 2.1 The buffer and the bind sink

One generic walker serves two modes, so bind order on a cache hit is the render order by
construction (§3):

```rust
// render/sql.rs
pub(crate) trait Sink {
    const WRITES_SQL: bool;
    fn push(&mut self, s: &str);                    // keywords, punctuation: verbatim
    fn push_char(&mut self, c: char);
    fn bind(&mut self, b: &Bind) -> Result<()>;     // placeholder + collect (normalised, §2.4)
}

/// SQL text plus binds. `D` fixes the placeholder style at compile time.
pub(crate) struct SqlBuf<D: SqlDialect> {
    sql: String,
    binds: Vec<Bind>,
    _d: PhantomData<D>,
}
impl<D: SqlDialect> SqlBuf<D> {
    pub fn with_capacity(sql: usize, binds: usize) -> Self;
    pub fn finish(self) -> Statement;               // reports/skip_cache set by the caller
}
impl<D: SqlDialect> Sink for SqlBuf<D> { const WRITES_SQL: bool = true; /* .. */ }

/// Collects binds only: the cache-hit path. Writes no text, allocates only `binds`.
pub(crate) struct BindsOnly(pub Vec<Bind>);
impl Sink for BindsOnly { const WRITES_SQL: bool = false; /* push is a no-op */ }

/// Helpers on any sink; all write straight from `&str`, no intermediate `String`.
pub(crate) trait SinkExt: Sink {
    fn ident(&mut self, name: &str);                // "na""me"
    fn table(&mut self, name: &str);                // schema.t -> "schema"."t"
    fn table_one(&mut self, name: &str);            // Q9: schema.t -> "schema.t" (phase A only)
    fn column(&mut self, table: &str, column: &str);// "t"."c" / "s"."t"."c"
    fn idents(&mut self, names: &[&str]);           // "a", "b"
    fn uint(&mut self, n: u64);                     // digits via a stack buffer
    fn text_literal(&mut self, s: &str);            // 'it''s' (DDL only)
    fn list<T>(&mut self, items: &[T], sep: &str,
               f: impl FnMut(&mut Self, &T) -> Result<()>) -> Result<()>;
    fn parens(&mut self, f: impl FnOnce(&mut Self) -> Result<()>) -> Result<()>;
}
impl<S: Sink> SinkExt for S {}
```

`ddl::quote` / `quote_table` become thin `String` wrappers over `ident` / `table` so the
runner and the writer share one quoting function.

### 2.2 Dialects

```rust
// render/dialect.rs
pub(crate) trait SqlDialect: Copy + Default + 'static {
    const DIALECT: Dialect;
    /// `?` or `$n` (1-based index of the bind just pushed).
    fn placeholder(sql: &mut String, n: usize);
    const ARRAYS: bool;                 // CAST(.. AS t[]), = ANY, @>, &&
    const ROW_LOCKS: bool;              // false: lock renders as nothing (SPEC §4.9)
    const ILIKE: bool;                  // false: lower(a) LIKE lower(b)
    const DISTINCT_FROM: bool;          // false: IS NOT / IS
    const XOR: Option<&'static str>;    // Some("#"); None: (a | b) - (a & b)
    const INSTR: &'static str;          // "instr" / "strpos"
    const BARE_OFFSET_LIMIT: Option<u64>; // Q3: Some(i64::MAX as u64) on SQLite
    const DDL_BOOL: (&'static str, &'static str); // ("1","0") / ("TRUE","FALSE")
    fn type_sql(ty: &ColType, p: Precision) -> Result<Cow<'static, str>>;
    const INLINE_FK_NAME: bool;         // Q7: false on SQLite (phase A)
}
#[derive(Clone, Copy, Default)] pub(crate) struct Sqlite;
#[derive(Clone, Copy, Default)] pub(crate) struct Postgres;

macro_rules! dispatch {   // render/mod.rs
    ($d:expr, $f:ident($($a:expr),*)) => match $d {
        Dialect::Sqlite => $f::<Sqlite, _>($($a,)* &mut SqlBuf::<Sqlite>::default()),
        Dialect::Postgres => $f::<Postgres, _>($($a,)* &mut SqlBuf::<Postgres>::default()),
    };
}
```

Each writer function is `fn x<D: SqlDialect, S: Sink>(ast: &.., out: &mut S) -> Result<()>`;
dialect branches are `if D::ILIKE` on constants and fold away. A third dialect (SPEC §1.3
rule 8) is one more `impl SqlDialect` plus a `Dialect` arm.

### 2.3 Expressions and precedence

```rust
// render/expr.rs
/// The operator a node renders as, for parenthesisation. Phase A mirrors sea-query's
/// classes exactly; phase B (S9) replaces `needs_parens` with Arel's grouping rules.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Op { Eq, Ne, Gt, Ge, Lt, Le, And, Or, Add, Sub, Mul, Div, Like, NotLike,
                     Is, IsNot, In, NotIn, Escape, BitAnd, BitOr, Shl, Shr, Raw(&'static str) }
#[derive(Clone, Copy)]
pub(crate) enum Prec { Atom, Custom, Unary, Binary(Op) }  // sea-query: Column/Value/Func/Case/
                                                         // SubQuery/Tuple | Custom | Unary | Binary
/// What `legacy::expr` would build for `node` on `D`, computed without rendering.
pub(crate) fn prec<D: SqlDialect>(node: &Node) -> Prec;
/// Port of `binary_expr` + `common_inner_expr_well_known_greater_precedence` (Q4, Q5).
pub(crate) fn needs_parens(inner: Prec, outer: Op, side: Side) -> bool;
pub(crate) fn expr<D: SqlDialect, S: Sink>(node: &Node, out: &mut S) -> Result<()>;
/// `tpl`'s `atom`: parenthesise unless Atom.
pub(crate) fn operand<D: SqlDialect, S: Sink>(node: &Node, out: &mut S) -> Result<()>;
```

`prec` is a table, one arm per `Node` arm, transcribed from `legacy::expr`'s return variant
(e.g. `Like` on PG with `case_insensitive` is `Custom`; `In` with an empty list is `Custom`;
`Exists{negated:true}` is `Unary`; `Cast` and `Bind(Array)` are `Atom`; `BitXor` on SQLite
is `Binary(Sub)`). It is unit-tested against `legacy::expr`'s actual variant for every arm
on both dialects (S2), which pins Q4 independently of the suite.

### 2.4 Bind normalisation

`Sink::bind` applies the `bind_to_value` / `value_to_bind` round trip directly:
`Array(e, items)` -> `CAST(<ph> AS <e>[])` with `Bind::Text(array_literal(items))`;
`Null(Array(_))` -> `Null(Text)` under the cast; `Unencodable` -> `Error::Configuration`;
`LIMIT`/`OFFSET` -> `Bind::I64` (error if > `i64::MAX`, as `BigUnsigned` did). On SQLite an
array is `Unsupported` before anything is written.

### 2.5 Statement shapes the writer must produce

Exactly today's set, each with its file in §1:

- SELECT (`select.rs`): `1` for an empty column list; `AS "__k<n>"` keys and `AS "alias"`;
  `FROM "t"` / `FROM (<select>) AS "t"` / tableless; `INNER JOIN` / `LEFT JOIN` with optional
  alias and `ON`; `WHERE`, `GROUP BY`, `HAVING`, `ORDER BY e ASC|DESC [NULLS FIRST|LAST]`,
  `LIMIT`/`OFFSET` (Q3), `DISTINCT`; `redundant_wrapper` collapse; `invalid`/`pending` errors.
- Expressions (`expr.rs`): every `Node` arm in `legacy::expr`, including `Contains` /
  `StartsWith` / `EndsWith` per dialect, `Distinct`, operand and searched `CASE`, aggregate
  `DISTINCT`, `COALESCE`, `CAST`, `EXISTS`, `IN (subquery)`, scalar subquery, empty `IN`.
- Compound, CTE, window, lock (`compound.rs`): `__set<n>` wrapping of non-bare arms; `WITH
  [RECURSIVE] "n" [(cols)] AS (..)` with `names_its_columns`; `f OVER (PARTITION BY ..
  ORDER BY .. ROWS|RANGE|GROUPS BETWEEN .. AND ..)` and the frame check; `FILTER (WHERE ..)`;
  `FOR UPDATE|NO KEY UPDATE|SHARE|KEY SHARE [OF "t"] [NOWAIT|SKIP LOCKED]` on PG, nothing on
  SQLite, `Unsupported` on compound/derived/distinct/grouped.
- DML (`dml.rs`): multi-row `INSERT .. VALUES (..), (..)`; `DEFAULT VALUES` (Q2);
  `ON CONFLICT [(cols) [WHERE ..]] DO NOTHING | DO UPDATE SET c = e[, ..] [WHERE ..]` (Q1);
  `RETURNING "a", "b"`; `UPDATE "t" SET "c" = e WHERE ..`; `DELETE FROM "t" WHERE ..`;
  `INSERT INTO "t" (..) SELECT ..` (Q9).
- DDL (`ddl.rs`): `CREATE TABLE` (columns with custom type text + spec, composite PK, inline
  FKs with Q7/Q10, named checks, SQLite deferrable FKs inline, Q8), `DROP TABLE`,
  `ALTER TABLE .. RENAME TO`, `ADD COLUMN`, `DROP COLUMN`, `RENAME COLUMN .. TO ..`; the rest
  is already text and moves unchanged.

## 3. Allocation goals and the shape cache

**Goals** (checked with a counting allocator in `loco-orm-bench`, `--only loco-orm`):
a rendered statement costs 2 allocations plus one per heap bind (`Text`, `Bytes`, `Json`
clones), down from D141's 30-130. The sea-query path allocates per `Alias::new` (one
`String` per identifier), per boxed `Expr`, per `Value`, and again in `value_to_bind`; the
writer writes `&'static str` identifiers straight into one `String` sized by a per-entry-point
`AtomicUsize` high-water hint, and pushes binds into one `Vec` sized by a pre-count.

**Cache.** Render is at most 2% of any op (D141), so the cache is built after the port (S8)
and kept only if the bench shows a gain beyond noise on b1 (find by key) on either dialect.

```rust
// render/shape.rs
/// Structural key: a hash of the AST walk with every bind *payload* erased to its kind.
/// Everything that changes text is hashed: node arms, `&'static str` names (by pointer
/// and length), list lengths (IN arity), bind kinds incl. array element, `Const` values,
/// `Contains/StartsWith/EndsWith` literal emptiness, frame offsets, limit/offset presence.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct ShapeKey { hash: u64, dialect: Dialect, kind: StmtKind }
pub(crate) fn shape_key(ast: &SelectAst) -> Option<ShapeKey>; // None: invalid, pending,
                                                              // or > 64 IN items
pub(crate) struct ShapeCache { map: RwLock<HashMap<ShapeKey, Entry>>, cap: usize } // 512
struct Entry { sql: Arc<str>, erased: SelectAst /* binds blanked */, binds: u16 }
/// `erased` equality guards hash collisions; no allocation on the hit path except binds.
pub(crate) fn shape_eq(cached: &SelectAst, ast: &SelectAst) -> bool;
static SHAPES: ShapeCache = ShapeCache::new(512); // pure text cache: no Db, no TypeId map
```

Hit path in `render::select`: `shape_key` (walk) -> read lock -> `shape_eq` (walk) ->
`expr::<D, BindsOnly>` walk -> `Statement { sql: entry.sql.clone(), binds }`. The same
generic walker produces the binds, so their order cannot diverge from a full render. In
debug builds every hit is also fully rendered and compared (shadow render, §4.2); a
mismatch is a missing field in `shape_key`. A type-level fast path (a `#[model]`-generated
`static` slot for `find` by key, only on models without `default_scope`, whose function may
read run-time state) is deferred unless the structural cache leaves b1 measurably slower.

To hand out cached text without a copy, `Statement::sql` becomes `SqlText(Arc<str>)`
(`Deref<Target = str>`); `driver` (`sqlx::query(&sql)`), `exec/cache.rs` (key clone becomes a
refcount bump), `exec/instrument.rs` and `driver/copy.rs` read it as `&str`. This is S8's
only change outside `render/` and `ast.rs`.

## 4. Migration plan

### 4.1 Rule for every step

The new writer is authoritative in all builds as soon as a module is ported. In builds
with `cfg(all(debug_assertions, feature = "legacy-render"))` (every `cargo test`, every
`verify.sh` tier, loco-rs dev builds) `render::*` also runs `legacy::*` and compares:

```rust
// render/dual.rs
pub(crate) fn check<T: Dual>(entry: &'static str, ours: &Result<T>, legacy: impl FnOnce() -> Result<T>)
    -> Result<()>;
pub(crate) trait Dual { fn same(&self, other: &Self) -> Option<String>; } // None: identical
impl Dual for Statement   // sql bytes, binds (==, Debug of each), reports, skip_cache
impl Dual for Vec<String> // DDL
// Err vs Err: same Error::code(); Ok vs Err either way: mismatch.
```

On a mismatch it appends one JSON line `{entry, dialect, ast: format!("{ast:?}"), ours,
legacy}` to `$LOCO_ORM_DUAL_LOG` (if set) and returns `Err(Error::Configuration("dual
render mismatch: .."))`, so the test that rendered fails (no `panic!`: V2 denies it in
runtime crates). Because a test that expects an error could swallow that, `verify.sh` V3 and
V4 set `LOCO_ORM_DUAL_LOG=$OUT/dual-<tier>.jsonl` and fail the tier if the file is non-empty
or if `dual-fallback` lines (below) exist after S6. **Gate per step: an empty
`dual-*.jsonl` over the whole `verify.sh unit --through V4`** (SQLite, sqlite-rev, Postgres,
`ORACLE_PERTURB=1`), plus the step's own unit tests. Before S7 the gate is a numbered full
`verify.sh N --through V4`, all shards.

Unported shapes: during the port the writer functions return `Result<(), W>` with
`pub(crate) enum W { Fail(Error), NotPorted(&'static str) }` (render-internal; `Error` gains
no variant); on `NotPorted` `render::*` returns the legacy result and logs a `dual-fallback`
line with the node kind. S7 turns `W` back into `Error`. Each step lists the fallbacks it removes; S6
ends with zero.

### 4.2 Steps (each one PR, mergeable alone, in this order)

| Step | Owns (writes) | Content | Leaves |
|---|---|---|---|
| **S0 Harness** | `render/legacy/{mod,ddl,insert_select}.rs` (moved verbatim by `git mv`), `render/mod.rs` (thin dispatch: every entry calls legacy), `render/dual.rs`, `loco-orm/Cargo.toml` (`sea-query` optional; feature `legacy-render = ["dep:sea-query"]` in `default`), `scripts/orm/verify.sh` (dual log + gate), `PANIC_AUDIT.md` paths | No behaviour change. Dual check compares legacy with itself (sanity: log stays empty) | all shapes on legacy |
| **S1 Core** | `render/sql.rs`, `render/dialect.rs` | `Sink`, `SqlBuf`, `BindsOnly`, quoting, placeholders, §2.4 normalisation. Unit tests: identifiers (embedded `"`, `schema.t`, unicode), `$1..$70000`, every `Bind` kind normalised equal to `value_to_bind(bind_to_value(b))` | nothing routed yet |
| **S2 Expressions + DELETE/UPDATE** | `render/expr.rs`, `render/dml.rs` (DELETE, UPDATE, RETURNING) | All `Node` arms except `Exists`/`Scalar`/`InQuery` (-> `NotPorted`). `prec` table tests (§2.3). Differential test: 20,000 seeded random `Node` trees (depth <= 5, every arm, both dialects) rendered by `legacy::expr` and `expr`, wrapped as `DELETE .. WHERE <e>`; must be byte- and bind-identical | subqueries in DELETE/UPDATE filters |
| **S3 SELECT core** | `render/select.rs`; `expr.rs` subquery arms | Columns, keys, aliases, FROM/derived/tableless, joins, WHERE, GROUP BY, HAVING, ORDER (Q4 `ASC`), LIMIT/OFFSET (Q3), DISTINCT, `redundant_wrapper`, `Exists`/`Scalar`/`InQuery`; join-`ON` and `WHERE` condition-chain parentheses pinned by golden tests | compound, CTE, window, lock |
| **S4 Compound, CTE, window, lock** | `render/compound.rs` | `compound_arm`/`__set<n>`, `WITH [RECURSIVE]`, `names_its_columns`, `OVER (..)`, frames, `FILTER`, lock clause and its `Unsupported` checks | INSERT family |
| **S5 INSERT, upsert, INSERT..SELECT** | `render/dml.rs` (INSERT parts), `render/mod.rs` (`insert_select` entry) | Multi-row VALUES, `DEFAULT VALUES` (Q2, no patch), `ON CONFLICT` (Q1), conflict target `WHERE`, `DO UPDATE SET .. WHERE`, Q9. `d145_driver.rs` must still take the COPY path (copy.rs untouched) | DDL |
| **S6 DDL** | `render/ddl.rs` | `create_table`, `DROP`, `RENAME`, three `ALTER` ops as text; Q7, Q8, Q10 kept. `migrate` plan/dump tests and the schema-dump conformance rows are the coverage. Zero `dual-fallback` lines across the full verify | nothing; legacy only compared |
| **S7 Drop sea-query** | `render/legacy/` (deleted), `render/dual.rs` (deleted), `render/PANIC_AUDIT.md` (deleted), guard test `renderer_avoids_panicking_builder_apis` (deleted), `loco-orm/Cargo.toml`, `Cargo.lock`, `scripts/orm/{layers.py,banned.sh,verify.sh}` + `testdata/{layers,banned}`, SPEC §1.2/§1.3/§10.5/§10.6/§13, `research/orm-eval/state/DECISIONS.md` (D142 closure) | §5 | — |
| **S8 Allocation + shape cache** | `render/shape.rs`, `render/sql.rs` (capacity hints), `ast.rs` (`SqlText`), `driver/{mod,postgres,sqlite,copy}.rs`, `exec/{cache,instrument}.rs` (read `&str`), `loco-orm-bench` (alloc counter) | §3; kept only with a measured gain; debug shadow render on every hit | — |

Phase B (after S7; one PR each, gate = the conformance oracle, §6): **S9** Arel parentheses
(a real precedence table; retires most `redundant-parentheses` uses), **S10** `!=` and no
`ASC` (retires `not-equal-spelling`, `explicit-asc` where Arel omits them), **S11** Q1 single
space, Q7 SQLite keeps `CONSTRAINT "name"` (Rails writes it), Q9 schema-qualified quoting,
Q10 lifted (the writer doubles `"`), **S12** literal `0`/`1` in `instr`/`substr` where Arel
inlines. Each must leave every oracle row passing, cut the use count of the reason it
targets (report before/after from `ORACLE_REPORT`), and touch `driver/copy.rs` together with
any INSERT text change.

Parallelism: S1 must precede all; S2 precedes S3-S5; S3 precedes S4; S6 depends only on S1
and may run beside S2-S5. S7 needs S0-S6 merged and one clean numbered verify.

## 5. Dropping sea-query (S7)

- `loco-orm/Cargo.toml`: delete the `sea-query` dependency and the `legacy-render` feature.
  `sea-query-sqlx` is already absent. `cargo tree -p loco-orm -i sea-query` must fail
  ("did not match any packages"); `Cargo.lock` keeps sea-query only through the root
  crate's optional `sea-orm` (`with-db`), which is not loco-orm's concern.
- `scripts/orm/layers.py`: rule 1 becomes "`sea_query` appears nowhere": the `EXTERNAL`
  entry `(re.compile(r"\bsea_query\b(?!_)"), {"render"})` becomes `set()`, and
  `sea_query_sqlx`'s `{"driver"}` becomes `set()`; `check_manifest` also refuses
  `sea-query` and `sea-query-sqlx` in `Cargo.toml` (same message form as `axum`). Docstring
  rules 1-2 and the RANK comment are updated. Self-test: add `use sea_query::Expr;` to
  `testdata/layers/loco-orm/src/render/mod.rs` and `sea-query = "1"` to its `Cargo.toml`; the
  expected list gains `render/mod.rs:N: \`sea_query\` not allowed in module \`render\`` and
  `Cargo.toml:N: loco-orm must not depend on \`sea-query\``.
- `scripts/orm/banned.sh`: the `RENDER_ONLY` (`Expr::cust|Alias::new`) rule is removed
  (unreachable without the crate); its self-test expectation `src/query.rs:2` goes with it.
- `verify.sh`: the dual-log gate is removed; V0 runs the layers self-test as before.
- SPEC: §1.2 pinned list drops sea-query; §1.3 table row for `render` reads "`ast`, `types`,
  `error`: Loco's own SQL writer"; rule 4's panic sentence becomes "`render` has no panics
  (V2 lints)"; §10.5/§10.6/§13 drop the sea-query citations; `PANIC_AUDIT.md` is replaced by
  nothing (the writer has no third-party panic sites; V2's panic/unwrap/expect lints
  already cover ours).

## 6. Risks and how they are caught

| # | Risk | Caught by |
|---|---|---|
| R1 | **Parenthesisation/precedence divergence** on expression shapes the suite never builds (sea-query's rules: `Custom` always wrapped, left-assoc dropping, PG comparison-under-logical, `NOT`), and later, in S9, a precedence table that changes meaning | Phase A: dual render on every statement of the full verify, plus S2's `prec`-vs-legacy table test and the 20,000-tree differential test, which reach shapes the suite does not. Phase B: a wrong grouping changes rows, so the Rails row comparisons and cross-dialect agreement fail; `ORACLE_PERTURB=1` proves those rows are live |
| R2 | **Bind order, numbering or normalisation drift** (`$n` order inside `tpl` templates, LIMIT/OFFSET as binds, array -> text cast, `Null(Array)`, F32), and in S8 the cache's bind walk disagreeing with the text | Dual compares the bind vector as well as the bytes; Postgres numbering mismatches show as text diffs. S8: one generic walker for both sinks, shadow render on every hit in debug, a test pairing ASTs that differ only in bind payloads (and in literal emptiness, IN arity, array kind) asserting equal keys exactly when legacy text is equal |
| R3 | **Coverage holes in the gate**: shapes reached only on Postgres, only on error paths, only in `migrate` (DDL, rebuilds), or only in `driver/copy.rs`'s byte contract | V4 runs the dual log on Postgres; `Dual` compares `Err` codes, so `Unsupported` checks are covered; `NotPorted` fallbacks are logged and must reach zero; migrate plan/dump and schema-dump conformance rows render DDL on both dialects; `d145_driver.rs` asserts COPY is taken, so an INSERT text change that makes copy.rs decline fails a test |
| R4 | Q-quirks fixed by accident in phase A (a "cleaner" writer drops Q1's second space or Q7) and silently changes oracle-compared SQL | Byte diff fails; phase-B fixes are separate PRs whose oracle reports must show the targeted reason's count fall and no row regress |
| R5 | Shape-cache key misses a text-affecting field (S8) and serves wrong SQL in release | Debug shadow render on every hit across the whole verify; `erased` equality, not hash alone; `None` keys for anything unusual; cache kept only if the bench justifies it |

Out of scope: raw SQL (`raw`), reflection SQL (`render/reflect*.rs`, already text), and the
driver; Arel exactness beyond S9-S12 stays with the oracle reasons until a row needs it.
