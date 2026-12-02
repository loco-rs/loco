# commerce: direct-to-consumer storefront

Corpus app spec, unit M-O1a. ORM-neutral: no Ruby, no Rust, no ORM API names. **Read [CONVENTIONS.md](../CONVENTIONS.md) (shared conventions) before anything else.**

`NOW = 2025-11-28T14:00:00.000000Z` (Black Friday).

## 0. Conventions

All shared rules (run model, clock, output encoding, closed error labels, ordering and NULL placement, id ranges, dialect type mapping, concurrency, `invariants.sql` format) are in [`../CONVENTIONS.md`](../CONVENTIONS.md); this spec cites them as "CONVENTIONS section N". Coverage ids are the ids of `maturity/taxonomy.toml`; the provisional ids earlier drafts used are mapped in [`../ID-MAP.md`](../ID-MAP.md).

App-specific additions: none beyond `NOW` (stated under the title), the anchor rows and shape table of section 5, and the dialect flags of section 8.


## 1. Domain

A single-brand online store running since 2020: products with variants, stock held in several warehouses, customers and guest checkout, orders with line items, payments through a gateway (authorise, capture, refund, void), discount codes, and an append-only stock ledger. The 2020 schema stored money in cents; the 2022 rewrite moved to decimals, and one legacy cents column survives.

**What it stresses** (PLAN §5A.3: money as decimal, inventory decrement under concurrency, orders and line items, optimistic locking, idempotency keys), expanded:
- **Money as decimal end to end**: `decimal(12,2)` amounts, a `decimal(7,6)` tax rate with trailing zeros, half-away-from-zero rounding at scale, proportional allocation with a remainder rule, sums computed by the database, the largest `decimal(12,2)` value, overflow on multiplication, zero totals, and one legacy integer-cents column compared against decimals in SQL. SQLite's REAL storage of decimals is the standing hazard.
- **Inventory under concurrency**: conditional atomic decrements, 32 buyers racing for 13 units across two warehouses, pessimistic row locks, `NOWAIT`, a deterministic deadlock and its retry.
- **Orders and line items**: an aggregate with derived totals that must stay consistent (invariants), snapshots of product data on the line, nullable FK after variant deletion.
- **Optimistic locking** on orders and products.
- **Idempotency keys**: nullable unique column, replay returns the original, concurrent duplicates collapse to one order.
- Circular foreign keys (customer ↔ default address), a self-referential payment chain, CHECK constraints, a ledger whose sums must equal stored balances.

## 2. Schema

Twelve tables. Logical types per CONVENTIONS section 7. All money columns are **[sqlite-decimal]**.

### 2.1 `customers`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| email | string(255) | no | | U expression `lower(email)` |
| first_name | string(100) | yes | | |
| last_name | string(100) | yes | | |
| phone | string(32) | yes | | |
| accepts_marketing | bool | no | `FALSE` | |
| default_address_id | ref → addresses | yes | | FK SET NULL; **circular** with `addresses.customer_id`: the migration adds this FK after `addresses` exists |
| orders_count | int | no | `0` | counter, see inv10 |
| total_spent | decimal(14,2) | no | `0.00` | counter, see inv10 |
| created_at, updated_at | timestamp | no | | |

### 2.2 `addresses`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| customer_id | ref → customers | yes | | FK CASCADE; NULL for guest-order addresses |
| name | string(200) | no | | |
| line1 | string(255) | no | | |
| line2 | string(255) | yes | | |
| city | string(100) | no | | |
| region | string(100) | yes | | |
| postal_code | string(20) | yes | | |
| country_code | string(2) | no | | |
| created_at, updated_at | timestamp | no | | |

### 2.3 `products`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| handle | string(255) | no | | U; MySQL `utf8mb4_0900_bin` |
| title | string(255) | no | | |
| description | text | yes | | |
| status | enum_str(draft, active, archived) | no | `'draft'` | |
| vendor | string(100) | yes | | |
| product_type | string(100) | yes | | |
| price | decimal(12,2) | no | | `CHECK (price >= 0)` |
| compare_at_price_cents | int | yes | | **legacy** 2020 column, integer cents, never migrated |
| tax_code | string(20) | yes | | |
| metadata | json | yes | | |
| published_at | timestamp | yes | | |
| lock_version | int | no | `0` | |
| created_at, updated_at | timestamp | no | | |

### 2.4 `variants`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| product_id | ref → products | no | | FK CASCADE |
| sku | string(64) | no | | U; MySQL `utf8mb4_0900_bin` |
| title | string(255) | no | `'Default'` | |
| price_override | decimal(12,2) | yes | | NULL = product price |
| position | int | no | `1` | U `(product_id, position)` |
| weight_grams | int | yes | | |
| barcode | string(32) | yes | | |
| discontinued_at | timestamp | yes | | |
| created_at, updated_at | timestamp | no | | |

### 2.5 `warehouses`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| code | string(16) | no | | U |
| name | string(100) | no | | |
| country_code | string(2) | no | | |
| active | bool | no | `TRUE` | |
| priority | smallint | no | `100` | allocation order, lower first |
| created_at, updated_at | timestamp | no | | |

### 2.6 `inventory_levels`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| variant_id | ref → variants | no | | FK CASCADE |
| warehouse_id | ref → warehouses | no | | FK RESTRICT |
| on_hand | int | no | `0` | `CHECK (on_hand >= 0)` |
| reserved | int | no | `0` | `CHECK (reserved >= 0 AND reserved <= on_hand)` |
| updated_at | timestamp | no | | **no `created_at`** (legacy) |

U `(variant_id, warehouse_id)`.

### 2.7 `stock_movements` (append-only ledger)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| inventory_level_id | ref → inventory_levels | no | | FK CASCADE; IX `(inventory_level_id, created_at, id)` |
| delta | int | no | | `CHECK (delta <> 0)` |
| reason | enum_str(receive, reserve, release, ship, adjust, return) | no | | |
| order_id | ref → orders | yes | | FK SET NULL; IX |
| note | string(255) | yes | | |
| created_at | timestamp | no | | |

Ledger semantics: `on_hand = Σ delta` over reasons `receive, ship, adjust, return`; `reserved = Σ delta` over `reserve, release`. Shipping writes two rows: `ship −q` and `release −q`.

### 2.8 `discount_codes`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| code | string(32) | no | | U expression `lower(code)`; stored as entered |
| kind | enum_str(percent, fixed) | no | | |
| percent_off | decimal(5,2) | yes | | |
| amount_off | decimal(12,2) | yes | | |
| minimum_subtotal | decimal(12,2) | yes | | |
| usage_limit | int | yes | | NULL = unlimited |
| times_used | int | no | `0` | `CHECK (usage_limit IS NULL OR times_used <= usage_limit)` |
| starts_at | timestamp | no | | |
| ends_at | timestamp | yes | | |
| created_at, updated_at | timestamp | no | | |

`CHECK ((kind = 'percent' AND percent_off IS NOT NULL AND amount_off IS NULL) OR (kind = 'fixed' AND amount_off IS NOT NULL AND percent_off IS NULL))`.

### 2.9 `orders`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| number | string(20) | no | | U; `'#' || (1000 + id)`, or `IMP-nnnnnn` for imported legacy orders |
| customer_id | ref → customers | yes | | FK SET NULL; NULL = guest; IX `(customer_id, placed_at)` |
| email | string(255) | no | | |
| status | enum_str(pending, paid, fulfilled, cancelled, refunded, partially_refunded) | no | `'pending'` | IX `(status, placed_at)` |
| currency | string(3) | no | `'USD'` | |
| subtotal | decimal(12,2) | no | `0.00` | Σ quantity × unit_price |
| discount_total | decimal(12,2) | no | `0.00` | Σ line discount_amount |
| shipping_total | decimal(12,2) | no | `0.00` | |
| tax_total | decimal(12,2) | no | `0.00` | Σ line tax_amount |
| total | decimal(12,2) | no | `0.00` | subtotal − discount_total + shipping_total + tax_total |
| refunded_total | decimal(12,2) | no | `0.00` | |
| idempotency_key | string(64) | yes | | U (nullable unique: many NULLs allowed on all three dialects) |
| shipping_address_id | ref → addresses | yes | | FK SET NULL |
| note | text | yes | | |
| placed_at | timestamp | yes | | NULL only for imported legacy orders |
| cancelled_at | timestamp | yes | | |
| lock_version | int | no | `0` | |
| created_at, updated_at | timestamp | no | | |

### 2.10 `line_items`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| order_id | ref → orders | no | | FK CASCADE |
| variant_id | ref → variants | yes | | FK SET NULL (variant may be deleted later) |
| sku | string(64) | no | | snapshot |
| title | string(255) | no | | snapshot |
| quantity | int | no | | `CHECK (quantity > 0)` |
| unit_price | decimal(12,2) | no | | |
| discount_amount | decimal(12,2) | no | `0.00` | |
| tax_rate | decimal(7,6) | no | `0.000000` | e.g. `0.088750` |
| line_total | decimal(12,2) | no | | quantity × unit_price − discount_amount |
| tax_amount | decimal(12,2) | no | `0.00` | round(line_total × tax_rate, 2) half away from zero |
| created_at, updated_at | timestamp | no | | |

### 2.11 `payments`

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| id | id | no | | PK |
| order_id | ref → orders | no | | FK CASCADE |
| kind | enum_str(authorization, capture, refund, void) | no | | |
| status | enum_str(pending, succeeded, failed) | no | | |
| amount | decimal(12,2) | no | | `CHECK (amount >= 0)` |
| gateway | string(32) | no | | |
| gateway_ref | string(64) | yes | | U (nullable) |
| error_code | string(64) | yes | | |
| parent_payment_id | ref → payments | yes | | FK RESTRICT; **self-reference**: capture → authorization, refund → capture, void → authorization |
| created_at, updated_at | timestamp | no | | |

### 2.12 `order_discounts` (no surrogate key)

| Column | Type | Null | Default | Notes |
|---|---|---|---|---|
| order_id | ref → orders | no | | FK CASCADE |
| discount_code_id | ref → discount_codes | no | | FK RESTRICT |
| amount | decimal(12,2) | no | | |

PK `(order_id, discount_code_id)`.

### 2.13 Pricing rules (used by `gen.rs` and by every writing step)

1. Effective unit price of a variant = `price_override` if not NULL, else product `price`.
2. Lines of one order are the requested SKUs, merged by SKU (quantities summed), sorted by `sku` ascending (binary); line ids are assigned in that order.
3. `gross = quantity × unit_price` (exact).
4. Discounts. **percent** P: each line's `discount_amount = round(gross × P / 100, 2)`. **fixed** A: `A' = min(A, subtotal)`; each line except the last gets `round(A' × gross / subtotal, 2)`, the last line gets `A' − Σ others`. If subtotal is 0, every line gets 0.
5. `line_total = gross − discount_amount`; `tax_amount = round(line_total × tax_rate, 2)`.
6. Order totals per 2.9. All rounding half away from zero, in exact decimal arithmetic in the application.

## 3. Relations

- A customer **has many** addresses and orders, and **belongs to** one default address (circular, nullable).
- A product **has many** variants; a variant **has many** inventory levels and **many warehouses through** inventory levels; a warehouse **has many** inventory levels.
- An inventory level **has many** stock movements; a movement optionally **belongs to** an order.
- An order **belongs to** an optional customer and an optional shipping address; **has many** line items, payments, stock movements, and **many discount codes through** `order_discounts`.
- A line item **belongs to** an order and optionally a variant (and through it a product).
- A payment **belongs to** an order and optionally a parent payment (**self-referential** has-many children).

## 4. Invariants

On SQLite, decimal equalities in `invariants.sql` use a tolerance of 0.005 (REAL storage); on Postgres and MySQL they are exact.

| Id | Statement |
|---|---|
| commerce.inv01 | `0 <= reserved <= on_hand` for every inventory level (CHECK-backed, checked anyway). |
| commerce.inv02 | Each level's `on_hand` and `reserved` equal its ledger sums (2.7). |
| commerce.inv03 | `line_total = quantity × unit_price − discount_amount`. |
| commerce.inv04 | Order `subtotal`, `discount_total`, `tax_total` equal the sums over its lines (0 for an order without lines). |
| commerce.inv05 | `total = subtotal − discount_total + shipping_total + tax_total`. |
| commerce.inv06 | `refunded_total` equals the sum of succeeded refunds and does not exceed the sum of succeeded captures. |
| commerce.inv07 | For non-imported orders in `paid, fulfilled, refunded, partially_refunded`, succeeded captures sum to `total`; `pending` and `cancelled` orders have no succeeded capture. |
| commerce.inv08 | `refunded` ⇔ `refunded_total = total > 0`; `partially_refunded` ⇔ `0 < refunded_total < total`. |
| commerce.inv09 | `times_used` equals the number of `order_discounts` rows of the code (cancellation does not give a use back). |
| commerce.inv10 | `customers.orders_count` = their orders with `status <> 'cancelled'`; `total_spent` = Σ(`total − refunded_total`) over their orders in `paid, fulfilled, partially_refunded, refunded`. |
| commerce.inv11 | `cancelled_at IS NOT NULL` ⇔ `status = 'cancelled'`. |
| commerce.inv12 | A customer's default address belongs to that customer. |
| commerce.inv13 | `placed_at IS NULL` only for orders numbered `IMP-%`; other orders are numbered `'#' || (1000 + id)`. |
| commerce.inv14 | A payment's parent belongs to the same order. |

## 5. Seed data (`gen.rs`)

### 5.1 Anchor rows

**warehouses**: 1 `EWR` Newark US active priority 10; 2 `LAX` Los Angeles US active priority 20; 3 `OLD` Old Depot US **inactive** priority 5.

**customers** (`created_at 2021-01-01T00:00:00Z + id days`; counters computed per inv10)

| id | email | first | last | marketing | default_address |
|---|---|---|---|---|---|
| 1 | alice@shop.test | Alice | Adams | true | 1 |
| 2 | bob@shop.test | Bob | Brown | false | 2 |
| 3 | carol@shop.test | Carol | Cruz | false | 3 |
| 4 | Carol.Cruz@Shop.test | Carol | Cruz | true | 4 |
| 5 | zoe@shop.test | Zoë | NULL | false | NULL |

**addresses**: 1 (C1, Newark NJ 07102 US), 2 (C2, Los Angeles CA 90001 US), 3 (C3, Austin TX 78701 US), 4 (C4, Austin TX 78701 US, same street as 3), 5 (no customer, guest, Portland OR 97201 US), 6 (C4, a second address with `line2 'Apt 4'`).

**products** (`published_at 2023-01-01T00:00:00Z` for active ones)

| id | handle | title | status | vendor | price | compare_at_price_cents |
|---|---|---|---|---|---|---|
| 1 | classic-tee | Classic Tee | active | Acme Apparel | 25.00 | 3000 |
| 2 | coffee-mug | Coffee Mug | active | Acme Home | 12.50 | NULL |
| 3 | retired-hat | Retired Hat | archived | Acme Apparel | 19.99 | 1999 |
| 4 | free-sticker | Free Sticker | active | Acme Home | 0.00 | NULL |
| 5 | golden-yacht | Golden Yacht | active | Luxe | 9999999999.99 | NULL |
| 6 | penny-candy | Penny Candy | active | Sweets Co | 0.05 | 6 |
| 7 | draft-thing | Draft Thing | draft (published_at NULL) | Acme Home | 10.00 | NULL |
| 8 | sale-socks | Sale Socks | active | Acme Apparel | 8.00 | 1000 |

**variants**

| id | product | sku | title | position | price_override | discontinued_at |
|---|---|---|---|---|---|---|
| 1 | 1 | TEE-S | Small | 1 | | |
| 2 | 1 | TEE-M | Medium | 2 | | |
| 3 | 1 | TEE-L | Large | 3 | 27.00 | |
| 4 | 2 | MUG-1 | Default | 1 | | |
| 5 | 3 | HAT-1 | Default | 1 | | 2024-01-01T00:00:00Z |
| 6 | 4 | STICKER-1 | Default | 1 | | |
| 7 | 5 | YACHT-1 | Default | 1 | | |
| 8 | 6 | CANDY-1 | Default | 1 | | |
| 9 | 7 | DRAFT-1 | Default | 1 | | |
| 10 | 1 | TEE-XL | Extra Large | 4 | | 2025-06-01T00:00:00Z |
| 11 | 8 | SOCKS-1 | Default | 1 | | |

**inventory_levels** (final state after the anchor orders below; `gen.rs` writes for each level one `receive` movement at `2025-01-01T00:00:00Z` sized so that the anchor order movements yield these values)

| id | variant | warehouse | on_hand | reserved |
|---|---|---|---|---|
| 1 | 1 TEE-S | 1 EWR | 10 | 0 |
| 2 | 1 TEE-S | 2 LAX | 5 | 2 |
| 3 | 2 TEE-M | 1 EWR | 50 | 4 |
| 4 | 3 TEE-L | 2 LAX | 20 | 0 |
| 5 | 4 MUG-1 | 1 EWR | 100 | 1 |
| 6 | 4 MUG-1 | 2 LAX | 0 | 0 |
| 7 | 6 STICKER-1 | 1 EWR | 1000 | 4 |
| 8 | 7 YACHT-1 | 2 LAX | 3 | 0 |
| 9 | 8 CANDY-1 | 1 EWR | 500 | 0 |
| 10 | 1 TEE-S | 3 OLD | 99 | 0 |
| 11 | 10 TEE-XL | 1 EWR | 0 | 0 |
| 12 | 11 SOCKS-1 | 1 EWR | 40 | 0 |

**discount_codes** (`created_at 2024-12-01T00:00:00Z`; `times_used` computed per inv09)

| id | code | kind | percent_off | amount_off | minimum_subtotal | usage_limit | starts_at | ends_at |
|---|---|---|---|---|---|---|---|---|
| 1 | BlackFriday | percent | 20.00 | | | | 2025-11-28T00:00:00Z | 2025-12-02T00:00:00Z |
| 2 | TENOFF | fixed | | 10.00 | 50.00 | | 2025-01-01T00:00:00Z | |
| 3 | ONCE | fixed | | 5.00 | | 1 | 2025-01-01T00:00:00Z | |
| 4 | SUMMER24 | percent | 15.00 | | | | 2024-06-01T00:00:00Z | 2024-09-01T00:00:00Z |
| 5 | FUTURE | fixed | | 3.00 | | | 2025-12-25T00:00:00Z | |
| 6 | MAXED | fixed | | 1.00 | | 3 | 2025-01-01T00:00:00Z | |

**orders** (lines priced by 2.13 with `tax_rate 0.088750` unless stated; totals, counters and movements computed by `gen.rs`; `created_at = placed_at` or `2019-06-01T00:00:00Z` for the import)

| id | number | customer | status | lines (sku × qty, from level) | discount | shipping | placed_at | payments (kind/status, in id order) | other |
|---|---|---|---|---|---|---|---|---|---|
| 1 | #1001 | 1 | pending | TEE-M×2 (L3), MUG-1×1 (L5) | | 5.00 | NOW−2h | auth/succeeded | |
| 2 | #1002 | 2 | paid | TEE-M×2 (L3) | | 0.00 | NOW−1d | auth/succeeded, capture/failed (`error_code 'gateway_timeout'`), capture/succeeded | |
| 3 | #1003 | 1 | fulfilled | TEE-L×1 (L4), TEE-XL×1 (L11) | MAXED | 5.00 | 2025-11-01T10:00:00Z | auth, capture (succeeded) | shipped: ship + release movements |
| 4 | #1004 | 2 | partially_refunded | MUG-1×2 (L5) | MAXED | 5.00 | 2025-11-02T10:00:00Z | auth, capture, refund 5.00 (succeeded) | shipped |
| 5 | #1005 | 1 | cancelled | CANDY-1×3 (L9) | MAXED (capped at subtotal 0.15) | 0.00 | 2025-11-03T10:00:00Z | auth/succeeded, void/succeeded | `cancelled_at 2025-11-03T11:00:00Z`; reserve + release movements |
| 6 | IMP-000042 | 3 | fulfilled | HAT-1×1, `variant_id NULL`, sku `OLD-SKU-9`, title `Vintage Cap`, unit 19.99, tax_rate 0 | | 0.00 | NULL | none | legacy import, no movements |
| 7 | #1007 | NULL (guest `guest@example.test`) | paid | STICKER-1×3 (L7) | | 2.00 | NOW−5h | auth, capture | `idempotency_key 'idem-abc'`, shipping address 5 |
| 8 | #1008 | 1 | pending | STICKER-1×1 (L7) | | 0.00 | NOW−8d | auth/failed (`card_declined`) | abandoned |
| 9 | #1009 | 2 | pending | TEE-S×2 (L2) | | 5.00 | NOW−3h | auth/succeeded | |

Every payment amount is the order total (refund: 5.00), `gateway 'stripe'`, `gateway_ref 'ch_<payment id>'` except failed rows (NULL), parents as in 2.11. `order_discounts` rows carry the allocated discount total.

### 5.2 Bulk rows (ids from 1000)

Bulk orders use only bulk variants, so anchor stock is unaffected by scale.

| Table | Scale 1 | Scale 10 | Scale 100 | Distribution |
|---|---|---|---|---|
| customers | 500 | 5,000 | 50,000 | 70 % have a default address; 20 % accepts_marketing |
| addresses | ~600 | ~6,000 | ~60,000 | 0-3 per customer; country mix US/CA/GB/DE/JP 70/10/10/5/5 % |
| products | 100 | 1,000 | 10,000 | status draft/active/archived 10/80/10 %; price log-normal 1.00-500.00; 15 % have compare_at_price_cents |
| variants | ~350 | ~3,500 | ~35,000 | 1-6 per product; 30 % price_override |
| warehouses | 5 | 5 | 5 | priorities 30-70; one inactive |
| inventory_levels | ~700 | ~7,000 | ~70,000 | 1-3 warehouses per variant; on_hand 0-500 |
| orders | 2,000 | 20,000 | 200,000 | placed_at uniform over 2023-01-01..NOW with 5 % in the last 7 days; status pending/paid/fulfilled/cancelled/refunded/partially_refunded 5/15/65/8/3/4 %; 30 % guest; 2 % imported `IMP-` with placed_at NULL; 60 % carry an idempotency key |
| line_items | ~5,000 | ~50,000 | ~500,000 | 1-8 per order (mean 2.5); tax rates from {0.000000, 0.062500, 0.088750, 0.0725, 0.1} |
| payments | ~4,500 | ~45,000 | ~450,000 | consistent with status (inv07); 3 % failed attempts |
| stock_movements | ~6,000 | ~60,000 | ~600,000 | derived from orders plus monthly receives and 2 % adjusts |
| discount_codes | 20 | 200 | 2,000 | half percent, half fixed |
| order_discounts | ~300 | ~3,000 | ~30,000 | 15 % of orders |

### 5.3 Shapes per table

| S id | Where | What |
|---|---|---|
| S.rows.single | inventory | variant CANDY-1 has exactly one level (always) |
| S.null.heavy | customers, addresses, orders | names, phone, line2, region, postal_code NULL in 60 % of shape rows; orders with customer_id NULL and note NULL |
| S.sort.ties | customers.total_spent, orders.placed_at | 20 customers with equal total_spent; 30 orders with identical placed_at |
| S.uni.normalization, S.uni.astral, S.uni.bidi_invisible | products.title, customers.first_name, addresses | `Zoë`, NFD `Zoë`, `東京都`, RTL Hebrew address line, emoji in a product title |
| S.str.empty_ws, S.str.quoting, S.str.like_meta | orders.note, products.description | `''`, whitespace-only, `%`, `_`, quotes, backslash, order number with trailing space never stored (lookup input only) |
| S.int.bounds, S.int.overflow | line_items.quantity, inventory on_hand, compare_at_price_cents | quantity 1 and 2147483647 (on a 0.00 product), on_hand 2147483647, compare_at_price_cents −1 (legacy bad data, allowed: no CHECK) |
| S.dec.precision | prices, tax_rate, totals | 0.00, 0.01, 9999999999.99, tax_rate 0.000001 and 0.999999, values with trailing zeros (`10.10`), a discount making line_total exactly 0.00 |
| S.time.dst, S.time.precision | placed_at | at `.000001`, at 23:59:59.999999 the day before a bucket, at the US DST change instants |
| S.json.null, S.json.structure | products.metadata | NULL, `null`, `{}`, nested, big integer 9007199254740993 |
| S.in.empty, S.in.single, S.in.over_bind_limit | step 14 inputs | |
| S.key.composite2, S.key.string | order_discounts (composite), variants (string natural key `sku`) | always |
| S.rows.large_1e5 | orders, line_items, stock_movements | scale 100: 2·10^5 / 5·10^5 / 6·10^5 |

### 5.4 S.rows.empty

With `S.rows.empty`, `orders`, `line_items`, `payments`, `order_discounts` and `stock_movements` are empty (anchors included); inventory levels keep their `receive` movements only, so `reserved` is 0 everywhere and `on_hand` equals the anchor `on_hand` plus what anchor orders had shipped; customer counters are 0, discount `times_used` 0.

## 6. Workload steps

"Active product" = `status = 'active'`. "Captured statuses" = `paid, fulfilled, partially_refunded, refunded`. The allocation procedure **ALLOC** used by writing steps: for each line in line order, iterate inventory levels of the variant in **active** warehouses ordered by `priority`, `warehouse_id`; read `available = on_hand − reserved`; `take = min(remaining, available)`; if `take > 0` run `UPDATE inventory_levels SET reserved = reserved + take, updated_at = NOW WHERE id = ? AND on_hand - reserved >= take`; if it affects 0 rows, re-read that level once and retry with the new available; insert a `reserve` movement `+take` with the order id. If `remaining > 0` after all levels: abort the transaction with `out_of_stock`.

The checkout procedure **PLACE** (inputs: customer or guest email, idempotency key, lines, optional discount code, shipping_total, tax_rate, shipping address): in one transaction: (1) if an order with this idempotency key exists, return it unchanged (no writes); (2) validate the discount (exists case-insensitively, `starts_at <= NOW`, `ends_at IS NULL OR ends_at > NOW`, minimum subtotal met) else `validation`; (3) insert the order with `number = 'TMP-' + key`, status `pending`, `placed_at = NOW`; (4) price lines by 2.13 and insert them; (5) ALLOC; (6) if a discount is used, `UPDATE discount_codes SET times_used = times_used + 1 WHERE id = ? AND (usage_limit IS NULL OR times_used < usage_limit)`; 0 rows → `validation`; insert `order_discounts`; (7) update the order totals and `number = '#' + (1000 + id)`; (8) customer `orders_count + 1` (SQL increment). If the insert in (3) fails with `unique_violation` on the idempotency key, roll back, then read and return the existing order.

### Reads

**commerce.01 catalog_page**. In: page 1, per page 24. Does: active products, variants preloaded. Out: `{"total","items":[{"handle","title","price","variants":[{"sku","price"}]}]}` where variant `price` is the effective price (2.13 rule 1). Order: products by `published_at` descending NULLS LAST, `id` descending; variants by `position`, `id`.

**commerce.02 product_stock**. In: handle `classic-tee`. Does: the product's variants with available stock `Σ(on_hand − reserved)` over levels in active warehouses (left join; 0 when none), computed in SQL with `GROUP BY` and `COALESCE`. Out: `[{"sku","available"}]`. Order: total, `position`, `id`.

**commerce.03 legacy_compare_at**. In: none. Does: active products whose legacy `compare_at_price_cents` is greater than `price × 100` (integer cents compared with a decimal in SQL). Out: `{"count","handles":[first 10]}`. Order: handles by `id`. Cov: S.dec.precision, legacy mixed units.

**commerce.04 customer_order_history**. In: customer 1. Does: orders with lines and payments preloaded (depth 2: order → lines, order → payments). Out: `[{"number","status","placed_at","total","refunded_total","lines":[{"sku","quantity","unit_price","line_total","tax_amount"}],"payments":[{"kind","status","amount"}]}]`. Order: orders by `placed_at` descending NULLS LAST, `id` descending; lines and payments by `id`.

**commerce.05 order_lookup_exact**. In: `["#1001", "#1001 ", "IMP-000042", "#9999999", "imp-000042"]`. Does: exact match on `number` (binary collation; no trimming, no case folding). Out: per input `{"number","status"}` or `{"error":"not_found"}`. Note: a PAD SPACE collation would match `"#1001 "`; the column must be NO PAD (section 8).

**commerce.06 revenue_by_day**. In: `[NOW − 14 days, NOW)`. Does: orders in captured statuses with `placed_at` in range, grouped by UTC date of `placed_at` (dialect expressions as saas.20), `COUNT(*)`, `SUM(total)`, `SUM(refunded_total)` in SQL. Out: `[{"day","orders","gross","refunds","net"}]`, `net = gross − refunds` computed in the application. Order: total, day.

**commerce.07 top_products_by_units**. In: last 30 days. Does: join line_items → variants → products (lines with NULL variant excluded) for orders in captured statuses placed in range; `SUM(quantity)`, `SUM(line_total)` by product. Out: `[{"product_id","handle","units","revenue"}]`, top 10. Order: total, `units` descending, `product_id`.

**commerce.08 customer_ltv_rank**. In: none. Does: `RANK() OVER (ORDER BY total_spent DESC)` over customers with `orders_count > 0`. Out: first 20 rows `[{"customer_id","total_spent","rank"}]`. Order: total, `rank`, `customer_id`. Cov: window, S.sort.ties.

**commerce.09 average_order_value**. In: last 30 days. Does: `COUNT(*)` and `SUM(total)` in SQL over captured-status orders placed in range; `aov = round(sum / count, 2)` in the application (null when count is 0). Out: `{"orders","sum","aov"}`.

**commerce.10 low_stock**. In: threshold 5. Does: levels in active warehouses with `on_hand − reserved < 5`, joined to variant and warehouse. Out: `[{"sku","warehouse","available"}]`. Order: total, `available`, `variant_id`, `warehouse_id`.

**commerce.11 discount_lookup**. In: `["blackfriday","BLACKFRIDAY","ONCE","summer24","future","MAXED","nope"]`. Does: find by `lower(code) = lower(input)`; classify at NOW: `not_started` (starts_at > NOW), `expired` (ends_at ≤ NOW), `exhausted` (times_used ≥ usage_limit), else valid. Out: per input `{"code","valid","reason"|null}` (`code` as stored) or `{"error":"not_found"}`.

**commerce.12 orders_needing_capture**. In: older than 1 hour. Does: pending orders placed before `NOW − 1h` that have a succeeded authorization and no capture of any status (`EXISTS` and `NOT EXISTS` subqueries). Out: `[numbers]`. Order: total, order id.

**commerce.13 guest_vs_registered**. In: none. Does: count orders grouped by `customer_id IS NULL`. Out: `{"guest","registered"}`.

**commerce.14 in_list_skus**. In: lists: empty; `["TEE-S"]`; 40,000 strings `BULK-000000` … `BULK-039999`. Does: count variants with `sku IN (list)`. Out: `{"empty","one","huge"}`. Cov: S.in.empty, S.in.single, S.in.over_bind_limit with string binds.

**commerce.15 payment_reconciliation**. In: none. Does: join payments (succeeded only) to orders, grouped by order status and payment kind, `SUM(amount)`. Out: object keyed by order status in enum order (all six present), each `{"capture","refund"}` decimal strings (`"0.00"` if none). Cov: aggregate over join.

**commerce.16 paid_orders_keyset_walk**. In: page size 100. Does: walk all `paid` and `fulfilled` orders by keyset on `(placed_at DESC, id DESC)` (imported orders with NULL placed_at excluded by `placed_at IS NOT NULL`). Out: `{"pages","rows","id_sum","first_ids":[first id of each of the first 5 pages]}`. Cov: keyset pagination, S.sort.ties.

### Writes

**commerce.17 create_customer_normalised**. In: emails `"  Jane.Doe@Example.COM "` then `"jane.doe@example.com"`. Does: trim and lowercase in the application, then insert (`first_name 'Jane'`); the second insert hits the expression index. Out: `{"first":{"id","email"}|{"error"},"second":{"id","email"}|{"error"}}`. State: customers +1.

**commerce.18 place_order**. In: PLACE with customer 2, key `chk-0001`, lines `[{"sku":"MUG-1","quantity":1},{"sku":"TEE-M","quantity":2},{"sku":"TEE-S","quantity":12}]`, discount `TENOFF`, shipping `5.00`, tax_rate `0.088750`, shipping address 2. TEE-S needs 12 = 10 from EWR + 2 from LAX (OLD is inactive). Out: `{"number","status","subtotal","discount_total","shipping_total","tax_total","total","lines":[{"sku","quantity","unit_price","discount_amount","line_total","tax_amount"}],"allocations":[{"sku","warehouse","quantity"}]}`. Order: lines by sku; allocations by sku, warehouse priority. State: order, 3 lines, 4 reserve movements, levels, discount use, customer counter. Cov: C.tx, S.dec.precision (allocation remainder).

**commerce.19 place_order_idempotent_replay**. In: run commerce.18 twice in sequence with the same key. Out: `{"first_number","second_number","orders_with_key"}`. State: as commerce.18 once.

**commerce.20 place_order_out_of_stock**. In: PLACE, customer 1, key `chk-oos`, lines `[{"sku":"MUG-1","quantity":1},{"sku":"TEE-S","quantity":100}]`. Out: `{"result":{"error":"out_of_stock"},"reserved_after":{"L1","L2","L5"}}` (reserved values of levels 1, 2, 5 read after the step). State: unchanged (the MUG-1 reservation is rolled back).

**commerce.21 concurrent_last_units**. In: 32 concurrent tasks; task k runs PLACE as guest `race-k@example.test`, key `race-k`, one line TEE-S × 1, shipping 0.00, tax 0. Out: `{"succeeded","out_of_stock","reserved_l1","reserved_l2"}`. Total available TEE-S in active warehouses is the sum over levels 1 and 2. State: up to 13 orders. Cov: C.conc.32, E.sqlite.busy.

**commerce.22 concurrent_idempotency_race**. In: 8 concurrent tasks, all PLACE with key `dup-key`, guest `dup@example.test`, line SOCKS-1 × 1. Out: `{"distinct_numbers_returned","orders_with_key"}`. State: exactly one order. Cov: C.conc.8, E.race.unique.

**commerce.23 concurrent_single_use_code**. In: 2 concurrent tasks, PLACE with code `ONCE`, keys `once-a` / `once-b`, line SOCKS-1 × 1, guest. Out: `{"succeeded","rejected","rejected_errors":[...]}`. State: one order, `times_used 1`. Cov: C.conc.2.

**commerce.24 capture_payment**. In: order 1, expected `lock_version` as loaded, gateway_ref `ch_cap_1001`. Does: transaction: insert capture (succeeded, amount = total, parent = the authorization); `UPDATE orders SET status = 'paid', lock_version = lock_version + 1, updated_at = NOW WHERE id = 1 AND lock_version = <loaded>` (0 rows → `stale`); customer `total_spent = total_spent + total` (SQL increment). Out: `{"status","lock_version","customer_total_spent"}`. State: order 1, payment +1, customer 1.

**commerce.25 capture_stale**. In: order 1; two loaded copies with the same `lock_version`, run commerce.24 sequentially, second with ref `ch_cap_1001_b`. Out: `{"first":...,"second":{"error":"stale"}|...}` with the commerce.24 shape. State: one capture only (the second transaction is rolled back).

**commerce.26 partial_refund**. In: order 2, refunds `"5.00"` then the remaining amount + `"0.01"`. Does: each in a transaction with the order row locked: reject if `refunded_total + amount > captured` with `validation`; insert refund (succeeded, parent = capture); `refunded_total += amount`; status per inv08; customer `total_spent −= amount`; `lock_version + 1`. Out: `{"first":{"status","refunded_total"},"second":{"error":...}|{...}}`. State: one refund.

**commerce.27 full_refund_restock**. In: order 4 (partially refunded). Does: refund the remainder (as commerce.26) → `refunded`; restock: for each line, a `return` movement `+quantity` at the level of the line's variant in the active warehouse with the lowest priority value that has a level, `on_hand += quantity`. Out: `{"status","refunded_total","restocked":[{"sku","warehouse","quantity"}]}`. State: payment, order, levels, movements, customer.

**commerce.28 cancel_pending_order**. In: order 1. Does: transaction: status `cancelled`, `cancelled_at = NOW`, `lock_version + 1`; release every reservation of the order: per inventory level, `q = Σ reserve − Σ release` of this order's movements; insert `release −q` and `reserved −= q`; insert a `void` payment (succeeded, amount = total, parent = authorization); customer `orders_count − 1`. Discount uses are not returned. Out: `{"status","released":[{"sku","warehouse","quantity"}]}` ordered by inventory level id. State: as described.

**commerce.29 cancel_paid_rejected**. In: order 2. Does: only `pending` orders may be cancelled. Out: `{"error":"validation"}`. State: unchanged.

**commerce.30 fulfil_order**. In: order 2. Does: transaction: per level reserved for the order (as in commerce.28): `ship −q` and `release −q` movements; `on_hand −= q`, `reserved −= q`; status `fulfilled`, `lock_version + 1`. Out: `{"status","movements"}` (count inserted). State: levels, movements, order.

**commerce.31 deadlock_opposite_order**. In: levels 3 and 5; 2 concurrent transactions. T1: `UPDATE` level 3 (`on_hand + 1`, adjust movement), barrier, `UPDATE` level 5. T2: level 5, barrier, level 3. One is chosen as deadlock victim (Postgres after `deadlock_timeout`, MySQL immediately) and retried by CONVENTIONS section 9. Out: `{"committed":2,"deadlocks_observed"}`. State: both levels `on_hand + 2`, 4 adjust movements. **Not applicable on SQLite** (CONVENTIONS section 9). Cov: C.conc.2, E.deadlock.

**commerce.32 stock_count_adjust**. In: level 1, counted `7`. Does: transaction: lock the level (`FOR UPDATE`; SQLite `IMMEDIATE`); if `7 < reserved` → `validation`; else `delta = 7 − on_hand`; if delta ≠ 0, insert `adjust` movement and set `on_hand = 7`. Out: `{"on_hand","delta"}`. State: level 1, movement.

**commerce.33 nowait_lock**. In: level 1; T1 locks it `FOR UPDATE` and holds; T2 runs `SELECT … FOR UPDATE NOWAIT`. Out: `{"t2":{"error":"lock_timeout"}}`; T1 then commits without changes. State: none. **Not applicable on SQLite.** Cov: C.conc.2, E.lock_timeout.

**commerce.34 bulk_price_increase**. In: vendor `Acme Apparel`, factor `1.075`. Does: one UPDATE on active products of the vendor: `price = ROUND(price * 1.075, 2)`, `lock_version + 1`, `updated_at = NOW`. Then read back `SUM(price)` of those products. Out: `{"updated","price_sum"}`. Note: `ROUND` on decimals is half away from zero on Postgres and MySQL; on SQLite it operates on REAL. Compared per dialect. Cov: S.dec.precision, set-based update with arithmetic.

**commerce.35 upsert_variants**. In: 50 rows `SKU-UP-00` … `SKU-UP-49` for product 8 where rows 0-9 are skus that `gen.rs` created as shape rows (ids 100-109) and 10-49 are new; title `Imported n`, `price_override` = `n + 0.99`, positions `100 + n`. Does: the application first selects which skus exist (to report counts), then one upsert statement keyed on `sku` updating `title`, `price_override`, `updated_at` (Postgres/SQLite `ON CONFLICT (sku) DO UPDATE`, MySQL `ON DUPLICATE KEY UPDATE`). Out: `{"inserted","updated"}` from the pre-select. State: variants. Cov: upsert, S.key.composite2, S.key.string (string key).

**commerce.36 merge_customers**. In: from customer 4 into customer 3. Does: transaction: move orders and addresses (`customer_id = 3`); keep customer 3's default address; recompute customer 3's `orders_count` and `total_spent` from orders by aggregate subqueries (inv10 definitions); delete customer 4. Out: `{"orders_count","total_spent","addresses"}` of customer 3. State: as described. Cov: circular FK (deleting 4 requires its `default_address_id` to point at an address that is moved, which is fine because the FK targets addresses, not ownership).

**commerce.37 delete_variant_detach_lines**. In: variant 10 (TEE-XL, level 11 with zero stock). Does: refuse if any level of the variant has `on_hand > 0` (`validation`); else `DELETE` the variant; levels and their movements cascade; line items get `variant_id NULL`. Out: `{"lines_detached","levels_deleted","movements_deleted"}` (counted before deleting). State: as described. Note: deleting movements of a level breaks nothing because the level is gone too.

**commerce.38 savepoint_receive_shipment**. In: rows `[{"sku":"TEE-M","warehouse":"EWR","qty":10},{"sku":"NOPE","warehouse":"EWR","qty":5},{"sku":"MUG-1","warehouse":"LAX","qty":0},{"sku":"MUG-1","warehouse":"LAX","qty":3},{"sku":"SOCKS-1","warehouse":"ZZZ","qty":1}]`. Does: one transaction; each row in a savepoint: find variant and warehouse (`not_found` if either is missing), insert the `receive` movement (qty 0 violates `CHECK (delta <> 0)` → `check_violation`, raised by the database), `on_hand += qty`. Out: `{"applied","errors":[{"index","error"}]}`. State: applied rows. Cov: C.savepoint.d1.

**commerce.39 zero_total_order**. In: PLACE, customer 5, key `free-1`, line STICKER-1 × 3, discount none, shipping 0.00. Out: commerce.18 shape. All amounts are zero; none may print as `-0.00`. Cov: S.dec.precision.

**commerce.40 money_overflow**. In: two PLACE calls in sequence: key `yacht-1` with YACHT-1 × 1, then key `yacht-2` with YACHT-1 × 2, tax 0, shipping 0. Out: `[<commerce.18 shape>, {"error":"out_of_range"}]`. The second line total 19999999999.98 exceeds `decimal(12,2)`. Note: SQLite has no numeric range, so the outcome there depends on client-side checks (**unverified** for ActiveRecord). Compared per dialect; a difference is logged as a divergence. Cov: S.dec.precision.

**commerce.41 rounding_half_away**. In: PLACE, guest, key `candy-1`, line CANDY-1 × 1 (0.05) with tax_rate `0.500000`. Out: `{"tax_amount"}` of the line. The product 0.025 is an exact tie, so the step distinguishes half-away-from-zero from banker's rounding. Cov: S.dec.precision rounding mode.

**commerce.42 ledger_running_balance**. In: level 5. Does: the level's movements with window sums `SUM(CASE WHEN reason IN ('receive','ship','adjust','return') THEN delta ELSE 0 END) OVER (ORDER BY created_at, id)` and the same for reserve/release. Out: `[{"id","reason","delta","on_hand_after","reserved_after"}]`. Order: total, `created_at`, `id`. Cov: window functions.

**commerce.43 abandoned_order_cleanup**. In: older than `NOW − 7 days`, batch 200. Does: loop: select up to 200 ids of `pending` orders placed before the cutoff with no succeeded payment, ordered by id; stop if none; for each batch, one transaction running the commerce.28 cancellation for each order (void payments are not inserted when there is no succeeded authorization). Out: `{"batches","cancelled"}`. State: orders, movements, levels, customers. Cov: batches of transactions.

**commerce.44 customer_export_stream**. In: batch 1000. Does: stream all customers in id-keyset batches. Out: `{"rows","sha256"}` over `"<id>,<email>,<total_spent>\n"` lines (total_spent formatted per CONVENTIONS section 3). Cov: S.rows.large_1e5, S.uni.normalization, S.uni.astral, S.uni.bidi_invisible.

**commerce.45 counter_audit_recompute**. In: none. Does: first count customers whose stored `orders_count` or `total_spent` differ from the inv10 definitions (one SELECT with correlated subqueries); then one UPDATE setting both columns for all customers from correlated subqueries; then count again. Out: `{"mismatched_before","updated","mismatched_after"}` (`updated` is a separate `COUNT(*)` of customers, because MySQL reports changed rather than matched rows unless `CLIENT_FOUND_ROWS` is set). Cov: correlated subquery update.

## 7. Coverage summary

- **S:** S.rows.empty (5.4), S.rows.single (CANDY-1), S.null.heavy (04, 13), S.sort.ties (08, 16), S.uni.normalization, S.uni.astral, S.uni.bidi_invisible (44), S.str.empty_ws, S.str.quoting, S.str.like_meta (05), S.int.bounds, S.int.overflow (shape rows, 40), S.dec.precision (03, 09, 18, 34, 39, 40, 41), S.time.dst, S.time.precision (06), S.json.null, S.json.structure (shape rows; compared through the table dumps of writing steps 34 and 36), S.in.empty, S.in.single, S.in.over_bind_limit (14), S.key.composite2, S.key.string (order_discounts composite; sku string key: 35), S.rows.large_1e5 (16, 44). Not covered: S.float.special, S.blob.edge, S.ident.reserved, S.tree.self_ref_50, S.wide.120cols.
- **C:** C.pool, C.tx (18-45), C.savepoint.d1 (38), C.conc.2 (23, 31, 33), C.conc.8 (22), C.conc.32 (21).
- **E:** E.none, E.deadlock (31), E.lock_timeout (33), E.race.unique (22), E.sqlite.busy (21); domain `out_of_stock` (20, 21), `stale` (25), `validation` (26, 29, 32), `unique_violation` (17), `check_violation` and `not_found` (38), `out_of_range` (40).

## 8. Dialect flags and open questions

- **[sqlite-decimal]** everywhere. Sums and `ROUND` on SQLite are binary floating point. Outputs formatted to scale hide most differences, but steps 34 and 40 are compared per dialect only.
- **MySQL PAD SPACE.** In MySQL 8, `utf8mb4_0900_bin` is a PAD SPACE collation, so `'#1001 ' = '#1001'` is true; `utf8mb4_0900_bin` is NO PAD. The schema must use `utf8mb4_0900_bin` for `orders.number` for commerce.05 to behave like Postgres and SQLite. Open: whether the Loco migration DSL can declare a column collation; if not, commerce.05 is a known MySQL divergence. (Collation facts **unverified** against a live server.)
- `FOR UPDATE NOWAIT` exists on Postgres and MySQL 8; SQLite has no row locks (steps 31, 33 not applicable; 32 uses `BEGIN IMMEDIATE`).
- Upsert syntax differs per dialect (35); MySQL's affected-row count for upserts (1 insert, 2 update, 0 unchanged) is why the step counts with a pre-select.
- Circular FK `customers.default_address_id` ↔ `addresses.customer_id` needs the migration to add one FK after both tables exist; `gen.rs` inserts customers with NULL default, then addresses, then updates customers.
- `IMP-` legacy orders are excluded from inv07 and inv13 by number pattern: a real-world exemption the ORM side must not "fix".
