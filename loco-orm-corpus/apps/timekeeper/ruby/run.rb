# Timekeeper, ActiveRecord side (XF, D1844). `ruby run.rb <sqlite-path|pg-url> [TK01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
LOCAL = ENV["CORPUS_TZ_LOCAL"] == "1"
ActiveRecord.default_timezone = LOCAL ? :local : :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
# Rails' `default_timezone :local` expects the session zone to be the process zone (it keeps the server's, and the
# server is configured like the process). `ar_connect` pins UTC, so say it here (D2500).
ActiveRecord::Base.connection.execute("SET TIME ZONE '#{ENV.fetch("TZ")}'") if LOCAL && DIALECT == :postgres

unless DIALECT == :postgres
  # The SQLite text form the Loco side writes (six digits), as the other corpus apps do.
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = (LOCAL ? value.getlocal : value.getutc) if value.acts_like?(:time)
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

BASE = Time.utc(2026, 12, 10, 12, 0, 0)
$offset = 0
class << Time
  def now(**) = BASE + $offset * 60
end

# Run a block with the clock at NOW plus `mins` minutes (Loco: a second connection with that fixed clock).
def at(mins)
  old = $offset
  $offset = mins
  yield
ensure
  $offset = old
end

class Project < ActiveRecord::Base
  has_many :tasks
end
class Task < ActiveRecord::Base
  belongs_to :project, touch: true
  has_many :comments
end
class Comment < ActiveRecord::Base
  belongs_to :task, touch: true
end
class Event < ActiveRecord::Base; end
class Log < ActiveRecord::Base
  self.record_timestamps = false
end

def ts(t) = t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")

def ev(e)
  { id: e.id, name: e.name, starts_at: ts(e.starts_at), starts_at0: ts(e.starts_at0), seen_at: ts(e.seen_at),
    created_at: ts(e.created_at), updated_at: ts(e.updated_at) }
end

def at_s(s) = Time.iso8601(s)

# A time of day is wall time on both sides: no zone conversion (`time` columns are not zone-converted).
def tm(t) = t.nil? ? nil : (LOCAL ? t : t.utc).strftime("%H:%M:%S.%6N")

STEPS = {}

STEPS["TK01"] = lambda do
  e = Event.create!(name: "launch", starts_at: at_s("2026-12-11T10:00:00.123456Z"), starts_at0: at_s("2026-12-11T10:00:00Z"))
  { created: ev(e), reloaded: ev(Event.find(e.id)) }
end

STEPS["TK02"] = lambda do
  e = Event.find(4)
  at(90) { e.update!(name: "launch day") }
  { updated: ev(e), reloaded: ev(Event.find(4)) }
end

STEPS["TK03"] = lambda do
  e = Event.find(4)
  before = e.updated_at
  at(120) { e.update!(name: "launch day") }
  { same_updated_at: ts(e.updated_at), reloaded: ts(Event.find(4).updated_at), unchanged: e.updated_at == before }
end

STEPS["TK04"] = lambda do
  e = Event.find(1)
  at(150) { e.touch }
  touched = ev(e)
  at(160) { e.touch(:seen_at) }
  { touch: touched, touch_seen: ev(e), reloaded: ev(Event.find(1)) }
end

def chain
  p = Project.find(1)
  t = Task.find(1)
  { project: [ts(p.created_at), ts(p.updated_at)], task: [ts(t.created_at), ts(t.updated_at)] }
end

STEPS["TK05"] = lambda do
  before = chain
  c = at(180) { Comment.create!(task_id: 1, body: "first") }
  after_create = chain
  at(200) { c.update!(body: "first") }
  after_noop = chain
  at(210) { c.update!(body: "second") }
  after_change = chain
  at(240) { c.destroy }
  { before: before, create: after_create, noop: after_noop, change: after_change, destroy: chain }
end

STEPS["TK06"] = lambda do
  e = Event.create!(name: "prec", starts_at: at_s("2026-12-12T10:00:00.987654Z"), starts_at0: at_s("2026-12-12T10:00:00.987654Z"))
  r = Event.find(e.id)
  s = Event.find(3)
  { created: [ts(e.starts_at), ts(e.starts_at0)], reloaded: [ts(r.starts_at), ts(r.starts_at0)],
    seeded: [ts(s.starts_at), ts(s.starts_at0)] }
end

STEPS["TK07"] = lambda do
  [["d1", "2026-12-05"], ["d2", "2026-12-07"], ["d3", "2026-12-07"], ["d4", "2026-11-30"]].each do |n, d|
    Event.create!(name: n, starts_at: at_s("2026-12-20T00:00:00Z"), starts_at0: at_s("2026-12-20T00:00:00Z"), on_date: Date.parse(d))
  end
  { between: Event.where(on_date: Date.parse("2026-12-05")..Date.parse("2026-12-07")).order(:on_date, :id).pluck(:id, :on_date).map { |i, d| [i, d.to_s] },
    grouped: Event.where.not(on_date: nil).group(:on_date).order(:on_date).pluck(:on_date, Arel.sql("count(*)")).map { |d, n| [d.to_s, n] },
    min: Event.minimum(:on_date)&.to_s, max: Event.maximum(:on_date)&.to_s }
end

STEPS["TK08"] = lambda do
  [["t1", "23:59:59"], ["t2", "00:00:00"], ["t3", "12:30:45"], ["t4", "08:00:00"]].each do |n, s|
    Event.create!(name: n, starts_at: at_s("2026-12-21T00:00:00Z"), starts_at0: at_s("2026-12-21T00:00:00Z"), at_time: s)
  end
  { ordered: Event.where.not(at_time: nil).order(:at_time, :id).pluck(:id, :at_time).map { |i, t| [i, tm(t)] },
    morning: Event.where(at_time: "08:00:00".."12:00:00").order(:id).pluck(:id),
    min: tm(Event.minimum(:at_time)), max: tm(Event.maximum(:at_time)) }
end

def ids_in(rel) = rel.order(:id).pluck(:id)

STEPS["TK09"] = lambda do
  a = at_s("2026-12-05T08:30:00.250000Z")
  b = at_s("2026-12-09T17:45:30.999999Z")
  { closed: ids_in(Event.where(starts_at: a..b)), excl_end: ids_in(Event.where(starts_at: a...b)),
    excl_start: ids_in(Event.where("starts_at > ? AND starts_at <= ?", a, b)), beginless: ids_in(Event.where(starts_at: ..b)),
    endless: ids_in(Event.where(starts_at: at_s("2026-12-06T09:00:00.000001Z")..)),
    eq_micro: ids_in(Event.where(starts_at: at_s("2026-12-06T09:00:00.000001Z"))) }
end

STEPS["TK10"] = lambda do
  { desc: Event.where(id: ..3).order(starts_at: :desc, id: :asc).pluck(:id, :starts_at).map { |i, t| [i, ts(t)] },
    max: ts(Event.maximum(:starts_at)) }
end

STEPS["TK11"] = lambda do
  n = at(300) { Event.where(id: ..3).touch_all }
  { touched: n, updated: Event.where(id: ..3).order(:id).map { |e| ts(e.updated_at) } }
end

STEPS["TK12"] = lambda do
  l = Log.create!(msg: "hello")
  l.update!(msg: "again")
  r = Log.find(l.id)
  { created_at: ts(r.created_at), updated_at: ts(r.updated_at), msg: r.msg }
end

STEPS["TK13"] = lambda do
  before = Event.find(2)
  n = at(330) { Event.where(id: 2).update_all(name: "standup2") }
  after = Event.find(2)
  { n: n, name: after.name, updated_at_moved: after.updated_at != before.updated_at, updated_at: ts(after.updated_at) }
end

STEPS["TK14"] = lambda do
  e = Event.create!(name: "backdated", starts_at: at_s("2026-12-22T00:00:00Z"), starts_at0: at_s("2026-12-22T00:00:00Z"),
                    created_at: at_s("2020-01-02T03:04:05.678901Z"))
  ev(Event.find(e.id))
end

STEPS["TK15"] = lambda do
  Event.where(starts_at: at_s("2026-12-05T00:00:00Z")...at_s("2026-12-12T00:00:00Z")).group(Arel.sql("date(starts_at)"))
       .order(Arel.sql("date(starts_at)")).pluck(Arel.sql("date(starts_at)"), Arel.sql("count(*)")).map { |d, n| [d.to_s, n] }
end

STEPS["TK16"] = lambda do
  { events: Event.count, projects: Project.count, tasks: Task.count, comments: Comment.count, logs: Log.count }
end

STEPS["TK17"] = lambda do
  winter = Event.create!(name: "tz-winter", starts_at: at_s("2026-01-15T12:00:00Z"), starts_at0: at_s("2026-01-15T12:00:00Z"))
  summer = Event.create!(name: "tz-summer", starts_at: at_s("2026-07-15T12:00:00.250000Z"), starts_at0: at_s("2026-07-15T12:00:00Z"))
  [winter, summer].map do |e|
    text = DIALECT == :postgres ? nil : Event.connection.select_value("SELECT starts_at FROM events WHERE id = #{e.id}")
    { read: ts(Event.find(e.id).starts_at), stored: text }
  end
end

STEPS["TK18"] = lambda do
  next "sqlite only" if DIALECT == :postgres

  [["tz-plain", "2026-01-15 07:00:00.000000"], ["tz-gap", "2026-03-08 02:30:00.000000"], ["tz-fold", "2026-11-01 01:30:00.000000"]].map do |name, text|
    e = Event.create!(name: name, starts_at: at_s("2026-01-01T00:00:00Z"), starts_at0: at_s("2026-01-01T00:00:00Z"))
    Event.connection.execute("UPDATE events SET starts_at = '#{text}' WHERE id = #{e.id}")
    [name, ts(Event.find(e.id).starts_at)]
  end
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
