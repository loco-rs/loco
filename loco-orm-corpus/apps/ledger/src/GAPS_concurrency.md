# Ledger G37-G43: gaps and deferrals (D1351/D1352)

No raw SQL is used on the Loco side of G37-G43 (typed `transaction_with`, `Retry`, `for_update`,
`alias!`/`join_as`, `count_of`), so there are no `deferred(raw)` lines.

- G37, G38, G39, G42, G43 need PostgreSQL (serialization failures, a row-lock deadlock, a cut
  connection, a statement timeout). SQLite's transaction is already the single writer and has no
  `for_update`, so both sides skip them on SQLite (`steps_c::applicable`, `PG_ONLY` in run.rb).
  G40 and G41 run on both; G41 takes row locks on PG only.
- G39 locks W-ALICE / W-CAROL (not W-BOB): G37 drains W-BOB, and the steps run in sequence.
- G41 is only a meaningful race when run standalone (`--steps G41`): after G37 W-BOB is empty
  and all eight holds are rejected on both sides.
- G42: Loco uses the in-process fault proxy (`loco-orm/tests/faultproxy`); the Ruby side a small
  TCP proxy that closes both sockets when a client chunk contains COMMIT (not forwarded), with
  `sslmode=disable`.
- G43 depends on a 1 ms statement timeout firing; both sides report `statement_timeout`.
- corpus_diff masks scheduling-dependent ids and the joint-wallet winner (D1352).
