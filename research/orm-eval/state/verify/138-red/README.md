# Verify 138 (base e65f58e71): red at V3

V0, V1 and V2 pass. In V3, every conformance test passes on SQLite and in reversed order (0 failures), and so do the guide (483) and macros tests.
The one failure: `loco-orm --test cr_features` aborts with a stack overflow in its `sqlite` test (SIGABRT).
This is the same failure b7e_features had before XG ran it on a larger stack.

| Test | Where | Owner | State |
|---|---|---|---|
| cr_features sqlite | loco-orm unit tests | XG | stack overflow; run it on a big-stack thread like b7e_features |
