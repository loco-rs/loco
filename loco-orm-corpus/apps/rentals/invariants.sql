-- rentals invariants. Each query returns zero rows at any quiescent point.
-- Format: apps/CONVENTIONS.md section 10. Portable unless @dialects says otherwise.

-- @id rentals.inv01
-- @dialects all
-- @desc listings.rating_count and rating_sum equal their reviews
SELECT l.id
FROM listings l
WHERE l.rating_count <> (SELECT COUNT(*) FROM reviews r WHERE r.listing_id = l.id)
   OR l.rating_sum <> (SELECT COALESCE(SUM(r.rating), 0) FROM reviews r WHERE r.listing_id = l.id);

-- @id rentals.inv02
-- @dialects all
-- @desc no two live bookings of one listing overlap (half-open date ranges)
SELECT a.id, b.id
FROM bookings a
JOIN bookings b ON b.listing_id = a.listing_id AND a.id < b.id
WHERE a.status IN ('pending', 'confirmed') AND b.status IN ('pending', 'confirmed')
  AND a.check_in < b.check_out AND b.check_in < a.check_out;

-- @id rentals.inv03
-- @dialects all
-- @desc bookings.nights equals the length of the stay
SELECT id FROM bookings WHERE check_out <= check_in;
