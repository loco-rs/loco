# Maturity instruments: the contract round.sh reads

The scripts that ran whole rounds (`round.sh`, `coverage.py`, `curve.py`, `ratchet.py`, `verify.sh`) are in the
Git history only. An instrument can be run by hand, as section 1 shows.

Applies to the instruments of round steps 2–4 (PLAN §5A.8): `qgen`, `fault` and `edge`. Step 1 (the
corpus diff) and step 6 (the tagged-test traces) are wired directly in `scripts/orm/round.sh`.
An instrument that keeps to this file needs no change to round.sh, and an instrument that is
absent is recorded as `missing`, never as `pass`.

Check an instrument's output with `python3 loco-orm-corpus/maturity/tools/check_instrument.py DIR`.

## 1. Entry point

```
loco-orm-corpus/maturity/instruments/<name>/run      # executable; <name> = qgen | fault | edge
```

round.sh runs it once per dialect, from the repository root:

```
run --round N --dialect sqlite|postgres --seed HEX16 --out DIR --round-toml PATH
    [--pg-url ADMIN_URL] [--budget-seconds S] [--calibrate]
run --self-test
```

- `--seed` is `seeds.json["<name>/<dialect>"]` of the round: 16 hex digits, fresh each round. Every
  pseudo-random choice derives from it and a case index, and from nothing else. The same seed at the
  same commit gives the same cases in the same order.
- `--round-toml` is `loco-orm-corpus/maturity/round.toml`. The instrument reads its own section
  (`[qgen]`, `[fault]`, `[edge]`) for volume and options. The values never come from flags or the
  environment.
- `--pg-url` (postgres only) names a database the role can use to create others. The instrument
  creates its own databases (prefix `mi_<name>_<pid>_`) and drops them on exit, as
  `corpus_diff.py` does. It never writes into the database the URL names.
- `--budget-seconds` is the step's share of `[budget].max_hours`. On reaching it, the instrument
  stops, writes its outputs with `"truncated": true`, and exits 1. The plan counts an over-budget
  round as a calibration error, so the step fails and nothing is cut silently.
- `--calibrate` changes nothing in what runs. round.sh uses `units` and `seconds` from
  `result.json` for calibration.
- `--self-test` runs without a database or network, takes under 60 s, and exits 0. verify.sh may
  call it.
- `run` never invokes cargo. Rust parts are workspace binaries that the verify build has already
  built. If the binary is missing, `run` exits 2 and names it on stderr.

**Exit codes:** 0 every case passed; 1 at least one finding, or truncated; 2 the instrument itself
could not run (usage, setup, missing binary, crash). round.sh records 0 as `pass` and 1 or 2 as
`fail`. A 2 also means `result.json` may be absent.

## 2. Outputs, all in `--out DIR`

round.sh passes `DIR = state/maturity/rounds/<N>/<name>/<dialect>/`. The instrument writes nothing
outside DIR, apart from its scratch databases and files under `$TMPDIR`.

### `result.json` (required on exit 0 and 1)

```json
{"instrument": "qgen", "dialect": "sqlite", "round": 3, "seed": "9f2c...",
 "version": "qgen 0.1.0", "volume": {"read_trees": 20000, "write_sequences": 2000},
 "units": 22000, "cases_run": 22000, "cases_failed": 2, "seconds": 812.4,
 "truncated": false}
```

- `units`: the throughput unit calibration divides by `seconds`. It is fixed per instrument:
  - qgen: trees + write sequences executed;
  - fault: (row, repeat) executions + random schedules;
  - edge: (cell, member) cases.
- `volume` echoes the values read from round.toml, so a round shows what it was sized to.
- `cases_failed` equals the number of lines in `findings.jsonl`.

### `findings.jsonl`: one line per failing case, before any dedup

```json
{"id": "qgen-sqlite-0007", "instrument": "qgen-ar", "dialect": "sqlite", "seed": "9f2c...",
 "case": 7, "cells": {"F": ["F.find.all"], "D": ["D.sqlite"], "S": ["S.null.all"]},
 "severity_hint": "S1", "summary": "all() with ne(x) drops NULL rows; AR keeps them",
 "replay": "loco-orm-corpus/maturity/instruments/qgen/run --replay cases/0007.json --dialect sqlite",
 "case_file": "cases/0007.json"}
```

- `instrument` is the PLAN §5A.8 family name, which may be finer than the entry point. qgen
  reports `qgen-ar`, `qgen-dialect` and `qgen-meta`. fault reports `fault` and `cancel`. edge
  reports `edge`. `curve.py` splits the residual estimate on this field.
- `cells` holds full taxonomy ids (`F.find.first`, not `find.first`), keyed by axis. Give only the
  axes the case pins down.
- `severity_hint`: S1, S2 or S3 per PLAN §5A.8. It is a hint. Triage sets the severity.
- `case_file` is the shrunk case (JSON, seed included) relative to DIR. It must replay on its own
  through `run --replay FILE --dialect D [--pg-url U]`, which exits 1 while the defect is present
  and 0 once it is fixed. Triage copies it into `maturity/regressions/`.

### `traces.jsonl`: one line per case run, pass or fail

The same line format `report.py` writes and `coverage.py` reads:

```json
{"run": "round-3", "step": "qgen-sqlite-0007", "F": ["F.find.all"], "D": ["D.sqlite"],
 "S": ["S.null.all"], "C": [], "E": ["E.none"], "A": [], "outcome": "pass"}
```

- Values are full ids. A value outside `taxonomy.toml` makes coverage.py exit 1, and that fails
  round step 7.
- `outcome` is `"pass"` or `"fail"`. Only `pass` lines cover a cell.
- A cell that `applicability.toml` excludes must not be traced. Split the line instead, as D3827
  did for tags.
- round.sh copies the file to `rounds/<N>/traces/<name>-<dialect>.jsonl`. Volume can be large.
  Lines with identical axes and outcome may be collapsed to one with `"count": K`.

## 3. Defects: who writes `maturity/bugs.jsonl`

Instruments never write `bugs.jsonl`. It is append-only (`ratchet.py` fails on any edit or
removal), and it holds one line per distinct root cause, not per finding.

1. round.sh gathers every `findings.jsonl` into `rounds/<N>/findings.jsonl`.
2. Triage (M-O5) groups findings by root cause, sets the severity, and re-tests each defect against
   the other family at the pre-fix commit, using `replay`.
3. When the fix lands with its regression test, triage appends one line:

```json
{"id": "B12", "round": 3, "instrument": "qgen-ar", "cells": {"F": ["F.find.all"]},
 "severity": "S1", "cross": true, "fix_commit": "abc1234",
 "regression_test": "loco-orm/tests/regressions/b12.rs", "findings": ["qgen-sqlite-0007"]}
```

- `cross`: `true` or `false` once re-tested, `null` if not re-tested (curve.py: unretested).
- A line is written only when every field is final, so it never needs an edit. Open defects stay
  in `rounds/<N>/open.jsonl`, which can be rewritten. They count toward `maturity.open_bugs` in
  STATE.json.
- Ids are `B<n>`, consecutive across rounds.

## 4. round.sh wiring

For each `<name>` in qgen, fault, edge and each dialect, round.sh:

- runs `instruments/<name>/run` if it is executable;
- records `rec <step> <name> <dialect> pass|fail rc seconds units`, with units taken from
  `result.json`;
- copies the traces and appends the findings.

If `run` is not there, the step stays `missing` and the round `incomplete`, as now. The postgres
leg is skipped, recorded as `missing`, when `ORM_PG_URL` is unset.
