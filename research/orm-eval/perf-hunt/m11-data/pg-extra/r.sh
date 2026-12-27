T=/home/user/orm-bench-target; PG=postgres://orm:orm@localhost
for pass in 1 2 3; do
 for d in sq lo; do su postgres -c "psql -qc 'drop database if exists x_$d' -c 'create database x_$d owner orm'" >/dev/null 2>&1; done
 BENCH_PG_URL=$PG/x_sq taskset -c 0 $T/sqlx-raw/release/bench_pg > sq_$pass.json 2>/dev/null
 BENCH_BACKEND=postgres BENCH_PG_URL=$PG/x_lo taskset -c 0 $T/zen/release/bench > lo_$pass.json 2>/dev/null
done; echo d > DONE
