# datetimes, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [Y01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc
ActiveRecord::Base.time_zone_aware_types = [:datetime, :time, :timestamptz]

class Event < ActiveRecord::Base
  self.time_zone_aware_attributes = false
end

def iso(t) = t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
def tod(t) = t.nil? ? nil : t.utc.strftime("%H:%M:%S.%6N")
def day(d) = d&.to_s
def names(rel) = rel.order(:id).pluck(:name)
def raw(id, cols = "at, at3, at0")
  Event.connection.select_rows("select #{cols.split(", ").map { |c| "cast(#{c} as text)" }.join(", ")} from events where id = #{id}").first
end
def t(*a, usec: 0) = Time.utc(*a, usec)

STEPS = {}

# Y01 microseconds survive at precision 6, are cut (not rounded) at 3 and 0.
STEPS["Y01"] = lambda do
  e = Event.create!(name: "usec", at: Time.utc(2026, 3, 1, 12, 0, 0, Rational(123_456_789, 1000)),
                    at3: Time.utc(2026, 3, 1, 12, 0, 0, Rational(123_456_789, 1000)),
                    at0: Time.utc(2026, 3, 1, 12, 0, 0, Rational(900_000, 1)))
  r = Event.find(e.id)
  { "assigned" => [iso(e.at), iso(e.at3), iso(e.at0)], "read" => [iso(r.at), iso(r.at3), iso(r.at0)] }
end

# Y02 truncation, not rounding, at every precision.
STEPS["Y02"] = lambda do
  e = Event.create!(name: "trunc", at: Time.utc(2026, 3, 1, 12, 0, 59, Rational(9_999_999, 10)),
                    at3: Time.utc(2026, 3, 1, 12, 0, 59, Rational(999_900, 1)), at0: Time.utc(2026, 3, 1, 12, 0, 59, 999_999))
  r = Event.find(e.id)
  { "read" => [iso(r.at), iso(r.at3), iso(r.at0)] }
end

# Y03 a date, a datetime and a time column take each other's values.
STEPS["Y03"] = lambda do
  a = Event.create!(name: "convert", day: Time.utc(2026, 3, 1, 23, 59, 59), at: Date.new(2026, 3, 2),
                    clock: Time.utc(2026, 3, 3, 12, 34, 56, 789_000))
  b = Event.create!(name: "strings", day: "2026-03-05 10:00:00", at: "2026-03-05", clock: "12:34:56.789")
  c = Event.create!(name: "datetime_to_time", at: Time.utc(2026, 3, 6, 8, 9, 10, 111_111), clock: Time.utc(2026, 3, 6, 8, 9, 10, 111_111))
  [a, b, c].map { |e| r = Event.find(e.id); [e.name, day(r.day), iso(r.at), tod(r.clock)] }
end

# Y04 a time-only column: the time of day comes back with its microseconds, on any date.
STEPS["Y04"] = lambda do
  out = {}
  { "midnight" => t(2000, 1, 1, 0, 0, 0), "last" => t(2000, 1, 1, 23, 59, 59, usec: 999_999), "micro" => t(2000, 1, 1, 1, 2, 3, usec: 4) }.each do |k, v|
    e = Event.create!(name: "clock-#{k}", clock: v)
    r = Event.find(e.id)
    out[k] = [tod(r.clock), raw(e.id, "clock")[0]]
  end
  out
end

# Y05 time_zone_aware_attributes: the instant is the same, the reader answers in Time.zone.
STEPS["Y05"] = lambda do
  zoned = Class.new(ActiveRecord::Base) do
    self.table_name = "events"
    self.time_zone_aware_attributes = true
    def self.name = "ZonedEvent"
  end
  out = {}
  Time.use_zone("Asia/Tokyo") do
    e = zoned.create!(name: "tokyo", at: "2026-03-10 09:30:00", day: "2026-03-10")
    r = zoned.find(e.id)
    out["tokyo"] = { "assigned_text" => iso(e.at), "stored" => raw(e.id, "at")[0].sub(/\.0+\z/, ""), "read" => iso(r.at),
                     "zone" => r.at.time_zone.name, "local" => r.at.strftime("%Y-%m-%d %H:%M:%S %z"), "day" => day(r.day) }
  end
  Time.use_zone("America/New_York") do
    r = zoned.find_by!(name: "tokyo")
    out["new_york"] = { "read" => iso(r.at), "local" => r.at.strftime("%Y-%m-%d %H:%M:%S %z"), "zone" => r.at.zone }
    out["where"] = names(zoned.where(at: Time.zone.parse("2026-03-09 20:30:00")))
  end
  out["unaware"] = iso(Event.find_by!(name: "tokyo").at)
  out
end

# Y06 where with Time, Date and ranges across a DST change (America/New_York, 2026-03-08).
STEPS["Y06"] = lambda do
  [["dst_a", t(2026, 3, 8, 4, 59, 59, usec: 999_999)], ["dst_b", t(2026, 3, 8, 5, 0, 0)], ["dst_c", t(2026, 3, 8, 6, 30, 0)],
   ["dst_d", t(2026, 3, 8, 7, 0, 0)], ["dst_e", t(2026, 3, 9, 3, 59, 59, usec: 999_999)], ["dst_f", t(2026, 3, 9, 4, 0, 0)]].each do |n, at|
    Event.create!(name: n, at: at, day: at.to_date)
  end
  out = {}
  Time.use_zone("America/New_York") do
    day = Time.zone.local(2026, 3, 8)
    out["all_day"] = names(Event.where(at: day.all_day))
    out["day_hours"] = [(day.end_of_day - day).round(3), iso(day), iso(day.end_of_day)]
    out["excl"] = names(Event.where(at: day...(day + 1.day)))
    out["incl_end"] = names(Event.where(at: day..(day + 1.day)))
    out["after_dst"] = names(Event.where(at: Time.zone.local(2026, 3, 8, 3, 0, 0)..))
    out["before"] = names(Event.where(at: ..Time.zone.local(2026, 3, 8, 0, 0, 0)))
    out["not_range"] = names(Event.where.not(at: day.all_day).where("name like 'dst_%'"))
    out["exact"] = names(Event.where(at: Time.zone.local(2026, 3, 8, 3, 0, 0)))
    out["sixty_ago"] = names(Event.where(at: (Time.utc(2026, 3, 8, 6, 30) - 60.minutes)..Time.utc(2026, 3, 8, 6, 30)))
    out["by_date"] = names(Event.where(day: Date.new(2026, 3, 8)))
    out["date_range"] = names(Event.where(day: Date.new(2026, 3, 8)..Date.new(2026, 3, 9)))
    out["date_in"] = names(Event.where(day: [Date.new(2026, 3, 8), Date.new(2026, 3, 9)]).where("name like 'dst_%'"))
  end
  out
end

# Y07 date arithmetic in queries, in Ruby and in the database.
STEPS["Y07"] = lambda do
  d = Date.new(2026, 3, 8)
  add = DIALECT == :sqlite ? "date(day, '+7 days')" : "CAST(day + INTERVAL '7 days' AS DATE)"
  diff = DIALECT == :sqlite ? "CAST(julianday(date(at)) - julianday(date(day)) AS INTEGER)" : "CAST(at::date - day AS INTEGER)"
  { "week" => names(Event.where(day: d..(d + 7))), "month" => names(Event.where(day: (d >> 1)..)),
    "prev" => names(Event.where(day: ...(d - 1))),
    "db_add" => Event.where("name like 'dst_%'").order(:id).pluck(Arel.sql(add)).map(&:to_s),
    "db_diff" => Event.where("name like 'dst_%'").order(:id).pluck(Arel.sql(diff)),
    "max_day" => Event.maximum(:day).to_s, "next_after_max" => (Event.maximum(:day) + 1).to_s,
    "group_day" => Event.where.not(day: nil).group(:day).count.sort_by { |k, _| k.to_s }.map { |k, v| [k.to_s, v] } }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  value = begin
    f.call
  rescue => e
    { "error" => "#{e.class}:#{e.message[0, 100]}" }
  end
  puts JSON.generate({ "step" => id, "value" => value })
end
