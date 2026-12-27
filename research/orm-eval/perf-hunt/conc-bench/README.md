b1/b2/b5 with N concurrent tasks (copy of `research/orm-eval/loco-orm` with `BENCH_OP`). Before = 593a50ea (global-mutex `Label`),
after = 174d52df+ (`read_label`). PG 16 on the same 4 cores, pool 32, 5 s per count, 3 runs interleaved. `run.sh`, `results_pg.txt` (ops/s).
