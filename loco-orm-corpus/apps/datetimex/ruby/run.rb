# Datetimex, ActiveRecord side (D2402). `ruby run.rb <db> [FC01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

NOW = Time.utc(2025, 1, 1, 0, 30, 0)
class << Time
  def now(**) = NOW.dup
end

class Stamp < ActiveRecord::Base
  self.table_name = "stamps"
  self.time_zone_aware_attributes = false
end
class Limit < ActiveRecord::Base
  self.table_name = "limits"
  self.time_zone_aware_attributes = false
end

def iso(t) = t.nil? ? nil : (t.respond_to?(:infinite?) && t.infinite? ? (t > 0 ? "infinity" : "-infinity") : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ"))
def tod(t) = t.nil? ? nil : t.utc.strftime("%H:%M:%S.%6N")
def dday(d) = d.nil? ? nil : (d.respond_to?(:infinite?) && d.infinite? ? (d > 0 ? "infinity" : "-infinity") : d.to_s)
def names(rel) = rel.order(:id).pluck(:name)
def raw(id, cols)
  Stamp.connection.select_rows("select #{cols.map { |c| "cast(#{c} as text)" }.join(", ")} from stamps where id = #{id}").first
end
def t(y, mo, d, h = 0, mi = 0, s = 0, usec = 0) = Time.utc(y, mo, d, h, mi, s, usec)
IS_PG_RUN = IS_PG
def n_a = { n_a: "sqlite" }

STEPS = {}

STEPS["DX01"] = lambda do
  at = t(2026, 3, 10, 9, 30, 0, 123_456)
  s = Stamp.create!(name: "one", plain: at, zoned: at)
  r = Stamp.find(s.id)
  { read: [iso(r.plain), iso(r.zoned)], stored: raw(s.id, %w[plain zoned]), same: r.plain == r.zoned }
end

STEPS["DX02"] = lambda do
  at = Time.new(2026, 3, 10, 18, 30, 0, "+09:00")
  s = Stamp.create!(name: "offset", plain: at, zoned: at)
  r = Stamp.find(s.id)
  { read: [iso(r.plain), iso(r.zoned)], stored: raw(s.id, %w[plain zoned]), instant: at.utc.iso8601 }
end

STEPS["DX03"] = lambda do
  at = Time.utc(2026, 3, 10, 9, 30, 59, Rational(999_999_999, 1000))
  s = Stamp.create!(name: "cut", plain: at, plain3: at, plain0: at, zoned: at, zoned3: at, zoned0: at)
  r = Stamp.find(s.id)
  { read: %i[plain plain3 plain0 zoned zoned3 zoned0].map { |c| iso(r[c]) },
    stored: raw(s.id, %w[plain plain3 plain0 zoned zoned3 zoned0]) }
end

STEPS["DX04"] = lambda do
  (8..13).each { |h| Stamp.create!(name: "h#{h}", plain: t(2026, 3, 11, h), zoned: t(2026, 3, 11, h)) }
  lo = t(2026, 3, 11, 9)
  hi = t(2026, 3, 11, 12)
  out = {}
  %i[plain zoned].each do |c|
    out[c] = { closed: names(Stamp.where(c => lo..hi)), exclusive: names(Stamp.where(c => lo...hi)), beginless: names(Stamp.where(c => ..lo)),
               endless: names(Stamp.where(c => hi..)), before: names(Stamp.where("#{c} < ?", lo)), eq: names(Stamp.where(c => lo)),
               desc: Stamp.where(c => lo..hi).order(c => :desc).pluck(:name), min: iso(Stamp.where("name like 'h%'").minimum(c)), max: iso(Stamp.where("name like 'h%'").maximum(c)) }
  end
  out
end

STEPS["DX05"] = lambda do
  [["d1", [2026, 3, 1]], ["d2", [2026, 3, 1]], ["d3", [2026, 3, 15]], ["d4", [2026, 4, 1]], ["d5", [2025, 12, 31]]].each do |n, (y, m, d)|
    Stamp.create!(name: n, day: Date.new(y, m, d))
  end
  rel = Stamp.where(name: %w[d1 d2 d3 d4 d5])
  { between: names(rel.where(day: Date.new(2026, 3, 1)..Date.new(2026, 3, 31))), exact: names(rel.where(day: Date.new(2026, 3, 1))),
    grouped: rel.group(:day).order(:day).count.map { |k, v| [k.to_s, v] }, min: rel.minimum(:day).to_s, max: rel.maximum(:day).to_s,
    desc: rel.order(day: :desc, id: :asc).pluck(:name), distinct: rel.distinct.count(:day), excl: names(rel.where(day: ...Date.new(2026, 3, 15))) }
end

STEPS["DX06"] = lambda do
  [["c1", [23, 59, 59, 999_999]], ["c2", [0, 0, 0, 0]], ["c3", [12, 30, 45, 500_000]], ["c4", [8, 0, 0, 0]]].each do |n, (h, m, s, us)|
    Stamp.create!(name: n, clock: Time.utc(2000, 1, 1, h, m, s, us))
  end
  rel = Stamp.where(name: %w[c1 c2 c3 c4])
  { read: rel.order(:id).map { |s| tod(s.clock) }, order: rel.order(:clock).pluck(:name), between: names(rel.where(clock: Time.utc(2000, 1, 1, 8)..Time.utc(2000, 1, 1, 12, 30, 45, 500_000))),
    min: tod(rel.minimum(:clock)), max: tod(rel.maximum(:clock)), stored: Stamp.connection.select_rows("select cast(clock as text) from stamps where name = 'c1'").first }
end

STEPS["DX07"] = lambda do
  next n_a unless IS_PG
  inf = Float::INFINITY
  [["fin", Date.new(2026, 3, 10), t(2026, 3, 10), t(2026, 3, 10)], ["pos", inf, inf, inf], ["neg", -inf, -inf, -inf]].each do |n, d, p, z|
    Limit.create!(name: n, day: d, plain: p, zoned: z)
  end
  rows = Limit.order(:id).map { |l| [l.name, dday(l.day), iso(l.plain), iso(l.zoned)] }
  { rows: rows, order: Limit.order(:day).pluck(:name), desc: Limit.order(zoned: :desc).pluck(:name),
    pos: names(Limit.where(day: inf)), neg: names(Limit.where(plain: -inf)), finite: names(Limit.where.not(zoned: [inf, -inf])),
    before_inf: names(Limit.where("day < 'infinity'")), stored: Limit.connection.select_rows("select cast(day as text), cast(plain as text), cast(zoned as text) from limits order by id") }
end

wanted = STEPS.keys if wanted.empty?
STEPS.sort_by { |k, _| k }.each do |id, f|
  next unless wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
