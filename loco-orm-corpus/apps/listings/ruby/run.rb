# Listings, ActiveRecord side (KPI16). `ruby run.rb <sqlite-path|pg-url> [R01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 4, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

class Agent < ActiveRecord::Base; end
class Listing < ActiveRecord::Base; end
class PriceChange < ActiveRecord::Base
  self.table_name = "price_history"
end
class SavedSearch < ActiveRecord::Base
  self.table_name = "saved_searches"
end
class Availability < ActiveRecord::Base
  self.table_name = "availabilities"
end
class ListingGeo < ActiveRecord::Base
  self.table_name = "listing_geo"
  self.primary_key = "listing_id"
end

def ts(t)
  t&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

def doc_out(v)
  v.is_a?(String) ? JSON.parse(v) : v
end

def n_a
  { n_a: "sqlite" }
end

def tm(s)
  Time.parse(s).utc
end

def span(a, b)
  tm(a)...tm(b)
end

STEPS = {}

STEPS["R01"] = lambda do
  Listing.where(status: "active").group(:city).order(:city)
         .pluck(:city, Arel.sql("count(*)"), Arel.sql("CAST(sum(price_cents) AS BIGINT)"),
                Arel.sql("min(price_cents)"), Arel.sql("max(price_cents)"))
         .map { |c, n, s, lo, hi| { city: c, n: n, total: s, min: lo, max: hi } }
end

STEPS["R02"] = lambda do
  scope = Listing.where(status: "active", city: "Lisbon").where("beds >= 1 AND price_cents <= 50000000")
  {
    total: scope.count,
    page: scope.order(:price_cents, :id).limit(2).offset(1).pluck(:id, :title, :price_cents),
  }
end

STEPS["R03"] = lambda do
  Listing.where(lat: 38.69..38.72, lon: -9.21..-9.12, status: "active").order(:id).pluck(:id)
end

def reprice(id, price)
  Listing.transaction do
    l = Listing.find(id)
    next false unless l.status == "active"

    l.update!(price_cents: price)
    PriceChange.create!(listing_id: id, price_cents: price, changed_at: NOW)
    true
  end
end

STEPS["R04"] = lambda do
  ok = reprice(5, 59_000_000)
  sold = reprice(6, 140_000_000)
  {
    ok: ok,
    sold: sold ? "repriced" : "conflict",
    price: Listing.find(5).price_cents,
    history: PriceChange.where(listing_id: 5).order(:id).pluck(:id, :price_cents),
  }
end

STEPS["R05"] = lambda do
  rows = PriceChange.order(:listing_id, :changed_at, :id)
                    .pluck(:listing_id, :price_cents,
                           Arel.sql("lag(price_cents) over (partition by listing_id order by changed_at, id)"))
  rows.select { |_, price, prev| prev && prev > price }.map { |l, price, prev| [l, prev, price] }
end

STEPS["R06"] = lambda do
  make = lambda do |name|
    SavedSearch.create!(owner: "ines", name: name, created_at: NOW,
                        criteria: { "city" => "Lisbon", "min_beds" => 2, "tags" => ["terrace"] })
  end
  first = make.call("lisbon-big").id
  dup = begin
    make.call("lisbon-big")
    "created"
  rescue ActiveRecord::RecordNotUnique
    { error: "unique_violation" }
  end
  {
    first: first,
    dup: dup,
    mine: SavedSearch.where(owner: "ines").order(:id).map { |s| [s.id, s.name, doc_out(s.criteria)] },
  }
end

STEPS["R07"] = lambda do
  SavedSearch.order(:id).map do |s|
    c = doc_out(s.criteria)
    scope = Listing.where(status: "active")
    scope = scope.where(city: c["city"]) if c["city"]
    scope = scope.where(kind: c["kind"]) if c["kind"]
    scope = scope.where("price_cents <= ?", c["max_price"]) if c["max_price"]
    scope = scope.where("beds >= ?", c["min_beds"]) if c["min_beds"]
    { search: s.name, listings: scope.order(:id).pluck(:id) }
  end
end

STEPS["R08"] = lambda do
  text = IS_PG ? "criteria ->> 'city'" : "json_extract(criteria, '$.city')"
  num = if IS_PG
          "(CASE WHEN jsonb_typeof(criteria -> 'max_price') = 'number' THEN (criteria ->> 'max_price')::float8 END)"
        else
          "json_extract(criteria, '$.max_price')"
        end
  {
    barcelona: SavedSearch.where("#{text} = ?", "Barcelona").order(:id).pluck(:id),
    cheap: SavedSearch.where("#{num} <= ?", 30_000_000.0).order(:id).pluck(:id),
    contains: if IS_PG
                SavedSearch.where("criteria @> ?::jsonb", { city: "Porto", tags: ["lift"] }.to_json).order(:id).pluck(:id)
              else
                { error: "unsupported" }
              end,
  }
end

def avail_rows
  Availability.order(:id).map { |a| [a.id, a.listing_id, a.kind, ts(a.period.begin), ts(a.period.end)] }
end

STEPS["R09"] = lambda do
  next n_a unless IS_PG

  [
    [1, "booked", "2026-05-01T00:00:00Z", "2026-05-10T00:00:00Z"],
    [1, "booked", "2026-05-10T00:00:00Z", "2026-05-20T00:00:00Z"],
    [2, "blocked", "2026-05-05T00:00:00Z", "2026-05-15T00:00:00Z"],
    [3, "booked", "2026-06-01T00:00:00Z", "2026-06-08T00:00:00Z"],
  ].each { |l, k, a, b| Availability.create!(listing_id: l, kind: k, period: span(a, b)) }
  avail_rows
end

def range_sql(a, b)
  Availability.sanitize_sql(["tstzrange(?::timestamptz, ?::timestamptz)", a, b])
end

STEPS["R10"] = lambda do
  next n_a unless IS_PG

  want = range_sql("2026-05-08T00:00:00Z", "2026-05-12T00:00:00Z")
  clash = Availability.where("period && #{want}").order(:id).pluck(:id, :listing_id)
  busy = clash.map(&:last)
  free = Listing.where(city: "Lisbon", status: "active").where.not(id: busy).order(:id).pluck(:id)
  { clashes: clash, free: free }
end

STEPS["R11"] = lambda do
  next n_a unless IS_PG

  attempt = lambda do |l, a, b|
    Availability.create!(listing_id: l, kind: "booked", period: span(a, b)).id
  rescue ActiveRecord::ExclusionViolation
    { error: "conflict" }
  end
  {
    clash: attempt.call(1, "2026-05-08T00:00:00Z", "2026-05-12T00:00:00Z"),
    adjacent: attempt.call(1, "2026-05-20T00:00:00Z", "2026-05-25T00:00:00Z"),
    other_listing: attempt.call(4, "2026-05-08T00:00:00Z", "2026-05-12T00:00:00Z"),
    total: Availability.count,
  }
end

STEPS["R12"] = lambda do
  next n_a unless IS_PG

  pick = ->(sql) { Availability.where(sql).order(:id).pluck(:id) }
  {
    at_may_10: pick.call("period @> '2026-05-10T00:00:00Z'::timestamptz"),
    touching_may_20: pick.call("period -|- #{range_sql('2026-05-20T00:00:00Z', '2026-05-30T00:00:00Z')}"),
    inside_may: pick.call("period <@ #{range_sql('2026-05-01T00:00:00Z', '2026-06-01T00:00:00Z')}"),
    before_june: pick.call("period << #{range_sql('2026-06-01T00:00:00Z', '2026-07-01T00:00:00Z')}"),
  }
end

STEPS["R13"] = lambda do
  next n_a unless IS_PG

  conn = ListingGeo.connection
  Listing.order(:id).each do |l|
    conn.exec_query(
      "INSERT INTO listing_geo (listing_id, loc, area) VALUES ($1, point($2, $3), box(point($4, $5), point($6, $7)))",
      "geo", [l.id, l.lon, l.lat, l.lon + 0.02, l.lat + 0.02, l.lon - 0.02, l.lat - 0.02]
    )
  end
  viewport = "box(point(-9.10, 38.72), point(-9.25, 38.68))"
  pick = ->(sql) { ListingGeo.where(sql).order(:listing_id).pluck(:listing_id) }
  {
    area_has_point: pick.call("area @> point(-9.14, 38.70)"),
    loc_in_viewport: pick.call("loc <@ #{viewport}"),
    area_overlaps_viewport: pick.call("area && #{viewport}"),
    nearest3: ListingGeo.order(Arel.sql("loc <-> point(-9.14, 38.71), listing_id")).limit(3).pluck(:listing_id),
  }
end

STEPS["R14"] = lambda do
  {
    listings: Listing.group(:status).order(:status).pluck(:status, Arel.sql("count(*)")),
    history: PriceChange.count,
    searches: SavedSearch.count,
    availabilities: IS_PG ? Availability.count : n_a,
    geo: IS_PG ? ListingGeo.count : n_a,
  }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
