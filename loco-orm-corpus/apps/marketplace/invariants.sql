-- @id marketplace.inv01
-- @dialects all
-- @desc an order total never exceeds its unit price times quantity
SELECT id FROM orders WHERE total > unit_price * qty + 0.005;

-- @id marketplace.inv02
-- @dialects all
-- @desc a listing price is never negative
SELECT id FROM listings WHERE price < 0;
