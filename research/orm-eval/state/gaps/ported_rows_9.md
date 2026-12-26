# Ported rows with a decision or no port, group 9

`ported_rows_9.tsv` has one line for each of the 623 rows: id, verdict, manifest status, note. "weaker" and "reachable" are
the state before the edit; the edits are in the tests. Notes of `ok`
rows that list lines name the recorded assertions of the Rails test.

Verdicts: ok 409, weaker 185, missing 15, reachable 11, reason 3.

An opaque or volatile recorded value makes `check` skip the assertion without failing. The skips of a run
(`--show-output`, lines `oracle: SKIP`) name them: none is left in these rows.

## Missing behaviour

| area | gap: rows | what is missing | what would fix it | SPEC |
|---|---|---|---|---|

Without a row that fails for them: `HabtmOf` and `ThroughManyOf` have no `proxy_association`;
`Fixtures::get_composite` reads integer keys only; a scoped has_many through `replace(..)` is by reading the code only.
