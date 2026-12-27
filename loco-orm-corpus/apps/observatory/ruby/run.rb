# Observatory, ActiveRecord side. `ruby run.rb <sqlite-path|pg-url> [O01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "bigdecimal"
require "json"
require "time"

NOW = Time.utc(2026, 6, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

class Station < ActiveRecord::Base; end
class Sample < ActiveRecord::Base; end
class Bucket < ActiveRecord::Base
  self.table_name = "windows"
end
class StationTag < ActiveRecord::Base
  self.table_name = "station_tags"
  self.primary_key = "station_id"
end

def ts(t)
  t&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

def dec(d, scale = 3)
  d.nil? ? nil : format("%.#{scale}f", BigDecimal(d.to_s).round(scale, BigDecimal::ROUND_HALF_UP))
end

def n_a
  { n_a: "sqlite" }
end

def hours_ago(h)
  NOW - h * 3600
end

def iso(t)
  t.utc.iso8601(6)
end

def bound_num(v)
  return (v.positive? ? "infinity" : "-infinity") if v.respond_to?(:infinite?) && v.infinite?

  BigDecimal(v.to_s).to_i.to_s
end

def win_json(w)
  return { id: w.id, label: w.label, empty: true } if w.span.nil?

  { id: w.id, label: w.label, from: ts(w.span.begin), to: ts(w.span.end),
    band: [bound_num(w.band.begin), bound_num(w.band.end)] }
end

def hstore_out(h)
  h.to_h
end

STEPS = {}

STEPS["O01"] = lambda do
  24.times do |n|
    Sample.create!(station_id: 4, metric: "ph", value: BigDecimal("7.000") + BigDecimal(n) * BigDecimal("0.011"),
                   taken_at: hours_ago(n), meta: { "q" => 1 + n % 3, "seq" => n })
  end
  scope = Sample.where(station_id: 4)
  { rows: scope.count, sum: dec(scope.sum(:value)), min: dec(scope.minimum(:value)), max: dec(scope.maximum(:value)) }
end

STEPS["O02"] = lambda do
  Sample.where(station_id: 1, metric: "pm25").order(:taken_at).limit(6)
        .pluck(:taken_at, :value, Arel.sql("lag(value) OVER (ORDER BY taken_at)"))
        .map { |at, v, prev| { at: ts(at), value: dec(v), delta: prev.nil? ? nil : dec(BigDecimal(v.to_s) - BigDecimal(prev.to_s)) } }
end

STEPS["O03"] = lambda do
  next n_a unless IS_PG

  # AR's range type casts "empty" to nil and a numrange bound to BigDecimal ("[0.0,12.0)"), so it
  # cannot write an empty range or a bare-integer band: these rows go in as SQL.
  bands = ["'[0,12)'", "'[12,35)'", "'[35,infinity)'"]
  8.times do |i|
    Bucket.connection.execute(
      "INSERT INTO windows (station_id, label, span, band) VALUES (1, 'w#{i}', " \
      "tstzrange('#{iso(hours_ago(48 - 6 * i))}', '#{iso(hours_ago(42 - 6 * i))}', '[)'), #{bands[i % 3]}::numrange)"
    )
  end
  Bucket.connection.execute("INSERT INTO windows (station_id, label, span, band) VALUES (1, 'void', 'empty', 'empty')")
  Bucket.order(:id).map { |w| win_json(w) }
end

STEPS["O04"] = lambda do
  next n_a unless IS_PG

  Bucket.where.not(label: "void").order(:id).map do |w|
    scope = Sample.where(station_id: w.station_id).where("taken_at >= ? AND taken_at < ?", w.span.begin, w.span.end)
    total = scope.sum(:value)
    n = scope.count
    w.update!(n: n, total: n.zero? ? nil : total)
    { label: w.label, n: w.n, total: dec(w.total) }
  end
end

STEPS["O05"] = lambda do
  next n_a unless IS_PG

  win = "PARTITION BY station_id ORDER BY lower(span)"
  Bucket.where.not(n: nil).order(Arel.sql("lower(span)"))
        .pluck(:label, :n, Arel.sql("sum(n) OVER (#{win})"), Arel.sql("lag(n) OVER (#{win})"),
               Arel.sql("rank() OVER (ORDER BY total DESC)"))
        .map { |l, n, run, prev, rk| { label: l, n: n, running: run, prev: prev, rank: rk } }
end

STEPS["O06"] = lambda do
  next n_a unless IS_PG

  rng = ->(a, b) { "tstzrange('#{iso(hours_ago(a))}', '#{iso(hours_ago(b))}', '[)')" }
  pick = ->(sql) { Bucket.where(sql).order(:id).pluck(:id) }
  {
    at_17h: pick.call("span @> '#{iso(hours_ago(17))}'::timestamptz"),
    overlap_20_10: pick.call("span && #{rng.call(20, 10)}"),
    touch_36_30: pick.call("span -|- #{rng.call(36, 30)}"),
    inside_30_0: pick.call("span <@ #{rng.call(30, 0)}"),
    left_of_30: pick.call("span << #{rng.call(30, 0)}"),
    empty: pick.call("isempty(span)"),
  }
end

STEPS["O07"] = lambda do
  next n_a unless IS_PG

  pick = ->(n) { Bucket.where("band @> ?::numeric", n).order(:id).pluck(:id) }
  { has_5: pick.call(5), has_12: pick.call(12), has_40: pick.call(40), has_huge: pick.call(1_000_000_000) }
end

STEPS["O08"] = lambda do
  next n_a unless IS_PG

  [
    [1, { "zone" => "north", "indoor" => "no" }, { "tier" => "gold", "mast" => 40 }, [1.0, 2.0]],
    [2, { "zone" => "north", "note" => nil }, { "tier" => "silver", "mast" => 25 }, [4.0, 6.0]],
    [3, { "zone" => "south", "indoor" => "yes" }, { "tier" => "gold", "mast" => 12 }, [9.0, 1.0]],
  ].each do |id, labels, attrs, loc|
    StationTag.create!(station_id: id, labels: labels, attrs: attrs, loc: loc)
  end
  StationTag.order(:station_id).map do |t|
    { station: t.station_id, labels: hstore_out(t.labels), attrs: t.attrs, loc: [t.loc.x, t.loc.y] }
  end
end

STEPS["O09"] = lambda do
  next n_a unless IS_PG

  pick = ->(sql) { StationTag.where(sql).order(:station_id).pluck(:station_id) }
  out = {
    has_indoor: pick.call("exist(labels, 'indoor')"),
    north: pick.call("labels -> 'zone' = 'north'"),
    contains_north: pick.call("labels @> 'zone=>north'::hstore"),
    any_key: pick.call("exists_any(labels, ARRAY['note', 'missing'])"),
    all_keys: pick.call("exists_all(labels, ARRAY['zone', 'indoor'])"),
  }
  t = StationTag.find(2)
  t.update!(labels: t.labels.merge("zone" => "ridge", "checked" => "2026-06-01").except("note"))
  out.merge(edited: hstore_out(StationTag.find(2).labels))
end

STEPS["O10"] = lambda do
  next n_a unless IS_PG

  pick = ->(sql) { StationTag.where(sql).order(:station_id).pluck(:station_id) }
  {
    gold: pick.call(%(attrs @> '{"tier": "gold"}'::jsonb)),
    silver_tall: pick.call(%(attrs @> '{"tier": "silver", "mast": 25}'::jsonb)),
    tiers: StationTag.order(:station_id).pluck(:station_id, Arel.sql("attrs ->> 'tier'")),
  }
end

STEPS["O11"] = lambda do
  next n_a unless IS_PG

  {
    nearest2: StationTag.order(Arel.sql("loc <-> point(5, 5), station_id")).limit(2).pluck(:station_id),
    in_box: StationTag.where("loc <@ box(point(5, 7), point(0, 0))").order(:station_id).pluck(:station_id),
  }
end

STEPS["O12"] = lambda do
  next n_a unless IS_PG

  idx = Sample.connection.indexes("samples").find { |i| i.columns == ["taken_at"] }
  scan = Sample.where("taken_at >= ? AND taken_at < ?", hours_ago(30), hours_ago(6))
               .group(:station_id).order(:station_id).pluck(:station_id, Arel.sql("count(*)"), Arel.sql("sum(value)"))
  { index: idx&.using&.to_s, scan: scan.map { |s, n, v| { station: s, n: n, sum: dec(v) } } }
end

STEPS["O13"] = lambda do
  {
    stations: Station.group(:kind).order(:kind).pluck(:kind, Arel.sql("count(*)")),
    samples: Sample.count,
    windows: IS_PG ? Bucket.count : n_a,
    tags: IS_PG ? StationTag.count : n_a,
  }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
