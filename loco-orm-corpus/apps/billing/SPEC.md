# Corpus app: billing -- ORM-neutral specification

Unit: KPI 16 maturity round (D1305). Status: draft v1 (2026-12-09). Expected values are never written here; they come from the ActiveRecord run (`ruby/run.rb`), which is written from this file and never from the Loco side.

## 0. Conventions

All shared rules (run model, clock, output encoding, closed error labels, ordering and NULL placement, id ranges, dialect type mapping, `invariants.sql` format) are in [`../CONVENTIONS.md`](../CONVENTIONS.md). This spec cites them as "CONVENTIONS section N".

App-specific additions:

- **Tenant scoping rule.** Every table except `plans` carries `tenant_id`. Every query a step issues against a tenant-owned table is scoped by `tenant_id` (`WHERE tenant_id = ?` or the join's `tenant_id` equality), including reads of children through a parent. The only exceptions are the steps that say "unscoped" (the seed-data lookups of B29 and the invariants).
- **Soft delete.** `tenants.deleted_at` is the soft-delete marker. A "live" tenant has `deleted_at IS NULL`. Every read of tenants (and every join to tenants) excludes marked rows unless the step says "including deleted". Children of a deleted tenant stay in their tables.
- **Optimistic locking.** `tenants.lock_version` and `subscriptions.lock_version` are optimistic-lock counters. Every `UPDATE` of one row through the ORM's record write path checks the version it read and adds 1. A bulk `UPDATE` (`update_all`) also adds 1 to `lock_version` (the ActiveRecord hash form does). A soft delete is an update: it sets `deleted_at` and `updated_at` and adds 1.
- **Typed aggregates (D865).** Sums, counts, groupings, running totals and min/max are computed by the database. App code only formats, applies the proration/tax/overage arithmetic of section 3 to values the database returned, and zero-fills.

## 1. Domain

A multi-tenant SaaS billing system. Tenants subscribe to plans; a subscription has a monthly period. Each period produces an invoice of line items (plan fee, mid-cycle proration, usage overage). Usage events (API calls, storage) are metered per tenant and rolled up per period against the plan's included units. Payments settle invoices; credits are a per-tenant ledger consumed by invoices. A tenant can be soft-deleted (cancelled subscriptions, voided invoices) and restored.

**What it stresses:** exact decimal arithmetic (price x days / days, half away from zero), grouped decimal sums and a decimal window running total, half-open timestamp ranges at microsecond boundaries, NULL ordering on both dialects, partial unique index, composite foreign key as a tenant guard, optimistic lock, soft delete with restore, savepoints, tenant isolation on reads and bulk writes.

`NOW` = `2026-03-15T12:00:00.000000Z`. `TODAY` = `2026-03-15`.

## 2. Schema

Eight tables. All timestamp columns have no database default (CONVENTIONS section 2).

### 2.1 `plans`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `code` | string(32) | no | | UQ |
| `name` | string(64) | no | | |
| `price` | decimal(12,2) | no | | monthly fee. `CHECK price >= 0`. **[sqlite-decimal]** |
| `usage_unit_price` | decimal(12,4) | yes | NULL | price per unit above the included units; NULL = no metered billing. `CHECK usage_unit_price IS NULL OR usage_unit_price > 0`. **[sqlite-decimal]** |
| `included_units` | decimal(14,3) | no | 0 | `CHECK >= 0`. **[sqlite-decimal]** |
| `active` | boolean | no | true | |
| `created_at` | timestamp | no | | |

### 2.2 `tenants`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `slug` | string(32) | no | | UQ (`ux_tenants_slug`), over all rows including deleted |
| `name` | string(128) | no | | |
| `status` | string(10) | no | `active` | `CHECK IN ('active','suspended')` |
| `billing_currency` | char(3) | no | `USD` | |
| `lock_version` | integer | no | 0 | |
| `deleted_at` | timestamp | yes | NULL | soft-delete marker |
| `created_at` | timestamp | no | | |
| `updated_at` | timestamp | no | | |

### 2.3 `subscriptions`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `tenant_id` | bigint | no | | FK -> `tenants.id` |
| `plan_id` | bigint | no | | FK -> `plans.id` |
| `status` | string(10) | no | | `CHECK IN ('trialing','active','past_due','canceled')` |
| `seats` | integer | no | | `CHECK seats > 0` |
| `period_start` | date | no | | first day of the current period (inclusive) |
| `period_end` | date | no | | last day of the current period (inclusive); `CHECK period_end >= period_start` |
| `canceled_at` | timestamp | yes | NULL | |
| `lock_version` | integer | no | 0 | |
| `created_at` | timestamp | no | | |
| `updated_at` | timestamp | no | | |

Partial unique index `ux_subscriptions_live` on `(tenant_id) WHERE status <> 'canceled'`: a tenant has at most one non-canceled subscription.

### 2.4 `invoices`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `tenant_id` | bigint | no | | FK -> `tenants.id` |
| `subscription_id` | bigint | yes | NULL | FK -> `subscriptions.id` |
| `number` | string(32) | no | | UQ with `tenant_id` (`ux_invoices_number`) |
| `status` | string(8) | no | | `CHECK IN ('draft','open','paid','void')` |
| `period_start` | date | no | | |
| `period_end` | date | no | | |
| `subtotal` | decimal(12,2) | no | | **[sqlite-decimal]** |
| `tax` | decimal(12,2) | no | | **[sqlite-decimal]** |
| `total` | decimal(12,2) | no | | `CHECK total >= 0`. **[sqlite-decimal]** |
| `amount_paid` | decimal(12,2) | no | 0 | `CHECK amount_paid >= 0 AND amount_paid <= total`. **[sqlite-decimal]** |
| `issued_at` | timestamp | yes | NULL | NULL for drafts |
| `due_on` | date | yes | NULL | NULL for drafts |
| `created_at` | timestamp | no | | |

Also a unique index `(tenant_id, id)` (`ux_invoices_tenant_id`), the target of the composite key of `invoice_items`.

### 2.5 `invoice_items`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `tenant_id` | bigint | no | | FK -> `tenants.id` |
| `invoice_id` | bigint | no | | composite FK `(tenant_id, invoice_id)` -> `invoices(tenant_id, id)`: an item cannot point at another tenant's invoice |
| `kind` | string(10) | no | | `CHECK IN ('plan','proration','usage','credit','adjustment')` |
| `description` | string(255) | no | | |
| `quantity` | decimal(14,3) | no | | **[sqlite-decimal]** |
| `unit_price` | decimal(12,4) | no | | **[sqlite-decimal]** |
| `amount` | decimal(12,2) | no | | may be negative. **[sqlite-decimal]** |
| `created_at` | timestamp | no | | |

### 2.6 `usage_events`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `tenant_id` | bigint | no | | FK -> `tenants.id` |
| `subscription_id` | bigint | no | | FK -> `subscriptions.id` |
| `metric` | string(32) | no | | `api_calls` or `storage_gb` |
| `quantity` | decimal(14,3) | no | | `CHECK quantity > 0`. **[sqlite-decimal]** |
| `occurred_at` | timestamp | no | | UTC, microsecond precision |
| `idempotency_key` | string(64) | yes | NULL | UQ with `tenant_id` (`ux_usage_key`); NULLs are distinct |

Index on `(tenant_id, metric, occurred_at)`.

### 2.7 `payments`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `tenant_id` | bigint | no | | FK -> `tenants.id` |
| `invoice_id` | bigint | no | | FK -> `invoices.id` |
| `amount` | decimal(12,2) | no | | `CHECK amount > 0`. **[sqlite-decimal]** |
| `method` | string(10) | no | | `CHECK IN ('card','bank','credit')` |
| `received_at` | timestamp | no | | |
| `created_at` | timestamp | no | | |

### 2.8 `credits`

A per-tenant ledger: grants are positive, consumption negative. Balance = sum of `amount`.

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| `id` | bigint auto | no | | PK |
| `tenant_id` | bigint | no | | FK -> `tenants.id` |
| `amount` | decimal(12,2) | no | | `CHECK amount <> 0`. **[sqlite-decimal]** |
| `reason` | string(64) | no | | |
| `created_at` | timestamp | no | | |

## 3. Shared arithmetic and formats

All money is in decimal; the rules below are normative. "round" is half away from zero (CONVENTIONS section 3).

- **Decimal formats.** Money (`price`, `subtotal`, `tax`, `total`, `amount*`, credits) prints at scale 2; `quantity`, `included_units` and usage sums at scale 3; `unit_price` and `usage_unit_price` at scale 4. A sum or other aggregate is first rounded to the scale of its column, then printed.
- **Days.** `total_days = period_end - period_start + 1`. `remaining(d) = period_end - d + 1` (the change day counts). March 2026 has 31 days; from 2026-03-15, `remaining = 17`; from 2026-03-10, `22`.
- **`prorate(amount, rem, total_days)`** = `round(amount * rem / total_days, 2)`, computed on integer cents: `n = cents(amount) * rem`; `q = (2*|n| + total_days) div (2*total_days)` (integer division); result `sign(n) * q` cents.
- **`tax(subtotal)`** = `round(subtotal * 0.0825, 2)`, on cents: `q = (2*|c|*825 + 10000) div 20000`, with the sign of `c`.
- **`line(quantity, unit_price)`** = `round(quantity * unit_price, 2)` where the product is exact (scale 7).
- **Invoice totals.** `subtotal` = database sum of the item `amount`s; `tax = tax(subtotal)`; `total = subtotal + tax`.
- **Overage.** For a period, `used` = database sum of `quantity` of one metric (printed scale 3); `overage_units = max(used - included_units, 0)`; `overage_amount = line(overage_units, usage_unit_price)`, `0.00` when `usage_unit_price` is NULL. `used` is rounded to scale 3 before any further arithmetic.
- **Period range of usage.** A calendar month `M` is the half-open timestamp range `[M-01T00:00:00Z, (M+1)-01T00:00:00Z)`.
- **Errors.** A step catching a database error prints `{"error":"<label>"}` (CONVENTIONS section 4): `unique_violation`, `foreign_key_violation`, `check_violation`, `not_found`, `stale`. "Not found" of a scoped lookup prints `not_found`.
- **Timestamps** print per CONVENTIONS section 3 (`...T12:00:00.000000Z`); dates `YYYY-MM-DD`.
- **Order.** Every list states its order; all are **Order: total** unless it says multiset.

## 4. Test shapes

`gen.rs` is deterministic in `(seed, scale, shape-set)`; this round runs `seed = 1, scale = 1, shapes = base`. Scale multiplies the number of `api_calls` events per day.

## 5. Seed data

Timestamps in the anchors are UTC; a timestamp with no fraction has `.000000`.

### 5.1 Anchors

**Plans** (`code`, `name`, `price`, `usage_unit_price`, `included_units`, `active`): 1 `free` Free 0.00 NULL 0.000 true; 2 `starter` Starter 29.00 0.0100 1000.000 true; 3 `pro` Pro 99.00 0.0080 10000.000 true; 4 `scale` Scale 299.00 0.0050 50000.000 true; 5 `legacy` Legacy 49.00 0.0125 2000.000 false. All `created_at` 2025-01-01T00:00:00.

**Tenants** (`slug`, `name`, `status`, `deleted_at`, `lock_version`): 1 `acme` "Acme Corp" active; 2 `globex` "Globex" active; 3 `initech` "Initech" suspended; 4 `umbrella` "Umbrella" active, `deleted_at` 2026-02-01T08:00:00, `lock_version` 1, `updated_at` 2026-02-01T08:00:00; 5 `hooli` "Hooli" active. Others: `lock_version` 0, `created_at` = `updated_at` = 2025-09-01T09:30:00, `billing_currency` USD.

**Subscriptions** (`id`: tenant, plan, status, seats, period): 1: t1, pro, active, 5, 2026-03-01..2026-03-31; 2: t2, starter, active, 3, same period; 3: t3, starter, past_due, 2, same period; 4: t4, pro, canceled, 4, 2026-02-01..2026-02-28, `canceled_at` 2026-02-01T08:00:00; 5: t5, scale, active, 10, 2026-03-01..2026-03-31; 6: t1, starter, canceled, 2, 2025-09-01..2025-09-30, `canceled_at` 2025-10-01T00:00:00. `created_at`/`updated_at` 2025-09-01T09:30:00; `lock_version` 0.

**Invoices.** For `t` in (1, 2, 3, 5) in this order and month `m` from 2025-09 to 2026-02 (6 months), one invoice, ids 1..24 in that order (t1: 1-6, t2: 7-12, t3: 13-18, t5: 19-24). `number` = `INV-<t>-<YYYY>-<MM>`; period = the calendar month; `issued_at` = first day of the next month 09:00:00, `due_on` = the 15th of the next month; `created_at` = `issued_at`. Items: one `plan` item (quantity 1.000, unit price = amount = the plan's price: t1 starter in 2025-09 and pro afterwards, t2 and t3 starter, t5 scale), and for t1 and t2 in 2026-02 one `usage` item (t1: 2500.000 x 0.0080 = 20.00; t2: 400.000 x 0.0100 = 4.00). Totals follow section 3. Status: t1 paid for 2025-09..2026-01, open for 2026-02; t2 paid; t3 paid for 2025-09..2025-11, open for 2025-12, 2026-01, 2026-02; t5 paid for 2025-09..2026-01 and the 2026-02 invoice is a draft with `issued_at` and `due_on` NULL. `amount_paid` = `total` when paid, 10.00 for t3's 2026-01 invoice (open, partly paid), else 0.00. Also invoice 25: t1, `INV-1-2026-03`, draft, period 2026-03-01..2026-03-31, one plan item pro 99.00, NULL `issued_at`/`due_on`, `created_at` 2026-03-01T00:00:00.

Invoice-item ids are assigned in invoice order (plan item then usage item). **Payments:** one per paid invoice (`amount` = `total`, `method` card, `received_at` = issued_at + 2 days at 10:00:00, `created_at` = `received_at`), plus 10.00 card on t3's 2026-01 invoice; ids in invoice order.

**Credits** (`id`: tenant, amount, reason, created_at): 1: t1, 50.00, goodwill, 2026-01-10T10:00:00; 2: t1, -20.00, applied, 2026-02-01T09:00:00; 3: t1, 15.00, referral, 2026-02-20T14:30:00; 4: t1, 5.00, promo, 2026-02-20T14:30:00; 5: t2, 100.00, migration, 2026-02-05T00:00:00.

**Usage events, anchors** (`id`: tenant, subscription, metric, quantity, occurred_at, key): 1: t1, 1, api_calls, 3.000, 2026-01-31T23:59:59.999999, NULL; 2: t1, 1, api_calls, 5.000, 2026-02-01T00:00:00.000000, NULL; 3: t1, 1, api_calls, 1.000, 2026-03-14T10:00:00, `k-existing`; 4: t2, 2, api_calls, 7.000, 2026-02-28T23:59:59.999999, NULL; 5: t2, 2, api_calls, 11.000, 2026-03-01T00:00:00.000000, NULL; 6: t2, 2, api_calls, 13.000, 2026-03-01T00:00:00.000001, NULL.

### 5.2 Generated rows

Ids from 1000. A seeded linear congruential generator (`state = state * 6364136223846793005 + 1442695040888963407 mod 2^64`, output `state >> 33`) seeded from `seed`. For each tenant t in 1..5 and each day from 2026-01-15 to 2026-03-14 (t4: to 2026-01-31 only), subscription = the tenant's anchor subscription:

- `api_calls`: `scale * (1 + r mod 2)` events at hour `1 + r mod 22`, random minute, second and microsecond (microsecond is 0 for half the events); quantity `100 + r mod 900 + (r mod 8) * 0.125`. Hours 0 and 23 never occur, so no generated event sits on a window boundary of B11.
- `storage_gb`: one event at 12:00:00.000000, quantity `base(t) + (day index mod 3) * 0.001` with base 0.100, 0.250, 0.050, 0.100, 0.500 for t1..t5.

Draw order per (tenant, day), `r(n)` = next output mod n: `api_calls` count `1 + r(2)` times `scale`; then for each event in turn: hour `1 + r(22)`, minute `r(60)`, second `r(60)`, microsecond flag `r(2)` (0 = microsecond 0), microsecond `r(1000000)` (always drawn; used only when the flag is 1), `a = r(900)`, `b = r(8)`; quantity `100 + a + b*0.125`. `storage_gb` draws nothing. Days iterate in order; tenants in id order (the LCG is seeded once per run with `seed`, `state = seed`). Generated events have NULL keys.

## 6. Steps

**Run model.** The harness (`corpus_diff.py`) runs the steps in id order `B01..B31` on one database per side; it does not clone the snapshot per step (CONVENTIONS section 1 asks for independent steps; this app is written for the ordered run and says so here). Where a step's output depends on rows an earlier step wrote, that is the intended behaviour and both sides must reproduce it. Each step prints `{"step":"B..","value":<value>}`. `list` = JSON array. Decimal printing as section 3.

### Reads

**B01 tenant_directory.** Live tenants, with the plan code and seats of the tenant's non-canceled subscription (null when none). Value: list of `{slug, name, status, plan, seats}`. Order: `slug` asc.

**B02 plan_catalog.** All plans. Value: list of `{code, price, usage_unit_price, included_units, active}` (`usage_unit_price` null when NULL). Order: `usage_unit_price` ascending, NULLS FIRST, then `code` asc.

**B03 mrr_by_plan.** Non-canceled subscriptions of live tenants joined to their plan, grouped by plan code. Value: `{plans: [{plan, subscriptions, seats, mrr}], total_mrr}` where `subscriptions` is the count, `seats` the sum of seats, `mrr` the sum of plan price (2 dp), and `total_mrr` the sum of all `mrr`. Order of `plans`: `mrr` desc, `plan` asc.

**B04 usage_rollup.** Tenant 1, February 2026 range (section 3), grouped by metric. Value: list of `{metric, events, quantity, first_at, last_at}` (count; sum at scale 3; min and max `occurred_at` as timestamps). Order: `metric` asc.

**B05 usage_running_daily.** Tenant 1, `api_calls`, range `[2026-03-01T00:00:00Z, 2026-03-15T00:00:00Z)`, grouped by the UTC calendar date of `occurred_at`. Value: list of `{day, quantity, running}` where `quantity` is the day's sum (scale 3) and `running` is the cumulative sum of the daily sums in day order (scale 3). Order: `day` asc.

**B06 overage_by_tenant.** For each live tenant with a non-canceled subscription: the `api_calls` usage of February 2026 (tenant-scoped) against the subscription's plan. Value: list of `{tenant, plan, used, included, overage_units, overage_amount}` per section 3 (`used`, `included`, `overage_units` scale 3; amount scale 2). Tenants with no event in the range are omitted. Order: tenant slug asc.

**B07 invoice_aging.** Open invoices of live tenants. Bucket by `due_on`: `current` = `due_on >= 2026-03-15`; `1-30` = `due_on < 2026-03-15` and `>= 2026-02-13`; `31+` = `due_on < 2026-02-13`. Value: list of `{bucket, invoices, outstanding}` where `outstanding` = sum of `total - amount_paid`. Order: the fixed order `current`, `1-30`, `31+`, a bucket with no invoice printed with `0` and `"0.00"`.

**B08 invoice_detail.** Tenant 1, invoice number `INV-1-2026-02`. Value: `{number, status, issued_at, due_on, subtotal, tax, total, amount_paid, items: [{kind, description, quantity, unit_price, amount}], items_sum, balanced, payments}` where `items_sum` is the database sum of the items' `amount`, `balanced` is whether it equals `subtotal`, and `payments` the number of payment rows of the invoice (all tenant-scoped). Items order: `id` asc.

**B09 credit_ledger.** Tenant 1 credits. Value: `{rows: [{created_at, reason, amount, running}], balance}` where `running` is the cumulative sum in the order below and `balance` the sum of all. Order: `created_at` asc, `id` asc.

**B10 invoices_null_order.** Tenant 1's invoices, three orderings. Value: `{issued_desc_nulls_first: [number..], due_asc_nulls_last: [number..], issued_asc_nulls_first: [number..]}`. Each list orders by the named column and direction with the stated NULL placement, then `number` asc.

**B11 timestamp_boundaries.** Tenant 2, metric `api_calls`. Three half-open windows over `occurred_at`: `w1` = `[2026-02-28T23:59:59.999999Z, 2026-03-01T00:00:00.000000Z)`, `w2` = `[2026-03-01T00:00:00.000000Z, 2026-03-01T00:00:00.000001Z)`, `w3` = `[2026-03-01T00:00:00.000001Z, 2026-03-01T00:00:00.000002Z)`. Value: `{windows: [{window, events, quantity}], around: [{occurred_at, quantity}]}`. `around` lists the events in `[2026-02-28T23:59:59Z, 2026-03-01T00:00:01Z)` ordered by `occurred_at` asc, `id` asc.

**B12 decimal_sums.** `storage_gb` events of live tenants grouped by tenant. Value: list of `{tenant, events, total, smallest, largest}` (scale 3). Order: tenant slug asc.

**B13 invoice_pages.** Tenant 1's invoices with a non-NULL `issued_at`, keyset pages of 2, ordered `issued_at` desc, `id` desc. The next page uses the last row's `(issued_at, id)` as cursor: rows with `issued_at < c.issued_at`, or equal and `id < c.id`. Fetch pages until one is empty. Value: list of pages, each a list of numbers; the last page is `[]`.

**B14 cross_tenant_read.** Acting as tenant 2 (every query scoped to tenant 2): (a) look up the invoice `INV-1-2026-02`; (b) count tenant 2's invoices; (c) the distinct `tenant_id` values over `invoice_items` joined to invoices (joined on `invoice_id` and `tenant_id`), scoped to tenant 2; (d) the number of items of the invoice with `id = 6` (a tenant 1 invoice); (e) the credit balance; (f) the number of usage events. Value: `{lookup: {"error":"not_found"} or the invoice number, invoices, item_tenants: [..], foreign_items, balance, events}`. For tenant 2 the lookup is `not_found`.

### Writes

**B15 subscribe_new_tenant.** In one transaction: create tenant `newco` "NewCo" (status active, `lock_version` 0, `created_at`/`updated_at` NOW); create a subscription on `starter`, status active, 4 seats, period 2026-03-15..2026-03-31, `created_at`/`updated_at` NOW; create invoice `INV-newco-2026-03` (open, same period, `issued_at` NOW, `due_on` 2026-03-29, `created_at` NOW) with one `plan` item, quantity 1.000, `unit_price` and `amount` = `prorate(29.00, 17, 31)` (17 days remaining of the 31-day calendar month 2026-03-01..2026-03-31, not of the 17-day subscription period), description `Starter 2026-03-15..2026-03-31`; then subtotal, tax and total per section 3. Read everything back by the new tenant's slug. Value: `{tenant: {slug, status, lock_version}, subscription: {plan, status, seats, period_start, period_end}, invoice: {number, status, subtotal, tax, total, due_on, issued_at}, items: [{kind, description, quantity, unit_price, amount}]}`.

**B16 change_plan_upgrade.** Tenant 1, subscription `pro` -> `scale` effective 2026-03-15. In one transaction: update the subscription's plan by its record (optimistic: `lock_version` 0 -> 1, `updated_at` NOW); create invoice `INV-1-2026-03-P1` (open, period 2026-03-15..2026-03-31, `issued_at` NOW, `due_on` 2026-03-29) with two `proration` items: `Credit unused Pro` with amount `-prorate(99.00, rem, total)` and `Charge Scale` with `prorate(299.00, rem, total)` (`remaining` 17 and `total_days` 31 of March 2026; `quantity` 1.000, `unit_price` = `amount`); totals per section 3. Value: `{subscription: {plan, lock_version}, invoice: {number, subtotal, tax, total, status}, items: [{kind, description, amount}]}`, items ordered by `id`.

**B17 change_plan_downgrade.** Tenant 2, subscription `starter` -> `free` effective 2026-03-10 (`remaining` 22). In one transaction: update the plan (record update, lock_version +1); because the new fee is 0 there is no invoice; instead insert a credit of `prorate(29.00, rem, total)` with reason `downgrade-proration`, `created_at` NOW. Value: `{plan, lock_version, credit_added, balance, invoices_created: 0}` where `balance` is the database sum of the tenant's credits and `invoices_created` counts invoices with `created_at = NOW` for the tenant.

**B18 pricing_ties.** Tenant 1. In one transaction create a draft invoice `INV-1-TIES` (period 2026-03-01..2026-03-31, NULL `issued_at`/`due_on`, `created_at` NOW, zero totals) and `usage` items, each with description `Ties`, with (quantity, unit_price): (10.000, 0.0125), (3.000, 0.0050), (-10.000, 0.0125), (7.000, 0.0050), (1.000, 0.0049), (2.500, 0.0150); each `amount = line(q, u)`. Then set the invoice subtotal (database sum of item amounts), tax and total. Value: `{items: [{quantity, unit_price, amount}], positive, negative, subtotal, tax, total}` where `positive` and `negative` are database sums of the amounts `> 0` and `< 0`, items ordered by `id`.

**B19 usage_idempotent.** Tenant 1, subscription 1. In one transaction, each of these events is inserted inside its own savepoint (metric `api_calls`, `occurred_at` NOW, key, quantity): (`k-new-1`, 10.000), (`k-existing`, 5.000), (`k-new-2`, 2.500), (`k-new-1`, 1.000). A failed insert rolls back only its savepoint. Value: `{results: [{key, outcome}], stored: [{key, quantity}], total}` where `outcome` is `"ok"` or the error label, `stored` lists the tenant's events whose key is not NULL and starts with `k-` (order: key asc), and `total` is their database sum (scale 3).

**B20 bill_usage.** Tenant 2. Compute `api_calls` usage for February 2026 (tenant-scoped sum, scale 3) against the plan `starter` (looked up by code, since B17 has moved the subscription to `free`), and bill the overage: create invoice `INV-2-2026-02-U` (`subscription_id` = tenant 2's non-canceled subscription, open, period 2026-02-01..2026-02-28, `issued_at` NOW, `due_on` 2026-03-29, `created_at` NOW) with one `usage` item `API calls overage 2026-02`, quantity = `overage_units`, `unit_price` = the plan's `usage_unit_price`, amount per section 3 (a zero overage creates the invoice with no item); totals per section 3. Value: `{used, overage_units, invoice: {number, status, subtotal, tax, total}, items: [{description, quantity, unit_price, amount}]}`.

**B21 payments_partial_full.** Tenant 3, invoice `INV-3-2026-02` (open). Pay 20.00 by card at NOW, then 11.39 by card at NOW. Each payment is its own transaction: insert the payment, set `amount_paid` to the database sum of the invoice's payments, and set status `paid` when `amount_paid = total`. Value: list of two `{status, amount_paid, outstanding, payments}` objects, one after each payment (`outstanding` = total - amount_paid, `payments` the invoice's payment count).

**B22 check_violations.** Each case runs in its own transaction and is expected to fail; value is the list of `{case, error}` in this order: `overpay` (set `amount_paid` of `INV-3-2026-02` to 99999.00), `zero_payment` (a payment of 0.00 on that invoice), `negative_usage` (usage event quantity -1.000 for tenant 1), `zero_seats` (set seats of subscription 1 to 0), `negative_price` (set plan 2's price to -1.00), `bad_status` (set tenant 3's status to `broken`). The error is `check_violation` for all six; a case that succeeds prints `"ok"`.

**B23 apply_credits.** Tenant 1, invoice `INV-1-2026-02` (open, nothing paid). Twice, each in its own transaction: `balance` = sum of credits; `due` = `total - amount_paid`; `apply = min(balance, due)`; when `apply > 0` insert a credit of `-apply` (reason `applied:INV-1-2026-02`, `created_at` NOW), a payment of `apply` with method `credit` (at NOW), and set `amount_paid` to the sum of the invoice's payments. Value: `{applied: [first, second], balance, amount_paid, outstanding}` (after both, `applied` as money strings).

**B24 unique_violations.** In this order, each in its own transaction, value is the list of `{case, result}` with `result` `"ok"` or the error label: `second_live_subscription` (insert a subscription for tenant 1, plan starter, status active, seats 1, period 2026-03-15..2026-03-31), `second_canceled_subscription` (same but status canceled, `canceled_at` NOW), `duplicate_number` (tenant 1, invoice number `INV-1-2026-02`, draft, zero totals), `same_number_other_tenant` (tenant 2, number `INV-1-2026-02`, draft, zero totals), `duplicate_slug` (tenant slug `acme`), `deleted_slug` (tenant slug `umbrella`). `created_at`/`updated_at`/`period_*` NOW and the current month where needed.

**B25 fk_violations.** Each in its own transaction; value is the list of `{case, error}` (order as listed; all expected `foreign_key_violation`): `payment_missing_invoice` (tenant 1, invoice 99999), `subscription_missing_plan` (tenant 1, plan 999, status canceled), `delete_plan_in_use` (hard delete plan 3), `delete_tenant_in_use` (hard delete tenant 1, bypassing the soft delete), `item_foreign_invoice` (an item with `tenant_id` 2 on invoice 6, which belongs to tenant 1).

**B26 optimistic_lock.** Tenant 2 is loaded twice, `a` and `b`. `a` renames it `Globex Inc` (ok). `b` sets status `suspended` and fails with `stale`. Then a fresh load sets the status and succeeds. Value: `{first, second, retry, name, status, lock_version}` where the three outcomes are `"ok"` or `{"error":..}` and the rest are read back from the row (lock_version 2).

**B27 soft_delete_tenant.** Tenant 5 in one transaction: soft delete it; cancel its non-canceled subscriptions (`status = canceled`, `canceled_at` NOW and `updated_at` NOW, by one bulk update; the version moves by section 0); void its `draft` or `open` invoices (one bulk update). Value: `{live: [slug..], lookup, deleted_at, lock_version, canceled, voided, children: {invoices, items, usage_events}, mrr}`: `live` the live slugs in order, `lookup` the live lookup of slug `hooli` (`not_found`), `deleted_at` and `lock_version` of the row read including deleted, `canceled` and `voided` the bulk-update counts, `children` the counts of the tenant's own rows (scoped by `tenant_id`), `mrr` the B03 `total_mrr` afterwards.

**B28 restore_and_slug.** Tenant 4 (`umbrella`, deleted). Value: `{create_live_slug, live_after_restore, lock_after_restore, deleted_after, lock_after_delete}`: (a) create a new tenant `umbrella` (error label), (b) restore tenant 4 (clear `deleted_at`, `updated_at` NOW, version +1) and report whether the slug is now among the live slugs, (c) the `lock_version` after the restore, (d) soft delete again and report `deleted_at`, (e) `lock_version` after.

**B29 cross_tenant_write_guard.** Acting as tenant 2: first, unscoped lookup of the id of tenant 1's invoice `INV-1-2026-02`. Then, scoped to tenant 2: bulk-set that invoice's status `void` (affected rows), bulk-delete its items (affected rows), insert a credit of 5.00 (reason `own`, `created_at` NOW). Value: `{updated, deleted, t1_status, t1_items, t1_balance, t2_balance}`, the last four read back with tenant 1 / tenant 2 scoped queries.

**B30 savepoints.** Tenant 3. Transaction one: credit +7.00 `sp-a`; inside a savepoint credit +8.00 `sp-b` and then a payment of 0.00 on invoice `INV-3-2026-02` (fails; the savepoint rolls back); credit +9.00 `sp-c`; commit. Transaction two: credit +4.00 `sp-d`, then abort with the application error `conflict` (the transaction rolls back). All credits `created_at` NOW. Value: `{inner, outer, reasons, balance}`: `inner` the label of the failed insert, `outer` the label of transaction two (`conflict`), `reasons` the tenant's credit reasons starting `sp-` (order reason asc), `balance` the sum of the tenant's credits.

**B31 bulk_seats.** Add 2 seats to every `active` subscription of tenants 1 and 2 with one bulk update (`seats = seats + 2`, `lock_version + 1`, `updated_at` NOW). Value: `{affected, rows: [{tenant, seats, lock_version, updated_at}]}` with the tenants' non-canceled subscriptions (order: tenant id asc).

## 7. Invariants

See `invariants.sql`: items sum to the subtotal, totals add up, `amount_paid` equals the payments, items agree with their invoice's tenant, at most one non-canceled subscription per tenant.

## 8. Dialect notes

- **[D] NULL ordering (B02, B10).** Postgres: ascending NULLS LAST, descending NULLS FIRST. SQLite is the opposite. Both ORMs state placement.
- **[D] Decimals (B04..B06, B12, B18).** SQLite stores decimals as REAL; sums may differ in the last bit and are rounded to the column's scale before printing. No step compares a decimal for exact equality in SQL.
- **[D] Timestamps (B04, B11).** SQLite stores `YYYY-MM-DD HH:MM:SS.ffffff` text; range comparison is text comparison; every timestamp the ORM binds must use the same 6-digit form.
- **Row locks.** None used (SQLite has no row locks).
