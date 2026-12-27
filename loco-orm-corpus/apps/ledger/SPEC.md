# Corpus app: ledger — ORM-neutral specification

Unit M-O1b. Status: draft v1 (2026-12-02). Read with PLAN §5A.3. Expected values are never written here; they come from the recorded ActiveRecord run (AGENT-RULES rule 5).

## 0. Conventions

All shared rules (run model, clock, output encoding, closed error labels, ordering and NULL placement, id ranges, dialect type mapping, concurrency, `invariants.sql` format) are in [`../CONVENTIONS.md`](../CONVENTIONS.md); this spec cites them as "CONVENTIONS section N". Coverage ids are the ids of `maturity/taxonomy.toml`; the provisional ids earlier drafts used are mapped in [`../ID-MAP.md`](../ID-MAP.md).

App-specific additions: none beyond `NOW` (section 1), the anchor rows and shape table of section 5, and the **[D]** dialect notes in the sections that use them.


## 1. Domain

The general ledger behind a payments product: several books (legal entities) each with a chart of accounts; every money movement is a journal of two or more entries whose amounts sum to zero per currency; customer wallets are liability accounts with authorisation holds against them; months are periods that get closed and snapshotted; foreign-currency accounts are revalued at month end. Four years of journals sit in it, three of them in closed periods. Correctness under concurrency is the product.

**What it stresses:** the double-entry invariant held across multi-row writes; serializable transactions with retry on serialization failure and deadlock; write skew that only `SERIALIZABLE` prevents; savepoints nested up to depth 5 with partial rollback; row locks (`FOR UPDATE`) on balances; cached balances and counters kept equal to their entries; exact decimal arithmetic (scale 4, allocation of remainders, half-away-from-zero rounding, zero-decimal currencies); window functions for running balances; idempotency keys under unique races; keyset pagination; connection loss during commit; statement timeouts.

`NOW` = `2026-03-01T12:00:00.000000Z`. `TODAY` = `2026-03-01`.

## 2. Schema

Nine tables.

### 2.1 `currencies`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `code` | char(3) | no | | PK (string key) |
| `name` | string(64) | no | | |
| `minor_units` | smallint | no | | 0 (JPY), 2 (USD, EUR, GBP), 3 (KWD); `CHECK BETWEEN 0 AND 4` |

### 2.2 `books`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `slug` | string(32) | no | | UQ |
| `name` | string(128) | no | | |
| `base_currency` | char(3) | no | | FK → `currencies.code` |
| `created_at` | timestamp | no | | |
| `updated_at` | timestamp | no | | |

### 2.3 `accounts`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `book_id` | bigint | no | | FK → `books.id` |
| `code` | string(32) | no | | UQ with `book_id` (`ux_accounts_code`) |
| `name` | string(128) | no | | |
| `kind` | string(16) | no | | `CHECK IN ('asset','liability','equity','revenue','expense')` |
| `currency` | char(3) | no | | FK → `currencies.code` |
| `parent_id` | bigint | yes | NULL | FK → `accounts.id`; header accounts group children |
| `is_header` | boolean | no | false | headers never receive entries |
| `allow_negative` | boolean | no | true | false for customer wallets |
| `overdraft_group` | string(32) | yes | NULL | accounts sharing a group must have a non-negative combined display balance |
| `balance` | decimal(20,4) | no | 0 | cache: sum of `amount` of its entries in posted journals (debit-positive) |
| `entries_count` | integer | no | 0 | cache: number of those entries |
| `lock_version` | integer | no | 0 | |
| `closed_at` | timestamp | yes | NULL | closed accounts accept no entries |
| `created_at` | timestamp | no | | |
| `updated_at` | timestamp | no | | |

**Sign convention.** `entries.amount` is positive for a debit and negative for a credit. `balance` is debit-positive. The **display balance** is `balance` for `asset` and `expense`, and `−balance` for `liability`, `equity` and `revenue`.

### 2.4 `periods`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `book_id` | bigint | no | | FK → `books.id` |
| `starts_on` | date | no | | first day of a calendar month; UQ with `book_id` |
| `ends_on` | date | no | | last day of that month |
| `status` | string(8) | no | `'open'` | `CHECK IN ('open','closed')` |
| `closed_at` | timestamp | yes | NULL | |

### 2.5 `journals`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `book_id` | bigint | no | | FK → `books.id` |
| `period_id` | bigint | no | | FK → `periods.id`; the period containing `effective_date` |
| `external_ref` | string(64) | yes | NULL | idempotency key; UQ with `book_id` (`ux_journals_ref`) |
| `description` | string(255) | no | | |
| `effective_date` | date | no | | |
| `status` | string(8) | no | `'posted'` | `CHECK IN ('pending','posted')`; pending journals do not affect balances |
| `posted_at` | timestamp | yes | NULL | set iff posted |
| `reverses_id` | bigint | yes | NULL | FK → `journals.id`; **UQ** — a journal is reversed at most once |
| `created_at` | timestamp | no | | |

Indexes: `ix_journals_date (book_id, effective_date, id)`.

### 2.6 `entries`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `journal_id` | bigint | no | | FK → `journals.id` ON DELETE RESTRICT |
| `line_no` | smallint | no | | 1-based; UQ with `journal_id` |
| `account_id` | bigint | no | | FK → `accounts.id` ON DELETE RESTRICT |
| `amount` | decimal(20,4) | no | | `CHECK (amount <> 0)` |
| `currency` | char(3) | no | | FK → `currencies.code`; equals the account's currency |
| `memo` | string(255) | yes | NULL | added in 2024; NULL on older rows |

Indexes: `ix_entries_account (account_id, journal_id)`.

### 2.7 `holds`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `reference` | string(64) | no | | UQ |
| `account_id` | bigint | no | | FK → `accounts.id` |
| `amount` | decimal(20,4) | no | | `CHECK (amount > 0)` |
| `status` | string(10) | no | `'active'` | `CHECK IN ('active','captured','released','expired')` |
| `expires_at` | timestamp | no | | |
| `journal_id` | bigint | yes | NULL | FK → `journals.id`; set iff captured |
| `created_at` | timestamp | no | | |
| `updated_at` | timestamp | no | | |

**Available balance** of an account = display balance − sum of its `active` holds (expired-by-time but not yet marked holds still count).

### 2.8 `balance_snapshots` (composite key of 2)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `account_id` | bigint | no | | PK part 1; FK → `accounts.id` |
| `as_of` | date | no | | PK part 2; a closed period's `ends_on` |
| `balance` | decimal(20,4) | no | | debit-positive, posted entries with `effective_date ≤ as_of` |
| `entries_count` | integer | no | | |

### 2.9 `exchange_rates` (composite key of 3)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `base` | char(3) | no | | PK part 1; FK → `currencies.code` |
| `quote` | char(3) | no | | PK part 2; FK → `currencies.code` |
| `as_of` | date | no | | PK part 3 |
| `rate` | decimal(18,8) | no | | units of `quote` per 1 `base`; `CHECK (rate > 0)` |

## 3. Relations

- A book has many accounts, periods and journals; each belongs to one book. A book has one base currency.
- An account optionally has a parent account (header) and many children; it has many entries, holds and snapshots.
- A journal belongs to a book and a period; it has many entries ordered by `line_no`. A journal optionally reverses one earlier journal and is reversed by at most one later journal.
- An entry belongs to a journal, an account and a currency.
- A hold belongs to an account and, once captured, to the journal that captured it.
- A balance snapshot belongs to an account; an exchange rate references two currencies.

## 4. Invariants

| Id | Invariant |
|---|---|
| ledger.inv01 | Per journal and currency, entry amounts sum to exactly 0. |
| ledger.inv02 | Every journal has at least 2 entries. |
| ledger.inv03 | An entry's currency equals its account's currency, and its account belongs to the journal's book. |
| ledger.inv04 | `accounts.balance` = sum of its entries in posted journals, and `entries_count` = their number. |
| ledger.inv05 | Header accounts have no entries; a closed account has no entries in journals created after its `closed_at`. |
| ledger.inv06 | A journal's `effective_date` lies in its period, and the period belongs to the journal's book. |
| ledger.inv07 | A closed period contains no pending journals. |
| ledger.inv08 | `posted_at` is set iff `status` is `posted`. |
| ledger.inv09 | Accounts with `allow_negative` false have available balance ≥ 0 (display balance − active holds). |
| ledger.inv10 | Each overdraft group has combined display balance ≥ 0. |
| ledger.inv11 | An entry amount has no more fractional digits than its currency's `minor_units` (e.g. JPY amounts are whole). |
| ledger.inv12 | A hold has `journal_id` set iff `captured`. |
| ledger.inv13 | For every closed period and every non-header account of its book with a posted entry on or before `ends_on`, a snapshot exists at `ends_on` and equals the live sum; no snapshot exists for an open period's `ends_on`. |
| ledger.inv14 | A reversal journal's entries are exactly the reversed journal's entries with amounts negated (same accounts, same `line_no`). |
| ledger.inv15 | A book's periods do not overlap. |

## 5. Seed data (`gen.rs`)

History: periods monthly from `2023-01-01` to `2026-12-31` for every book; periods up to `2025-12` closed with snapshots; `2026-01`, `2026-02`, `2026-03` and later open.

### 5.1 Anchor rows

- **Currencies:** USD 2, EUR 2, GBP 2, JPY 0, KWD 3.
- **Books:** `acme-us` (USD), `acme-eu` (EUR), `acme-jp` (JPY).
- **Chart of `acme-us`** (code, kind, currency, parent): headers `1` Assets, `2` Liabilities, `21` Customer wallets (parent `2`), `3` Equity, `4` Revenue, `5` Expenses; postable `1000` Cash, `1100` Receivables, `1200` EUR bank (EUR), `2900` FX clearing USD, `2901` FX clearing EUR (EUR), `3000` Retained earnings, `4000` Sales, `4100` Fees, `5000` Cost of sales, `5100`, `5101`, `5102` cost centres A/B/C, `9000` Suspense (asset); wallets under `21` (liability, USD): `W-ALICE`, `W-BOB`, `W-CAROL` (`allow_negative` false), `W-JOINT-A`, `W-JOINT-B` (`allow_negative` true, `overdraft_group` `joint-1`); plus `W-CLOSED` (closed at `2025-06-30T00:00:00Z`).
- **Wallet display balances at seed** (made by funding journals: debit `1000`, credit wallet): `W-ALICE` 1000.0000 with holds `H-1` 200.0000 (expires NOW + 1 d) and `H-2` 50.0000 (expires NOW − 1 h, still `active`); `W-BOB` 500.0000, no holds; `W-CAROL` 0; `W-JOINT-A` 100.0000; `W-JOINT-B` 100.0000.
- **Journals:** `anchor-j-1` (2026-02-10, posted: debit `1100` 250.0000, credit `4000` 250.0000); `anchor-j-2` (2026-02-11, posted: debit `5000` 80.0000, credit `1000` 80.0000; not reversed); `anchor-j-3` (2026-01-20, posted, already reversed by `anchor-j-3-rev`); `anchor-j-pending` (2026-02-15, pending); `anchor-j-fx` (2026-02-20, posted: debit `1200` 100.0000 EUR, credit `2901` 100.0000 EUR, debit `2900` 108.2500 USD, credit `1000` 108.2500 USD).
- **Exchange rates:** EUR→USD daily for the whole history, including `as_of` 2026-02-27 (`1.08250000`) and none on 2026-02-28 (a weekend: the 2026-02-27 rate applies).
- `2026-01` contains no pending journal (so G23 can close it); `2026-02` contains `anchor-j-pending`.
- `acme-jp` has `1000` Cash (JPY), `4000` Sales (JPY) and journal `anchor-jp-1` of 1500 JPY.

### 5.2 Generated rows

| Table | Scale 1 | Scale 10 | Scale 100 | Distribution |
|---|---|---|---|---|
| `accounts` | ≈ 120 | ≈ 1,200 | ≈ 12,000 | anchors + wallet accounts (95% of generated rows), parent `21` |
| `journals` | 20,000 | 200,000 | 2,000,000 | uniform over history, 1.5× density in December; 0.5% pending (only in open periods); 1% reversed; 3% multi-currency; 60% with `external_ref` |
| `entries` | ≈ 50,000 | ≈ 500,000 | ≈ 5,000,000 | 2 entries (80%), 3–6 (18%), up to 40 (2%); amounts log-normal around 120.00, 4-place amounts on 5% |
| `holds` | 500 | 5,000 | 50,000 | 70% captured, 15% released, 10% expired, 5% active |
| `balance_snapshots` | per closed period × account with history | | | exact |
| `exchange_rates` | ≈ 4,400 | same | same | EUR, GBP, JPY, KWD vs USD daily, weekends missing |

Generated wallets never violate ledger.inv09: the generator posts in date order and refuses a movement that would.

### 5.3 Shapes this app must include

| Shape | Table(s) | What `gen.rs` does |
|---|---|---|
| `S.dec.precision` | `entries.amount`, `exchange_rates.rate` | amounts with trailing zeros, 0.0001, 9999999999.9999, rates with 8 places; one journal whose allocation needs remainder distribution |
| `S.key.string` | `currencies` | |
| `S.key.composite2` | `balance_snapshots` | |
| `S.key.composite3` | `exchange_rates` | |
| `S.sort.ties` | `journals` | 300 journals with the same `effective_date` and identical amounts on one account |
| `S.null.heavy` | `entries.memo`, `journals.external_ref` | 100% NULL on generated rows |
| `S.uni.astral`, `S.uni.bidi_invisible` | `journals.description`, `entries.memo` | non-Latin scripts, RTL, emoji |
| `S.rows.empty` | `holds` | removes all non-anchor holds |
| `S.rows.single` | book `acme-jp` | exactly one journal |
| `S.time.range` | `periods`, `journals.effective_date` | leap day 2024-02-29 journals; period boundaries (last day of month) |
| `S.rows.large_1e6` | `entries` | ≥ 10^6 at scale 100 |
| `S.tree.eager_depth` | `accounts` | one header chain of depth 6 in `acme-eu` |

## 6. Workload steps

**Posting** a journal (used by many steps) means, in the caller's transaction: insert the journal (`status` `posted`, `posted_at` NOW, period = the book's period containing `effective_date`) and its entries (`line_no` 1…n in input order, `currency` = account currency); then for each touched account add the sum of its amounts to `balance` and the number of its entries to `entries_count` and bump `updated_at`. Before inserting, reject with `validation:<reason>`: `unbalanced` if any currency's sum ≠ 0; `period_closed` if the period is closed; `account_closed` or `header_account` if an account is closed or a header; `precision` if an amount has more fractional digits than its currency allows; `insufficient_funds` if an account with `allow_negative` false would have available balance < 0, or an overdraft group's combined display balance would go below 0. Checks that depend on balances read the account rows under a row lock (`FOR UPDATE`) in ascending `id` order, unless the step says it relies on `SERIALIZABLE` instead. A **transfer** of amount *x* from wallet A to wallet B is a posting of debit A *x*, credit B *x*, description `transfer`.

Amounts in inputs are given as decimal strings and are exact.

### 6.1 Reads

**G01 `chart_of_accounts`.** Book `acme-us`. Returns `[{code, name, kind, depth}]` in depth-first pre-order, siblings by `code`; roots have depth 0.

**G02 `trial_balance`.** Book `acme-us`, as of `2026-02-28`, posted journals only. Returns `{accounts:[{code, currency, debits, credits, net}], totals:[{currency, debits, credits}]}`: `debits` = sum of positive amounts, `credits` = sum of the absolute values of negative amounts, `net` = debits − credits, all scale 4; only accounts with at least one such entry; `accounts` in total order by `code`, `totals` by `currency`.

**G03 `account_statement`.** Account `1000` of `acme-us`, entries of posted journals with `effective_date` in February 2026. Returns `{opening, lines:[{effective_date, journal_id, line_no, amount, running}], closing}`: `opening` = sum before 2026-02-01, `running` = opening + cumulative sum in total order by `effective_date`, `journal_id`, `line_no`; scale 4. A window function or application-side accumulation are both acceptable.

**G04 `balance_sheet`.** Book `acme-us` as of `2025-12-31`: display balance summed per `kind` for `asset`, `liability`, `equity`. Returns `[{kind, total}]`, total order by `kind`, scale 4.

**G05 `income_statement_2025`.** Book `acme-us`, posted entries dated in 2025, revenue and expense accounts: `{lines:[{code, kind, amount}], net_income}` where `amount` is the display-signed sum and `net_income` = revenue − expense; lines in total order by `code`; scale 4.

**G06 `journal_detail`.** `anchor-j-fx`. Returns `{external_ref, effective_date, status, posted_at, entries:[{line_no, code, currency, amount}]}`, entries by `line_no`.

**G07 `unbalanced_journals`.** Journals whose entries do not sum to zero for some currency. Returns ids ascending (empty when ledger.inv01 holds; this is the invariant through the ORM's group-and-having path).

**G08 `available_balance`.** For `W-ALICE` and `W-BOB`: `[{code, display, holds, available}]` in that order, scale 4.

**G09 `fx_revaluation`.** Book `acme-us`, date `2026-02-28`: for each non-header account whose currency differs from USD, converted = display balance (as of that date) × the latest EUR→USD (or matching) rate with `as_of ≤ 2026-02-28`, rounded to 2 places half away from zero. Returns `[{code, currency, display, rate, rate_as_of, usd}]`, total order by `code`; `display` scale 4, `rate` scale 8, `usd` scale 2.

**G10 `largest_journals_2025`.** Top 10 posted journals of `acme-us` dated in 2025 by total debit (sum of positive amounts), total order by total desc then `id` asc. Returns `[{id, total_debit}]`.

**G11 `periods_of_book`.** Book `acme-us`, periods in 2026. Returns `[{starts_on, ends_on, status}]`, total order by `starts_on`.

**G12 `monthly_activity_2025`.** Book `acme-us`, per calendar month of 2025: number of posted journals and sum of positive amounts. Returns `[{month, journals, debits}]` with `month` `"YYYY-MM"`, total order by `month`, all 12 months present (zeros allowed). **[D]** Month truncation differs (`date_trunc`, `DATE_FORMAT`, `strftime`); application-side bucketing is allowed.

**G13 `snapshot_drift`.** Snapshots whose `balance` differs from the live sum at `as_of`. Returns `[{code, as_of}]` ascending (empty when ledger.inv13 holds).

**G14 `keyset_vs_offset`.** Entries of posted journals on `W-ALICE`, order `(effective_date desc, id desc)`, page size 50. Fetch page 3 by keyset (seek after the last row of page 2) and by offset 100. Returns `{rows:[{id, effective_date, amount}], equal}` where `rows` is the keyset page and `equal` tells whether the offset page has the same ids in the same order.

**G15 `hold_list`.** Active holds of `W-ALICE`. Returns `[{reference, amount, expires_at}]`, total order by `expires_at`, `reference`.

### 6.2 Single-connection writes

**G16 `post_simple`.** Post in `acme-us`, `external_ref` `step-g16`, effective `2026-03-01`: debit `1000` `125.5000`, credit `4000` `125.5000`. Returns `{status, posted_at, balances:[{code, balance, entries_count}]}` for `1000` and `4000` in that order.

**G17 `post_unbalanced`.** Debit `1000` `100.00`, credit `4000` `99.99`. Returns `{"error":"validation:unbalanced"}`.

**G18 `post_into_closed_period`.** Balanced posting effective `2025-12-15`. Returns `{"error":"validation:period_closed"}`.

**G19 `post_idempotent_existing_ref`.** Post with `external_ref` `anchor-j-1` and different amounts. Returns `{created, journal_id}`: `false` and the existing journal's id; nothing written.

**G20 `post_multi_currency`.** Effective `2026-03-01`: debit `1200` `50.0000` EUR, credit `2901` `50.0000` EUR, debit `2900` `54.1200` USD, credit `1000` `54.1200` USD. Returns `{entries, balances:[{code, balance}]}` for `1000`, `1200`, `2900`, `2901`.

**G21 `post_zero_decimal_currency`.** In `acme-jp`: (a) debit `1000` `1500`, credit `4000` `1500` (ok); (b) the same with `10.5` (rejected). Returns `{a:{balance_1000}, b:{"error":"validation:precision"}}`.

**G22 `allocate_with_remainder`.** Post an expense of `100.00` from `1000` split over `5100`, `5101`, `5102`: each gets floor(100.00 / 3) at the currency's 2 places = `33.33`; the remaining 0.01 is handed out one minor unit at a time to the accounts in ascending `code` order. Returns `{allocations:[{code, amount}], credit_1000}`: allocations in total order by `code` (positive debits), `credit_1000` the credited amount as a positive string. Effective TODAY.

**G23 `reverse_journal`.** Reverse `anchor-j-2` dated TODAY: new journal with `reverses_id` = its id, `external_ref` `rev:anchor-j-2`, entries mirrored with negated amounts, same `line_no`. Returns `{reverses_ref, entries:[{line_no, code, amount}], balances:[{code, balance}]}` for `1000` and `5000`.

**G24 `reverse_twice`.** Reverse `anchor-j-3` (already reversed). The unique index on `reverses_id` is the guard. Returns `{"error":"unique_violation"}` and nothing persists (the whole posting rolls back).

**G25 `close_period`.** Close `2026-01` of `acme-us`: verify no pending journals in it; write one snapshot at `2026-01-31` for every non-header account with posted entries dated ≤ that day; set `status` `closed`, `closed_at` NOW. One transaction. Then, in a second transaction, attempt to close `2026-02`, which holds `anchor-j-pending` and is rejected. Returns `{jan:{snapshots, status}, feb}` where `feb` is `{"error":"validation:pending_journals"}`.

**G26 `place_hold`.** Hold `50.0000` on `W-BOB`, reference `step-g26`, expiring NOW + 7 d, under a row lock on the account. Returns `{status, available_after}`.

**G27 `place_hold_insufficient`.** Hold `800.0000` on `W-ALICE` (available 750.0000). Returns `{"error":"validation:insufficient_funds"}`.

**G28 `capture_hold`.** Capture `H-1`: post debit `W-ALICE` `200.0000`, credit `4100` `200.0000` (`external_ref` `capture:H-1`), set the hold `captured` with that journal. One transaction. Returns `{hold_status, display, available}` for `W-ALICE`.

**G29 `expire_holds`.** Set `active` holds with `expires_at ≤ NOW` to `expired`. Returns `{expired, references}` (references ascending).

**G30 `rename_account_optimistic`.** Rename `5100` to `Cost centre A (North)` expecting `lock_version` 0 (ok), then rename again expecting 0 (now 1). Returns `[{outcome, name}]` — outcome `"updated"` or `{"error":"stale"}`, `name` read after each attempt.

**G31 `savepoint_import`.** One outer transaction importing 20 journals, i = 1…20: `external_ref` `imp-<i>`, effective TODAY, debit `1000` `<i>.00`, credit `4000` `<i>.00`; except i ∈ {4, 9, 16} credit `<i>.00 − 0.01` (unbalanced), and i = 12 uses `external_ref` `anchor-j-1` (duplicate). Each journal runs in its own savepoint and is **written first, then checked**: insert journal and entries, then query the per-currency sum; if nonzero roll back to the savepoint (`validation:unbalanced`); a duplicate ref rolls back on `unique_violation`. Balances are updated only for accepted journals. Returns `{accepted:[…refs], rejected:[{ref, error}]}` in input order.

**G32 `nested_savepoints_depth5`.** Outer transaction; savepoints S1…S5 nested; inside Sk post journal `nest-<k>` (debit `9000` `<k>.0000`, credit `3000`); inside S5, after posting, insert an entry referencing account id −1 (fails `foreign_key_violation`). Roll back to S5, then roll back S4, release S3, S2, S1, commit. Returns the `external_ref`s of `nest-*` journals that exist after commit, ascending, and `{suspense_balance}`: `{refs, suspense_balance}`.

**G33 `rollback_whole`.** One transaction posting `rb-1`, `rb-2`, `rb-3`, then an application error. Returns `{journals, cash_balance_unchanged}`: count of `rb-*` journals (0) and a boolean.

**G34 `bulk_backfill`.** One transaction: insert 5,000 journals (`external_ref` `bf-<i>`, effective `2026-03-01`, description `backfill`) with multi-row inserts, then their 10,000 entries (debit `5000` `<(i mod 97)>.25`, credit `1000` the same), then update the two account balances and counters with one aggregate statement each. Journal ids for the entries must be obtained without per-row round trips. Look the ids up by `external_ref` (no `RETURNING` is assumed). Returns `{journals, entries, delta_5000, delta_1000}` (deltas of `balance`, scale 4).

**G35 `recompute_balances`.** Repair job: set every account's `balance` and `entries_count` from its posted entries with one correlated update (or per-account updates). Returns `{changed}` — the number of accounts whose stored values differed.

**G36 `decimal_extremes`.** Create accounts `X-MIN` and `X-MAX` (asset, USD) in `acme-us`; post debit `X-MIN` `0.0001`, credit `X-MAX` `0.0001` — rejected `validation:precision` (USD has 2 places); then post debit `X-MAX` `9999999999999999.99`, credit `9000` the same (on SQLite `99999999999.99`: it keeps 15 digits). Returns `{small, max_balance}`: `small` is `{"error":"validation:precision"}`, `max_balance` the balance of `X-MAX` read back (scale 4). Account `9000` has no entries at seed.

### 6.3 Concurrency and failure

**G37 `serializable_transfers`** (C: 16, E: serialization failure). 16 tasks, each performing 5 transfers of `10.00` from `W-BOB` to `W-CAROL`, each transfer in its own `SERIALIZABLE` transaction that reads the balances **without** row locks, checks available ≥ 10.00, and posts. On `serialization_failure` or `deadlock`, retry with a 1–20 ms backoff drawn from an RNG seeded by (task, transfer), up to 50 times. A transfer that finds insufficient funds ends as `rejected`. Returns `{succeeded, rejected, bob, carol}` (`bob`, `carol` display balances). **[D]** PostgreSQL raises serialization failures; SQLite serializes writers.

**G38 `write_skew_overdraft_group`** (C: 2, E: serialization failure). `W-JOINT-A` and `W-JOINT-B` (group sum 200.00). Two tasks under `SERIALIZABLE`, without row locks: each reads both balances, passes a barrier, checks that the group sum − 150.00 ≥ 0, then posts a withdrawal of `150.00` (debit its own wallet, credit `1000`). Retry as in G37. Returns `{outcomes, group_sum}`: outcomes sorted (one `"ok"`, one `"rejected"` by design), group sum after.

**G39 `deadlock_opposite_transfers`** (C: 2, E: deadlock). Task 1 transfers `5.00` `W-ALICE`→`W-BOB`, task 2 `5.00` `W-BOB`→`W-ALICE`; each locks its **source** first, passes a barrier, then locks its destination (deliberately not ascending-id order). The victim retries (max 5). Returns `{alice, bob}` display balances. **[D]** n/a on SQLite.

**G40 `idempotent_post_race`** (C: 8, E: unique-violation race). 8 tasks post the same journal with `external_ref` `race-1`. Returns `{outcomes, journals, cash_balance}`: outcomes sorted (`created` once, `existing` seven times).

**G41 `hold_race`** (C: 8). 8 tasks each place a hold of `150.0000` on `W-BOB` (available 500.0000) under a row lock. Returns `{succeeded, rejected, active_total}`.

**G42 `connection_lost_on_commit`** (E: connection dropped during commit). Post `cut-1` (debit `1000` `1.00`, credit `4000`); the fault proxy cuts the connection when the commit message is sent. Then on a fresh connection check whether the state is all-or-nothing: either no `cut-1` journal and both balances unchanged, or one journal with 2 entries and both balances moved. Returns `{error, all_or_nothing}` where `error` is the code the post returned (`connection_lost`). **[D]** n/a on SQLite.

**G43 `statement_timeout_report`** (E: statement timeout). Run G02's query with a statement timeout of 1 ms after inflating its cost (a self-join of `entries` on `account_id` counted, at scale 1 at least 10^8 pairs) and then, on the same pool, a count of journals. Returns `{report, after}`: `{"error":"statement_timeout"}` and the count. **[D]** n/a on SQLite.

### 6.4 Bulk import, constraints, reports (D1456)

**G47 `bulk_rate_import`.** GBP/USD rates for 2030-01: `insert_many` of days 1-5 (`1.2500`), then days 3-9 (`1.3000`) with `ON CONFLICT DO NOTHING`, then an upsert of days 8-11 (`1.4000`) on `(base, quote, as_of)` that updates every non-key column. Returns `{inserted, ignored_batch_inserted, upserted, rows, total}`: the counts are the rows each statement wrote (5, 4, 4), `rows` the stored rates in date order (scale 8), `total` their exact sum.

**G48 `check_violations`.** One failing write each, as the error label: an entry of amount 0 and holds with a negative amount or an unknown status (`check_violation`), an entry for a missing account (`foreign_key_violation`), a duplicate `(journal, line)` and a duplicate hold reference (`unique_violation`), a rate of 0 (`check_violation`), plus one valid hold. Returns `{labels, added}`; `added` shows only the valid hold left a row.

**G49 `rollup_report`.** Posted entries of `acme-us` by (account kind, currency): a plain `GROUP BY .. HAVING COUNT > 2`, and on PostgreSQL the same grouping as `ROLLUP (kind, currency)` with `COALESCE(.., 'ALL')` for the subtotal cells, sorted in the app. Returns `{plain, rollup}`; `rollup` is `{"unsupported": true}` on SQLite.

**G50 `pluck_pick_over_joins`.** Columns of two tables read from an entries-journals-accounts join for `W-ALICE` (`[effective_date, amount]` pairs), the amount of the last entry (`pick` with a descending order), and the distinct liability account codes. Returns `{n, first, last_amount, sum, liability_accounts}`.

**G51 `deferred_foreign_key`.** Adds a `DEFERRABLE INITIALLY DEFERRED` foreign key `holds.journal_id -> journals.id`. A transaction that creates a hold for a missing journal and deletes it again commits; one that leaves it fails at commit with `foreign_key_violation`. Returns `{repaired, dangling, left}`.

## 7. Coverage summary

| Axis | Values exercised (step ids) |
|---|---|
| S | `S.dec.precision` (G02, G03, G09, G20–G22, G36), `S.key.string` (G21), `S.key.composite2` (G13, G25), `S.key.composite3` (G09), `S.sort.ties` (G03, G10, G14), `S.null.heavy` (G06), `S.uni.astral`, `S.uni.bidi_invisible` (G06 under the shape), `S.rows.empty` (G15 under the shape), `S.rows.single` (G21), `S.time.range` (G03, G12, G18, G25), `S.rows.large_1e6` (G02, G43), `S.tree.eager_depth` (G01 on `acme-eu`) |
| C | pool (reads); transaction (G16, G23–G25, G28, G33, G34); savepoint depth 1 (G31); savepoint depth 5 (G32; depths 2 and 3 are passed through on the way); `SERIALIZABLE` (G37, G38); concurrent 2 (G38, G39), 8 (G40, G41), 16 (G37); statement timeout set (G43) |
| E | none; serialization failure (G37, G38); deadlock (G39); unique-violation race (G40); connection dropped during commit (G42); statement timeout (G43) |
