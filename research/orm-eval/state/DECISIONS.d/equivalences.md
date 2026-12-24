# Decisions, group equivalences

| # | Decision | Reason |
|---|---|---|---|
| D3946 | equivalences | every SQL equivalence is run on real rows on both databases; `empty-projection` and `xor-spelling` are removed | decisions/D3946.md |
| D3947 | equivalences | A check that takes only a yes or a no from the port is reported apart from a compared value; `WEAK-CHECKS.md` lists the tests with no other check; `unchecked` replaces a constant `true` | decisions/D3947.md |
| D3948 | equivalences | A row whose test is written is a `port`; `manifest.py lint` checks it. Three ports count as failing until loco-orm has what they test | decisions/D3948.md |
| D3949 | equivalences | The 4 files and 30 tests of `activerecord/test/activejob` are in the manifest: 21 `port` (13 of them count as failing), 9 `na(R14)`. | decisions/D3949.md |
| D3950 | equivalences | The committed traces have the `schema_queries_volatile` marks of a new recording (1705 tests); `diff_traces.rb --list` prints marks; `clock.sh` names `ORACLE_SHIFTED_PGROOT` when it cannot write. | decisions/D3950.md |
| D3951 | equivalences | A port compares the value Rails recorded instead of two values of its own (98 tests); two differences are known gaps, the rest that stays a yes or no is listed. | decisions/D3951.md |
| D3952 | equivalences | The recorder writes the secret of a key, the role and shard of a pool, the affixes of an attribute pattern and the count of `assert_no_changes` (15 checks); what cannot be recorded is listed. | decisions/D3952.md |
| D3953 | equivalences | `check_sample.sh` accepts the 16 explained differences: `varies.tsv` lists the fields that may differ; fixture trigger lists, logged times and match positions in log lines are left out. No trace is marked. | decisions/D3953.md |
| D3954 | equivalences | `dependent = destroy_async` works with `through` and on `belongs_to`; batch size is a model option; a job whose owner still exists fails with `Error::OwnerNotDestroyed`. | decisions/D3954.md |
| D3955 | equivalences | `Query::merge` takes a `ReadonlyQuery` and gives one; the ports of `add_enum_value` and of the automatic inverse of a composite key use the ORM. | decisions/D3955.md |
| D3956 | equivalences | `HasOneOf::build_replacing` is `build_x` on a stored owner; a touch leaves rows alone that the relation does not read; the read before a touch is not copied. | decisions/D3956.md |
