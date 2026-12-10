# Fleet, ActiveRecord side. `ruby run.rb <sqlite-path|pg-url> [F01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
# ActiveRecord has no multirange, custom-range or array-operator support, so those steps (F05-F11)
# use SQL through the connection; everything else is plain ActiveRecord.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

class Customer < ActiveRecord::Base; end
class Vehicle < ActiveRecord::Base; end
class Reservation < ActiveRecord::Base; end
class Booking < ActiveRecord::Base; end

def ts(t)
  t&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

def n_a
  { n_a: "sqlite" }
end

def tm(s)
  Time.parse(s).utc
end

# SQLite stores timestamps as text with six fractional digits; ActiveRecord quotes a Time in a raw
# `where` without them, which would compare "...09:00:00.000000" against "...09:00:00" as strings.
def bind_time(t)
  IS_PG ? t : t.strftime("%Y-%m-%d %H:%M:%S.%6N")
end

def conn
  ActiveRecord::Base.connection
end

# Run SQL with `?` placeholders; every value comes back cast.
def q(sql, *binds)
  conn.select_all(ActiveRecord::Base.sanitize_sql_array([sql, *binds])).cast_values
end

def exec(sql, *binds)
  conn.execute(ActiveRecord::Base.sanitize_sql_array([sql, *binds]))
end

def lit(parts)
  "{" + parts.map { |a, b| "[#{a},#{b})" }.join(",") + "}"
end

STEPS = {}

STEPS["F01"] = lambda do
  Vehicle.where(status: "active").group(:category).order(:category)
         .pluck(:category, Arel.sql("count(*)"), Arel.sql("CAST(sum(seats) AS BIGINT)"),
                Arel.sql("min(daily_cents)"), Arel.sql("max(daily_cents)"))
         .map { |c, n, s, lo, hi| { category: c, n: n, seats: s, min: lo, max: hi } }
end

STEPS["F02"] = lambda do
  text = IS_PG ? "specs ->> 'fuel'" : "json_extract(specs, '$.fuel')"
  num = if IS_PG
          "(CASE WHEN jsonb_typeof(specs -> 'range_km') = 'number' THEN (specs ->> 'range_km')::float8 END)"
        else
          "json_extract(specs, '$.range_km')"
        end
  {
    long_range: Vehicle.where("#{num} >= ?", 700.0).order(:id).pluck(:id),
    electric: Vehicle.where("#{text} = ?", "electric").order(:id).pluck(:id),
    towbar: if IS_PG
              Vehicle.where("specs @> ?::jsonb", { features: ["towbar"] }.to_json).order(:id).pluck(:id)
            else
              { error: "unsupported" }
            end,
  }
end

def reserve(vehicle, customer, from, to)
  from = tm(from)
  to = tm(to)
  Reservation.transaction do
    v = Vehicle.find(vehicle)
    c = Customer.find(customer)
    next { error: "conflict" } unless v.status == "active"

    clashes = Reservation.where(vehicle_id: v.id).where.not(status: "cancelled")
                         .where("starts_at < ? AND ends_at > ?", bind_time(to), bind_time(from)).count
    next { error: "conflict" } if clashes.positive?

    days = ((to - from) / 86_400).to_i
    total = v.daily_cents * days
    total = total * 90 / 100 if c.tier == "gold"
    Reservation.create!(vehicle_id: v.id, customer_id: c.id, starts_at: from, ends_at: to,
                        status: "confirmed", total_cents: total)
    { booked: true, total: total }
  end
end

STEPS["F03"] = lambda do
  {
    clash: reserve(1, 2, "2026-04-12T09:00:00Z", "2026-04-15T09:00:00Z"),
    between: reserve(1, 3, "2026-04-13T09:00:00Z", "2026-04-20T09:00:00Z"),
    serviced: reserve(6, 1, "2026-04-02T09:00:00Z", "2026-04-04T09:00:00Z"),
    cancelled_overlap: reserve(7, 4, "2026-04-05T12:00:00Z", "2026-04-08T12:00:00Z"),
    gold: reserve(3, 1, "2026-04-02T09:00:00Z", "2026-04-04T09:00:00Z"),
  }
end

STEPS["F04"] = lambda do
  Reservation.where.not(status: "cancelled").group(:customer_id).order(:customer_id)
             .pluck(:customer_id, Arel.sql("count(*)"), Arel.sql("CAST(sum(total_cents) AS BIGINT)"))
end

def window_rows
  q("SELECT vehicle_id, lower(r), upper(r) FROM vehicle_windows, unnest(open) r ORDER BY vehicle_id, lower(r)")
    .group_by(&:first).map { |v, rs| [v, rs.map { |_, a, b| [ts(a), ts(b)] }] }
end

STEPS["F05"] = lambda do
  next n_a unless IS_PG

  split = lit([["2026-05-01T00:00:00Z", "2026-05-15T00:00:00Z"], ["2026-05-20T00:00:00Z", "2026-06-01T00:00:00Z"]])
  merging = lit([["2026-05-01T00:00:00Z", "2026-05-10T00:00:00Z"], ["2026-05-05T00:00:00Z", "2026-05-20T00:00:00Z"],
                 ["2026-05-20T00:00:00Z", "2026-06-01T00:00:00Z"]])
  [1, 2, 3, 4, 5, 7, 8, 10].each do |v|
    exec("INSERT INTO vehicle_windows (vehicle_id, open) VALUES (?, ?::tstzmultirange)", v, v.odd? ? split : merging)
  end
  window_rows
end

def windows_where(cond, *binds)
  q("SELECT vehicle_id FROM vehicle_windows WHERE #{cond} ORDER BY vehicle_id", *binds).flatten
end

def stay(a, b)
  "tstzrange('#{a}','#{b}','[)')"
end

STEPS["F06"] = lambda do
  next n_a unless IS_PG

  touching = lit([["2026-05-15T00:00:00Z", "2026-05-16T00:00:00Z"], ["2026-05-31T00:00:00Z", "2026-06-02T00:00:00Z"]])
  {
    whole_stay: windows_where("open @> #{stay('2026-05-10T00:00:00Z', '2026-05-14T00:00:00Z')}"),
    across_gap: windows_where("open @> #{stay('2026-05-14T00:00:00Z', '2026-05-21T00:00:00Z')}"),
    at_instant: windows_where("open @> ?::timestamptz", "2026-05-17T12:00:00Z"),
    touching: windows_where("open && '#{touching}'::tstzmultirange"),
  }
end

STEPS["F07"] = lambda do
  next n_a unless IS_PG

  blocks = lit([["2026-05-03T00:00:00Z", "2026-05-05T00:00:00Z"], ["2026-05-12T00:00:00Z", "2026-05-22T00:00:00Z"]])
  q("SELECT vehicle_id, (SELECT count(*) FROM unnest(open))::int, lower(open), upper(open) " \
    "FROM vehicle_windows ORDER BY vehicle_id").map do |v, n, lo, hi|
    left = q("SELECT lower(r), upper(r) FROM unnest((SELECT open FROM vehicle_windows WHERE vehicle_id = ?) - " \
             "'#{blocks}'::tstzmultirange) r ORDER BY lower(r)", v).map { |a, b| [ts(a), ts(b)] }
    { vehicle: v, left: left, pieces: n, from: ts(lo), to: ts(hi) }
  end
end

def book(v, c, a, b)
  Booking.create!(vehicle_id: v, customer_id: c, period: tm(a)...tm(b))
  "booked"
rescue ActiveRecord::ExclusionViolation => e
  { error: "conflict", constraint: e.cause.result.error_field(PG::Result::PG_DIAG_CONSTRAINT_NAME) }
end

STEPS["F08"] = lambda do
  next n_a unless IS_PG

  results = [
    book(1, 1, "2026-05-01T00:00:00Z", "2026-05-05T00:00:00Z"),
    book(1, 2, "2026-05-05T00:00:00Z", "2026-05-10T00:00:00Z"),
    book(1, 3, "2026-05-04T00:00:00Z", "2026-05-06T00:00:00Z"),
    book(3, 3, "2026-05-02T00:00:00Z", "2026-05-04T00:00:00Z"),
    book(5, 4, "2026-05-12T00:00:00Z", "2026-05-15T00:00:00Z"),
    book(5, 1, "2026-05-14T00:00:00Z", "2026-05-16T00:00:00Z"),
  ]
  stored = q("SELECT vehicle_id, customer_id, lower(period), upper(period) FROM bookings " \
             "ORDER BY vehicle_id, lower(period)").map { |v, c, a, b| [v, c, ts(a), ts(b)] }
  { results: results, stored: stored }
end

def bookings_where(cond, *binds)
  q("SELECT vehicle_id, customer_id FROM bookings WHERE #{cond} ORDER BY vehicle_id, customer_id", *binds)
end

STEPS["F09"] = lambda do
  next n_a unless IS_PG

  s = stay("2026-05-04T00:00:00Z", "2026-05-13T00:00:00Z")
  busy = q("SELECT DISTINCT vehicle_id FROM bookings WHERE period && #{s} ORDER BY vehicle_id").flatten
  open = windows_where("open @> #{s}")
  {
    overlap: bookings_where("period && #{s}"),
    at_may_5: bookings_where("period @> ?::timestamptz", "2026-05-05T00:00:00Z"),
    inside_may_1_10: bookings_where("period <@ #{stay('2026-05-01T00:00:00Z', '2026-05-10T00:00:00Z')}"),
    touching_may_10: bookings_where("period -|- #{stay('2026-05-10T00:00:00Z', '2026-05-11T00:00:00Z')}"),
    before_may_12: bookings_where("period << #{stay('2026-05-12T00:00:00Z', '2026-06-01T00:00:00Z')}"),
    free_for_stay: open - busy,
  }
end

PROFILES = [
  [1, %w[city bluetooth], ["[", 0, 60_000, ")"], { warranty: { years: 2 }, colour: "red" }],
  [2, %w[city cruise], ["[", 30_000, 90_000, ")"], { warranty: { years: 3 }, colour: "blue" }],
  [3, %w[city charger], ["[", 0, 40_000, "]"], { warranty: { years: 3 }, colour: "white" }],
  [4, %w[charger autopilot], ["[", 0, 80_000, ")"], { warranty: { years: 4 }, colour: "black" }],
  [5, %w[towbar cruise], ["[", 50_000, nil, ")"], { warranty: { years: 2 }, colour: "grey" }],
  [7, %w[towbar ramp], ["(", 20_000, 120_000, "]"], { warranty: { years: 1 }, colour: "white" }],
].freeze

def array_lit(tags)
  "{" + tags.join(",") + "}"
end

STEPS["F10"] = lambda do
  next n_a unless IS_PG

  PROFILES.each do |v, tags, (lo_b, lo, hi, hi_b), attrs|
    exec("INSERT INTO vehicle_profiles (vehicle_id, tags, km_band, attrs) " \
         "VALUES (?, ?::text[], floatrange(?::float8, ?::float8, ?), ?::jsonb)",
         v, array_lit(tags), lo, hi, "#{lo_b}#{hi_b}", attrs.to_json)
  end
  q("SELECT vehicle_id, tags, lower(km_band), upper(km_band), lower_inc(km_band), upper_inc(km_band), attrs " \
    "FROM vehicle_profiles ORDER BY vehicle_id").map do |v, tags, lo, hi, li, ui, attrs|
    { vehicle: v, tags: tags, band: [lo, hi], inc: [li, ui], attrs: attrs.is_a?(String) ? JSON.parse(attrs) : attrs }
  end
end

def profiles_where(cond, *binds)
  q("SELECT vehicle_id FROM vehicle_profiles WHERE #{cond} ORDER BY vehicle_id", *binds).flatten
end

STEPS["F11"] = lambda do
  next n_a unless IS_PG

  {
    has_both: profiles_where("tags::text[] @> ?::text[]", "{charger,city}"),
    has_any: profiles_where("tags::text[] && ?::text[]", "{towbar,autopilot}"),
    has_cruise: profiles_where("? = ANY(tags)", "cruise"),
    at_45000: profiles_where("km_band @> ?::float8", 45_000.0),
    at_20000: profiles_where("km_band @> ?::float8", 20_000.0),
    overlap_70k_95k: profiles_where("km_band && floatrange(70000::float8, 95000::float8, '[)')"),
    warranty_3: profiles_where("attrs @> ?::jsonb", { warranty: { years: 3 } }.to_json),
    white: profiles_where("attrs ->> 'colour' = ?", "white"),
  }
end

STEPS["F12"] = lambda do
  {
    reservations: Reservation.group(:status).order(:status).pluck(:status, Arel.sql("count(*)")),
    windows: IS_PG ? q("SELECT count(*) FROM vehicle_windows").flatten.first : n_a,
    bookings: IS_PG ? Booking.count : n_a,
    profiles: IS_PG ? q("SELECT count(*) FROM vehicle_profiles").flatten.first : n_a,
  }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
