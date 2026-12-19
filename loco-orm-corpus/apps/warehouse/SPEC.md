# Corpus app: warehouse — ORM-neutral specification

KPI 16 maturity round. Shared rules: [`../CONVENTIONS.md`](../CONVENTIONS.md). `NOW` as in CONVENTIONS.

## Domain
Stock control for four warehouses (EAST, WEST, SOUTH, NORTH; NORTH holds nothing). Items carry a unit cost; a stock level is one row per (warehouse, item) with `on_hand`, `reserved` and an optimistic `lock_version`. Stock moves are an append-only ledger (receipt, issue, transfer legs); reservations hold quantity; a bill of materials links parent items to components over several levels.

**Stresses:** concurrent decrements (CHECK on_hand >= 0 as the arbiter), reservations under `FOR UPDATE`, optimistic-lock staleness, recursive-CTE multi-level BOM explosion and cycle detection, valuation sums over decimal cost x integer quantity, group/having, window running sums, savepoint partial rollback, opposite-direction transfers with ordered locks, cascade vs FK violation, closed error labels.

## Steps
W01 receive; W02 transfer; W03 oversell rollback; W04 20-racer decrement; W05 10-racer reservation; W06 stale update; W07 BOM explosion; W08 cycle detection; W09 buildable quantity; W10 valuation; W11 group/having; W12 insert_many + on-conflict-ignore; W13 six error labels; W14 cascade vs FK; W15 release reservations; W16 limited update_all; W17 running sum; W18 savepoint; W19 nulls_last/count_distinct/exists; W20 opposite transfers.

Racing steps purge what they write so repeated runs agree. Expected values come from the recorded ActiveRecord run.
