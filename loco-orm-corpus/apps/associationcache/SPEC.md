# associationcache (D1938)

Association caching: what a loaded collection answers from memory, `reset`/`reload`, writes that keep a
loaded target in step, a belongs_to read after its foreign key changed, a preloaded collection against a
relation derived from it. Each step reports the SELECTs it sent. Tables: `authors`, `posts`. Rails wins.

| Step | Does | Out |
|---|---|---|
| C01 | collection lifecycle: loaded?, load, size, reset, reload, count, where | `[{op, loaded, selects, size}]` |
| C02 | create/delete on a loaded collection keep the target Cov: S.rows.empty | titles, selects, sizes |
| C03 | belongs_to: read, FK change, read again, replace with the other author | names, selects |
| C04 | preloaded: reuse, `where` re-queries, `size`/`any?`/`first` from memory, `count`/`exists?` query Cov: S.rel.fanout | selects per op |
