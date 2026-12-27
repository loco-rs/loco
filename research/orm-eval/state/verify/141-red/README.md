# Verify 141 (sprint record, ORM_KEEP_GOING=1) at base 90f35df0a + bed43bc3f

Tiers: V0 pass, V1 pass, V2 pass, V3 fail, V4 fail, V5 fail. Record only (D1970): failures are not routed during the sprint.

| Suite | Passed | Failed |
|---|---|---|
| conformance sqlite | 8157 | 9 |
| conformance sqlite (reverse order) | 8156 | 10 |
| conformance postgres | 5116 | 15 |
| loco-orm sqlite | 1211 | 1 |
| loco-orm postgres | 2705 | 13 |
| loco-orm guide | 483 | 2 |
| loco-orm-macros (both) | 18 | 0 |
| loco_rs sqlite / postgres | 1125 | 122 each |

loco_rs (the framework, first reached in a keep-going run) fails in bgworker (68), cache (31), auth (12), db (8): mostly suites that need Redis or a service this container does not run. Not an ORM sprint item; checked in the fix phase.
V5 also reports mutants.sh and eval.sh missing.
Unique failing tests: 155 (list in failing.txt).
