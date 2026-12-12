# Verify 144 (base 8f8b926ee), proof run after verify 143's bulk round

V0-V2 pass; V3/V4 had 7 failures in about 31,000 tests (failing.txt); V5 stopped by hand during the third determinism repeat (repeats 1 and 2 identical, 8622 lines); V5 cannot pass in any case: scripts/orm/mutants.sh and eval.sh have never existed.

| binary set | ok | failed |
|---|---|---|
| conformance sqlite | 8823 | 0 |
| conformance sqlite-rev | 8824 | 0 |
| conformance postgres | 5663 | 1 |
| loco-orm sqlite | 2462 | 1 (ui) |
| loco-orm postgres | 2730 | 4 |
| guide + macros | 501 | 0 |

Fixed after this base:
- encryption concurrency (PG): each dialect follows its own recorded thread schedule (XA c8524840).
- ui trybuild: 19 stderrs restored to rustc 1.98.1 output after a re-bless on another rustc (2c38038b3).
- qr_pg_rename_table uuid row: creates uuid-ossp in public on a fresh database (XL c9cd7ef5d).
- kpi12_preload pre_cancel: real driver race, ROLLBACK resent after a database error so a cancelled tx never returns to the pool in 25P02 (XD fdfbdbc8).
- kpi12_soft s_cancel: test counted rolled-back batteries as completed (XD fdfbdbc8).
- kpi12_apps app_cms: tag ids are scheduling-dependent (D1831); corpus_diff compares taggings by tag slug (XD 4d55f6d5).
