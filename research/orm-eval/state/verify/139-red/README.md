# Verify 139 (base 7a638668d): red at V3

V0, V1 and V2 pass. In V3, 2 tests fail:

| Test | Where | Owner | State |
|---|---|---|---|
| b7s_features sqlite (L282) | loco-orm unit tests | XL | The SQLite index reader now follows Rails, so an expression index keeps its columns as one string ("lower(label), qty DESC"). This older Loco test still expects them split. Rails wins: update the test. |
| adapter xb_verify a_non_standarderror_interrupt_marks_the_connection_for_re_verification | conformance sqlite | XB | L699 refute_predicate: Rails recorded true, Loco produced false on SQLite. |

All other conformance tests (SQLite, reversed order), the guide examples and the macros tests pass. PostgreSQL was not run.
