-- commerce invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10. Decimal equalities use a 0.005 tolerance on
-- SQLite (REAL storage) and are exact on Postgres and MySQL.

-- @id commerce.inv01
-- @dialects all
-- @desc 0 <= reserved <= on_hand
SELECT l.id FROM inventory_levels l
WHERE l.reserved < 0 OR l.reserved > l.on_hand OR l.on_hand < 0;

-- @id commerce.inv02
-- @dialects all
-- @desc on_hand and reserved equal the stock ledger sums
SELECT l.id
FROM inventory_levels l
LEFT JOIN (
  SELECT m.inventory_level_id AS lid,
         SUM(CASE WHEN m.reason IN ('receive', 'ship', 'adjust', 'return') THEN m.delta ELSE 0 END) AS oh,
         SUM(CASE WHEN m.reason IN ('reserve', 'release') THEN m.delta ELSE 0 END) AS rs
  FROM stock_movements m
  GROUP BY m.inventory_level_id
) s ON s.lid = l.id
WHERE l.on_hand <> COALESCE(s.oh, 0) OR l.reserved <> COALESCE(s.rs, 0);

-- @id commerce.inv03
-- @dialects postgres,mysql
-- @desc line_total = quantity * unit_price - discount_amount
SELECT li.id FROM line_items li
WHERE li.line_total <> li.quantity * li.unit_price - li.discount_amount;

-- @id commerce.inv03
-- @dialects sqlite
-- @desc line_total = quantity * unit_price - discount_amount (tolerance)
SELECT li.id FROM line_items li
WHERE ABS(li.line_total - (li.quantity * li.unit_price - li.discount_amount)) > 0.005;

-- @id commerce.inv04
-- @dialects postgres,mysql
-- @desc order subtotal, discount_total, tax_total equal the sums over lines
SELECT o.id
FROM orders o
LEFT JOIN (
  SELECT li.order_id AS oid,
         SUM(li.quantity * li.unit_price) AS sub,
         SUM(li.discount_amount) AS disc,
         SUM(li.tax_amount) AS tax
  FROM line_items li GROUP BY li.order_id
) s ON s.oid = o.id
WHERE o.subtotal <> COALESCE(s.sub, 0)
   OR o.discount_total <> COALESCE(s.disc, 0)
   OR o.tax_total <> COALESCE(s.tax, 0);

-- @id commerce.inv04
-- @dialects sqlite
-- @desc order subtotal, discount_total, tax_total equal the sums over lines (tolerance)
SELECT o.id
FROM orders o
LEFT JOIN (
  SELECT li.order_id AS oid,
         SUM(li.quantity * li.unit_price) AS sub,
         SUM(li.discount_amount) AS disc,
         SUM(li.tax_amount) AS tax
  FROM line_items li GROUP BY li.order_id
) s ON s.oid = o.id
WHERE ABS(o.subtotal - COALESCE(s.sub, 0)) > 0.005
   OR ABS(o.discount_total - COALESCE(s.disc, 0)) > 0.005
   OR ABS(o.tax_total - COALESCE(s.tax, 0)) > 0.005;

-- @id commerce.inv05
-- @dialects postgres,mysql
-- @desc total = subtotal - discount_total + shipping_total + tax_total
SELECT o.id FROM orders o
WHERE o.total <> o.subtotal - o.discount_total + o.shipping_total + o.tax_total;

-- @id commerce.inv05
-- @dialects sqlite
-- @desc total = subtotal - discount_total + shipping_total + tax_total (tolerance)
SELECT o.id FROM orders o
WHERE ABS(o.total - (o.subtotal - o.discount_total + o.shipping_total + o.tax_total)) > 0.005;

-- @id commerce.inv06
-- @dialects postgres,mysql
-- @desc refunded_total = succeeded refunds <= succeeded captures
SELECT o.id
FROM orders o
WHERE o.refunded_total <> (
        SELECT COALESCE(SUM(p.amount), 0) FROM payments p
        WHERE p.order_id = o.id AND p.kind = 'refund' AND p.status = 'succeeded')
   OR o.refunded_total > (
        SELECT COALESCE(SUM(p.amount), 0) FROM payments p
        WHERE p.order_id = o.id AND p.kind = 'capture' AND p.status = 'succeeded');

-- @id commerce.inv06
-- @dialects sqlite
-- @desc refunded_total = succeeded refunds <= succeeded captures (tolerance)
SELECT o.id
FROM orders o
WHERE ABS(o.refunded_total - (
        SELECT COALESCE(SUM(p.amount), 0) FROM payments p
        WHERE p.order_id = o.id AND p.kind = 'refund' AND p.status = 'succeeded')) > 0.005
   OR o.refunded_total - (
        SELECT COALESCE(SUM(p.amount), 0) FROM payments p
        WHERE p.order_id = o.id AND p.kind = 'capture' AND p.status = 'succeeded') > 0.005;

-- @id commerce.inv07
-- @dialects postgres,mysql
-- @desc captured statuses have captures summing to total; pending/cancelled have none
SELECT o.id
FROM orders o
WHERE o.number NOT LIKE 'IMP-%'
  AND (
    (o.status IN ('paid', 'fulfilled', 'refunded', 'partially_refunded')
     AND o.total <> (SELECT COALESCE(SUM(p.amount), 0) FROM payments p
                     WHERE p.order_id = o.id AND p.kind = 'capture' AND p.status = 'succeeded'))
    OR
    (o.status IN ('pending', 'cancelled')
     AND EXISTS (SELECT 1 FROM payments p
                 WHERE p.order_id = o.id AND p.kind = 'capture' AND p.status = 'succeeded'))
  );

-- @id commerce.inv07
-- @dialects sqlite
-- @desc captured statuses have captures summing to total; pending/cancelled have none (tolerance)
SELECT o.id
FROM orders o
WHERE o.number NOT LIKE 'IMP-%'
  AND (
    (o.status IN ('paid', 'fulfilled', 'refunded', 'partially_refunded')
     AND ABS(o.total - (SELECT COALESCE(SUM(p.amount), 0) FROM payments p
                        WHERE p.order_id = o.id AND p.kind = 'capture' AND p.status = 'succeeded')) > 0.005)
    OR
    (o.status IN ('pending', 'cancelled')
     AND EXISTS (SELECT 1 FROM payments p
                 WHERE p.order_id = o.id AND p.kind = 'capture' AND p.status = 'succeeded'))
  );

-- @id commerce.inv08
-- @dialects all
-- @desc refunded <=> refunded_total = total > 0; partially_refunded <=> 0 < refunded_total < total
-- On SQLite the equality is affected by REAL storage; anchors and gen.rs use
-- values exactly representable at scale 2 after rounding, so it holds there too.
SELECT o.id
FROM orders o
WHERE (o.status = 'refunded' AND NOT (o.refunded_total = o.total AND o.total > 0))
   OR (o.status <> 'refunded' AND o.refunded_total = o.total AND o.total > 0)
   OR (o.status = 'partially_refunded' AND NOT (o.refunded_total > 0 AND o.refunded_total < o.total))
   OR (o.status NOT IN ('partially_refunded', 'refunded') AND o.refunded_total > 0);

-- @id commerce.inv09
-- @dialects all
-- @desc discount times_used equals its order_discounts rows
SELECT d.id
FROM discount_codes d
WHERE d.times_used <> (SELECT COUNT(*) FROM order_discounts od WHERE od.discount_code_id = d.id);

-- @id commerce.inv10
-- @dialects postgres,mysql
-- @desc customer orders_count and total_spent match their orders
SELECT c.id
FROM customers c
WHERE c.orders_count <> (SELECT COUNT(*) FROM orders o
                         WHERE o.customer_id = c.id AND o.status <> 'cancelled')
   OR c.total_spent <> (SELECT COALESCE(SUM(o.total - o.refunded_total), 0) FROM orders o
                        WHERE o.customer_id = c.id
                          AND o.status IN ('paid', 'fulfilled', 'partially_refunded', 'refunded'));

-- @id commerce.inv10
-- @dialects sqlite
-- @desc customer orders_count and total_spent match their orders (tolerance)
SELECT c.id
FROM customers c
WHERE c.orders_count <> (SELECT COUNT(*) FROM orders o
                         WHERE o.customer_id = c.id AND o.status <> 'cancelled')
   OR ABS(c.total_spent - (SELECT COALESCE(SUM(o.total - o.refunded_total), 0) FROM orders o
                           WHERE o.customer_id = c.id
                             AND o.status IN ('paid', 'fulfilled', 'partially_refunded', 'refunded'))) > 0.005;

-- @id commerce.inv11
-- @dialects all
-- @desc cancelled_at is set exactly for cancelled orders
SELECT o.id FROM orders o
WHERE (o.cancelled_at IS NULL AND o.status = 'cancelled')
   OR (o.cancelled_at IS NOT NULL AND o.status <> 'cancelled');

-- @id commerce.inv12
-- @dialects all
-- @desc a customer's default address belongs to that customer
SELECT c.id
FROM customers c
JOIN addresses a ON a.id = c.default_address_id
WHERE a.customer_id IS NULL OR a.customer_id <> c.id;

-- @id commerce.inv13
-- @dialects postgres,sqlite
-- @desc placed_at NULL only for IMP- orders; other numbers are '#' || (1000 + id)
SELECT o.id FROM orders o
WHERE (o.placed_at IS NULL AND o.number NOT LIKE 'IMP-%')
   OR (o.number NOT LIKE 'IMP-%' AND o.number <> '#' || CAST(1000 + o.id AS VARCHAR(20)));

-- @id commerce.inv13
-- @dialects mysql
-- @desc placed_at NULL only for IMP- orders; other numbers are CONCAT('#', 1000 + id)
SELECT o.id FROM orders o
WHERE (o.placed_at IS NULL AND o.number NOT LIKE 'IMP-%')
   OR (o.number NOT LIKE 'IMP-%' AND o.number <> CONCAT('#', 1000 + o.id));

-- @id commerce.inv14
-- @dialects all
-- @desc a payment's parent belongs to the same order
SELECT p.id
FROM payments p
JOIN payments parent ON parent.id = p.parent_payment_id
WHERE parent.order_id <> p.order_id;
