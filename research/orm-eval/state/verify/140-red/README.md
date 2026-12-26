# Verify 140 (base 94a18f807): red at V3

V0, V1 and V2 pass. In V3, every conformance test passes on SQLite and in reversed order, and so do the guide and macros tests.
The one failure: `loco-orm --test c2_features` overflowed its stack in its `postgres` test. This is the same failure as cr_features in verify 138. XG is fixing every *_features test at once, so it doesn't come back.
