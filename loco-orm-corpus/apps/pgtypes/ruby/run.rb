# pgtypes, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

class Device < ActiveRecord::Base; end
class Entry < ActiveRecord::Base; end
class Stay < ActiveRecord::Base; end
class Timing < ActiveRecord::Base; end
class Price < ActiveRecord::Base; end
class Host < ActiveRecord::Base; end
class InetMask < ActiveRecord::Base; end

N_A = { n_a: "sqlite" }.freeze
CONN = -> { ActiveRecord::Base.connection }

def texts(sql) = CONN.().select_values(sql).map(&:to_s)

STEPS = {}

def entry(l, mood, tags, scores, moods)
  Entry.create!(label: l, mood: mood, tags: tags, scores: scores, moods: moods)
end

STEPS["T01"] = lambda do
  next N_A unless IS_PG

  values = CONN.().enum_types.map { |name, vals| [name, vals] }
  entry("e1", "happy", ["a"], [1], [])
  entry("e2", "sad", ["b"], [2], [])
  entry("e3", "ecstatic", %w[a b], [3, 4], [])
  entry("e4", "fine", ["c"], [], [])
  entry("e5", nil, [], [], [])
  ordered = Entry.where.not(mood: nil).order(Arel.sql("mood"), :id).map { |e| [e.label, e.mood] }
  { enums: values, ordered: ordered, happy: Entry.where(mood: "happy").count, none: Entry.where(mood: nil).count }
end

STEPS["T02"] = lambda do
  next N_A unless IS_PG

  labels = ->(rel) { rel.order(:id).map(&:label) }
  { any_a: labels.(Entry.where("? = ANY(tags)", "a")),
    all_2: labels.(Entry.where("? = ALL(scores)", 2)),
    contains_ab: labels.(Entry.where("tags @> ARRAY['a','b']::text[]")),
    overlaps_bc: labels.(Entry.where("tags && ARRAY['b','c']::text[]")) }
end

STEPS["T03"] = lambda do
  next N_A unless IS_PG

  Entry.where(label: "e1").update_all("tags = array_append(tags, 'z'), scores = array_prepend(0, scores)")
  Entry.where(label: "e3").update_all("tags = array_remove(tags, 'a'), scores = array_cat(scores, ARRAY[9,9])")
  rows = Entry.order(:id).map { |e| [e.label, e.tags, e.scores] }
  sizes = Entry.order(:id).pluck(Arel.sql("cardinality(tags)"))
  { rows: rows, sizes: sizes }
end

STEPS["T04"] = lambda do
  next N_A unless IS_PG

  entry("m1", nil, [], [], %w[sad happy])
  entry("m2", nil, [], [], ["fine"])
  entry("m3", nil, [], [], [])
  rows = Entry.where("label LIKE 'm%'").order(:id).map { |e| [e.label, e.moods] }
  { rows: rows,
    contains_sad: Entry.where("moods @> ARRAY['sad']::mood[]").order(:id).map(&:label),
    any_fine: Entry.where("'fine'::mood = ANY(moods)").order(:id).map(&:label) }
end

STEPS["T05"] = lambda do
  next N_A unless IS_PG

  results = [[1, "2026-05-01", "2026-05-05", 1, 3], [1, "2026-05-05", "2026-05-09", 2, 5],
             [1, "2026-05-04", "2026-05-06", 1, 2], [2, "2026-05-04", "2026-05-06", 4, 8]].map do |room, a, b, lo, hi|
    Stay.create!(room: room, during: Date.parse(a)...Date.parse(b), guests: lo...hi)
    "booked"
  rescue ActiveRecord::ExclusionViolation => e
    { error: "conflict", constraint: e.cause.result.error_field(PG::Result::PG_DIAG_CONSTRAINT_NAME) }
  end
  ids = ->(rel) { rel.order(:id).map(&:id) }
  { results: results,
    overlap: ids.(Stay.where("during && daterange('2026-05-04', '2026-05-06')")),
    holds_05: ids.(Stay.where("during @> '2026-05-05'::date")),
    guests_4: ids.(Stay.where("guests @> 4")) }
end

# months, days, microseconds of an interval Duration (Rails reads `interval` as a Duration).
def parts(d)
  p = d.parts
  months = (p[:years] || 0) * 12 + (p[:months] || 0)
  days = (p[:weeks] || 0) * 7 + (p[:days] || 0)
  micros = (((p[:hours] || 0) * 3600 + (p[:minutes] || 0) * 60 + (p[:seconds] || 0)) * 1_000_000).round
  [months, days, micros]
end

STEPS["T06"] = lambda do
  next N_A unless IS_PG

  { "year" => 14.months, "days" => 3.days, "mixed" => 1.month + 2.days + 3.hours + 4.seconds,
    "hour" => 1.hour }.each { |l, d| Timing.create!(label: l, span: d) }
  back = Timing.order(:id).map { |t| [t.label, *parts(t.span)] }
  longer = Timing.where("span > interval '2 days'").order(:id).map(&:label)
  { rows: back, over_2_days: longer, text: texts("SELECT span::text FROM timings ORDER BY id") }
end

STEPS["T07"] = lambda do
  next N_A unless IS_PG

  [["a", "10.50"], ["b", "1234.99"], ["c", "0.05"]].each { |l, c| Price.create!(label: l, cost: BigDecimal(c)) }
  rows = Price.order(Arel.sql("cost")).map { |p| [p.label, format("%.2f", p.cost)] }
  { by_cost: rows, total: texts("SELECT (SUM(cost::numeric))::text FROM prices"),
    numeric: texts("SELECT cost::numeric::text FROM prices ORDER BY id") }
end

STEPS["T08"] = lambda do
  next N_A unless IS_PG

  [["lan1", "192.168.1.10", "192.168.1.0/24"], ["lan2", "192.168.2.20", "192.168.2.0/24"],
   ["ten", "10.1.2.3", "10.0.0.0/8"], ["v6", "2001:db8::1", "2001:db8::/32"]].each do |l, a, n|
    Host.create!(label: l, addr: a, net: n)
  end
  names = ->(rel) { rel.order(:id).map(&:label) }
  { within_192_168: names.(Host.where("addr <<= inet '192.168.0.0/16'")),
    net_holds_one: names.(Host.where("net >>= inet '192.168.1.99'")),
    family6: names.(Host.where("family(addr) = 6")),
    wide: names.(Host.where("masklen(net) < 24")),
    by_addr: texts("SELECT label FROM hosts ORDER BY addr, id") }
end

STEPS["T09"] = lambda do
  next N_A unless IS_PG

  { entries: texts("SELECT concat_ws('|', label, mood::text, tags::text, scores::text, moods::text) FROM entries ORDER BY id"),
    stays: texts("SELECT concat_ws('|', room, during::text, guests::text) FROM stays ORDER BY id"),
    timings: texts("SELECT concat_ws('|', label, extract(epoch FROM span)::text) FROM timings ORDER BY id"),
    prices: texts("SELECT concat_ws('|', label, cost::numeric::text) FROM prices ORDER BY id"),
    hosts: texts("SELECT concat_ws('|', label, addr::text, net::text) FROM hosts ORDER BY id") }
end

STEPS["T10"] = lambda do
  next N_A unless IS_PG

  InetMask.create!(addr: "192.168.1.10/24")
  texts("SELECT addr::text FROM inet_masks ORDER BY id")
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
