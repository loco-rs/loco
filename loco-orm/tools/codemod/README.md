# Setter codemod

`setters.py` moves call sites from the per-field builder and changeset setters
(`Post::new().title(..)`, `post.change().title(..)`) to the generic form
(`.set(Post::title, ..)`, `.set_morph(..)` for polymorphic targets,
`.set_decimal(..)` for transient decimals). The compiler finds the sites, so
split chains (`let mut d = Post::new(); … d = d.title(..)`), conditional
setters and setters inside `Graph::update(..)` are all covered. Only types the
compiler names as `Build<M>` / `MChangeset<..>` are touched.

Other changes need a hand edit: `Post::create(new, db)`,
`Post::find_or_create_by(new, db)` and `post.update(changes, db)` now take the
executor last.

## 1. Dump the setter map

The `#[model]` macro writes `Model method kind target` lines when
`ORM_CODEMOD_DUMP` is set (temporary; removed once the codemod is finished).
The macro only runs when a crate recompiles, so force it:

```sh
rm -f /tmp/dump.txt
touch loco-orm-conformance/src/lib.rs   # and any test/bench/example file defining models
ORM_CODEMOD_DUMP=/tmp/dump.txt scripts/orm/cargo.sh check -j4 -p <crate> --all-targets
sort -u /tmp/dump.txt -o /tmp/dump.txt
```

## 2. Loop: build, rewrite, repeat

```sh
scripts/orm/cargo.sh check -j4 -p <crate> --all-targets --message-format=json > /tmp/r1.json
python3 loco-orm/tools/codemod/setters.py --dump /tmp/dump.txt --json /tmp/r1.json --report  # dry run
python3 loco-orm/tools/codemod/setters.py --dump /tmp/dump.txt --json /tmp/r1.json
```

Rebuild into a new log and run again until no E0599 remains. Every log is applied
**once**: offsets come from the log, so a second run on the same log reports
`shape` and changes nothing at those sites.

Doctests print text, not JSON:

```sh
scripts/orm/cargo.sh test -j4 -p <crate> --doc > /tmp/doc1.txt 2>&1
python3 loco-orm/tools/codemod/setters.py --dump /tmp/dump.txt --doctest /tmp/doc1.txt --fallback
```

## Unhandled sites

Each one is printed as `UNHANDLED file:line Model.method reason`:

| reason | fix |
|---|---|
| `nodump` | model missing from the dump (defined in a doctest, or not rebuilt). Re-dump, or pass `--fallback` to emit `.set(Model::method, ..)` |
| `fallback` | rewritten with the plain form (chained calls after it are rewritten the same way, except `with_*`, `on_*`, `validate*`, `touch*` and the like); check that it is not a polymorphic (`set_morph`) or `belongs_to` (`PartialRow::set`) setter |
| `macro` | site inside a `macro_rules!` body: write `.set($M::col, ..)` by hand |
| `noline` / `nolabel` | doctest location not matched: edit by hand |
| `shape` | text no longer matches the log (already rewritten) |

`PartialRow::set(draft, Model::relation, &record)` (assigning a `belongs_to` from a
record) is shadowed by the inherent `Build::set`, so it is called in UFCS form.
