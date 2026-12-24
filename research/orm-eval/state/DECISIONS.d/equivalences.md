# Decisions, group equivalences

| # | Decision | Reason |
|---|---|---|---|
| D3946 | equivalences | every SQL equivalence is run on real rows on both databases; `empty-projection` and `xor-spelling` are removed | decisions/D3946.md |
| D3947 | equivalences | A check that takes only a yes or a no from the port is reported apart from a compared value; `WEAK-CHECKS.md` lists the tests with no other check; `unchecked` replaces a constant `true` | decisions/D3947.md |
| D3948 | equivalences | A row whose test is written is a `port`; `manifest.py lint` checks it. Three ports count as failing until loco-orm has what they test | decisions/D3948.md |
| D3949 | equivalences | The 4 files and 30 tests of `activerecord/test/activejob` are in the manifest: 21 `port` (13 of them count as failing), 9 `na(R14)`. | decisions/D3949.md |
