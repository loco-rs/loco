#!/bin/bash
# Full matrix on one head: b1-b5 then c1-c11. 3 passes, pinned/unpinned, sqlite/pg. One process at a time.
T=/home/user/orm-bench-target
LO=$T/zen/release/bench
# Raw sqlx SQLite runs with the pragmas loco applies (coordinator, after the c7 check). Unused by PG.
export BENCH_RAW_TUNED=1
SQ=$T/sqlx-raw/release/bench; SQP=$T/sqlx-raw/release/bench_pg; SE=$T/sea-orm/release/bench
SQX=$T/sqlx-raw/release/bench_extra; SEX=$T/sea-orm/release/bench_extra
AR=/home/user/loco/research/orm-eval/activerecord
PG=postgres://orm:orm@localhost
W=/home/user/orm-bench-work/m2; cd $W
mkpg(){ for d in "$@"; do su postgres -c "psql -qc 'drop database if exists m2_$d' -c 'create database m2_$d owner orm'" >/dev/null 2>&1; done; }
for pass in 1 2 3; do
 for pin in pinned unpinned; do
  P=""; [ $pin = pinned ] && P="taskset -c 0"
  # ---- b1-b5
  rm -f b_*.db*
  BENCH_BACKEND=sqlite BENCH_SQLITE=$W/b_lo.db $P $LO > b_lo_sqlite_${pin}_$pass.json 2> b_lo_sqlite_${pin}_$pass.err
  BENCH_SQLITE=$W/b_sq.db $P $SQ > b_sq_sqlite_${pin}_$pass.json 2>/dev/null
  BENCH_BACKEND=sqlite BENCH_SQLITE=$W/b_se.db $P $SE > b_se_sqlite_${pin}_$pass.json 2>/dev/null
  mkpg blo bsqon bsqoff bse
  BENCH_BACKEND=postgres BENCH_PG_URL=$PG/m2_blo $P $LO > b_lo_pg_${pin}_$pass.json 2> b_lo_pg_${pin}_$pass.err
  BENCH_POOL_CHECK=on BENCH_PG_URL=$PG/m2_bsqon $P $SQP > b_sqon_pg_${pin}_$pass.json 2>/dev/null
  BENCH_POOL_CHECK=off BENCH_PG_URL=$PG/m2_bsqoff $P $SQP > b_sqoff_pg_${pin}_$pass.json 2>/dev/null
  BENCH_BACKEND=postgres BENCH_PG_URL=$PG/m2_bse $P $SE > b_se_pg_${pin}_$pass.json 2>/dev/null
  # ---- c1-c11
  for be in sqlite pg; do
   tag=${be}_${pin}_$pass
   if [ $be = sqlite ]; then
     rm -f lo.db* sq.db* se.db* rb.db*
     BENCH_BACKEND=sqlite BENCH_MODE=extra BENCH_SQLITE=$W/lo.db $P $LO > lo_$tag.json 2> lo_$tag.err
     BENCH_BACKEND=sqlite BENCH_SQLITE=$W/sq.db $P $SQX > sq_$tag.json 2> sq_$tag.err
     BENCH_BACKEND=sqlite BENCH_SQLITE=$W/se.db $P $SEX > se_$tag.json 2> se_$tag.err
     (cd $AR && BENCH_BACKEND=sqlite BENCH_MODE=extra BENCH_SQLITE=$W/rb.db $P bundle exec ruby bench.rb > $W/rb_$tag.json 2> $W/rb_$tag.err)
   else
     mkpg lo sq se rb
     BENCH_BACKEND=postgres BENCH_MODE=extra BENCH_PG_URL=$PG/m2_lo $P $LO > lo_$tag.json 2> lo_$tag.err
     BENCH_BACKEND=postgres BENCH_POOL_CHECK=off BENCH_PG_URL=$PG/m2_sq $P $SQX > sq_$tag.json 2> sq_$tag.err
     BENCH_BACKEND=postgres BENCH_PG_URL=$PG/m2_se $P $SEX > se_$tag.json 2> se_$tag.err
     (cd $AR && BENCH_BACKEND=postgres BENCH_MODE=extra BENCH_PG_URL=$PG/m2_rb $P bundle exec ruby bench.rb > $W/rb_$tag.json 2> $W/rb_$tag.err)
   fi
  done
 done
 echo "pass $pass done" >> PROGRESS
done
echo done > DONE
