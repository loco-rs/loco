# Auditlog, ActiveRecord side (KPI 16 workload). Loco's migrations own the schema. Window
# functions, recursive CTEs and buckets are computed here in plain Ruby over the loaded rows, so
# the oracle shares no SQL with the Loco side.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

class Stream < ActiveRecord::Base
  has_many :events
end
class Event < ActiveRecord::Base
  belongs_to :stream
  def amount = payload["amount"]
  def signed = %w[withdrawn fee].include?(kind) ? -amount : amount
end
class Snapshot < ActiveRecord::Base
  self.primary_key = :stream_id
end

def ts(t)
  t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

def label(e)
  return "append_only" if e.message.include?("append-only")
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::CheckViolation then "check_violation"
  when ActiveRecord::RecordNotFound then "not_found"
  else "#{e.class}:#{e.message}"
  end
end

def log
  Event.order(:id).to_a
end

def by_stream(events)
  events.group_by(&:stream_id).transform_values { |v| v.sort_by(&:seq) }
end

STEPS = {}

STEPS["E01"] = lambda do
  evs = log
  rn = {}
  by_stream(evs).each_value { |v| v.each_with_index { |e, i| rn[e.id] = i + 1 } }
  per = by_stream(evs).sort.map { |s, v| [s, v.size, v.map(&:seq).max] }
  { events: evs.size, off: evs.select { |e| e.seq != rn[e.id] }.map(&:id), streams: per }
end

STEPS["E02"] = lambda do
  out = {}
  [1, 2].each do |s|
    run = 0
    out["s#{s}"] = by_stream(log)[s].map { |e| [e.seq, run += e.signed] }
  end
  out
end

def rebuild
  changed = []
  by_stream(log).sort.each do |s, v|
    bal = v.sum(&:signed)
    ver = v.last.seq
    snap = Snapshot.find_by(stream_id: s)
    if snap.nil?
      changed << [s, nil, [bal, ver]]
      Snapshot.create!(stream_id: s, balance: bal, version: ver, updated_at: NOW)
    elsif snap.balance != bal || snap.version != ver
      changed << [s, [snap.balance, snap.version], [bal, ver]]
      snap.update!(balance: bal, version: ver, updated_at: NOW)
    end
  end
  changed
end

STEPS["E03"] = lambda do
  first = rebuild
  { changed: first, again: rebuild }
end

STEPS["E04"] = lambda do
  v = by_stream(log)[2]
  v.each_with_index.map do |e, i|
    gap = i.zero? ? nil : (e.occurred_at - v[i - 1].occurred_at).round
    [e.seq, gap, i >= 2 ? v[i - 2].kind : nil, i + 1 < v.size ? v[i + 1].seq : -1]
  end
end

STEPS["E05"] = lambda do
  evs = log.to_h { |e| [e.id, e] }
  [18, 8, 3].to_h do |t|
    chain = []
    cur = evs[t]
    d = 0
    while cur
      chain << [cur.id, d]
      cur = cur.caused_by && evs[cur.caused_by]
      d += 1
    end
    ["e#{t}", chain]
  end
end

STEPS["E06"] = lambda do
  evs = log
  kids = evs.group_by(&:caused_by)
  roots = evs.select { |e| e.caused_by.nil? }
  roots.filter_map do |r|
    n = 1
    deepest = 0
    frontier = [r.id]
    d = 0
    until frontier.empty?
      d += 1
      frontier = frontier.flat_map { |i| (kids[i] || []).map(&:id) }
      next if frontier.empty?
      n += frontier.size
      deepest = d
    end
    n > 1 ? [r.id, n, deepest] : nil
  end
end

STEPS["E07"] = lambda do
  evs = log
  days = evs.group_by { |e| e.occurred_at.utc.to_date }.sort.map do |d, v|
    dep = v.select { |e| e.kind == "deposited" }.map(&:amount)
    wd = v.select { |e| e.kind == "withdrawn" }.map(&:amount)
    [ts(Time.utc(d.year, d.month, d.day)), v.size, dep.empty? ? nil : dep.sum, wd.empty? ? nil : wd.sum]
  end
  lo = NOW - 46 * 3600
  hi = NOW - 44 * 3600
  hours = evs.select { |e| e.occurred_at >= lo && e.occurred_at < hi }
             .group_by { |e| e.occurred_at.utc.beginning_of_hour }.sort.map { |h, v| [ts(h), v.size] }
  { days: days, hours: hours }
end

STEPS["E08"] = lambda do
  evs = log
  refund = IS_PG ? evs.select { |e| e.payload["reason"] == "refund" }.map(&:id) : "unsupported"
  { web: evs.select { |e| e.payload["channel"] == "web" }.map(&:id),
    big: evs.select { |e| e.amount >= 200 }.map(&:id),
    with_ip: evs.select { |e| e.payload.dig("meta", "ip") }.map(&:id),
    refund: refund }
end

STEPS["E09"] = lambda do
  by_stream(log).sort.map { |s, v| [s, v.first.kind, v.last.kind] }
end

def append(stream, seq, kind, payload, caused_by, actor)
  ActiveRecord::Base.transaction do
    Event.create!(stream_id: stream, seq: seq, kind: kind, payload: payload, caused_by: caused_by,
                  actor: actor, occurred_at: NOW).id
  end
rescue StandardError => e
  { "error" => label(e) }
end

STEPS["E10"] = lambda do
  w = append(1, 9, "withdrawn", { "amount" => 20, "channel" => "api" }, nil, "alice")
  fee = append(1, 10, "fee", { "amount" => 1 }, w.is_a?(Integer) ? w : nil, "system")
  dup = append(1, 9, "withdrawn", { "amount" => 20, "channel" => "api" }, nil, "alice")
  { withdrawn: w, fee: fee, dup: dup, events: Event.count }
end

STEPS["E11"] = lambda do
  adj = append(2, 8, "adjusted", { "amount" => -12, "reason" => "audit" }, 15, "support")
  { adjusted: adj, rebuilt: rebuild }
end

STEPS["E12"] = lambda do
  deps = log.select { |e| e.kind == "deposited" }
  ordered = deps.sort_by { |e| [-e.amount, e.id] }
  n = ordered.size
  base, extra = n.divmod(4)
  bucket = {}
  i = 0
  (1..4).each do |b|
    size = base + (b <= extra ? 1 : 0)
    ordered[i, size].each { |e| bucket[e.id] = b }
    i += size
  end
  deps.map { |e| [e.id, bucket[e.id]] }
end

STEPS["E13"] = lambda do
  rows = []
  log.group_by(&:actor).each do |actor, v|
    levels = v.map(&:amount).uniq.sort.reverse
    v.each { |e| rows << [actor, e.id, levels.index(e.amount) + 1] }
  end
  rows.sort_by { |a, i, _| [a, i] }
end

STEPS["E14"] = lambda do
  before = Event.count
  upd = begin
    Event.where(id: 1).update_all(kind: "hacked")
    nil
  rescue StandardError => e
    label(e)
  end
  del = begin
    Event.where(stream_id: 3).delete_all
    nil
  rescue StandardError => e
    label(e)
  end
  one = begin
    Event.find(2).destroy!
    nil
  rescue StandardError => e
    label(e)
  end
  { update: upd, delete_stream: del, delete_one: one, unchanged: before == Event.count,
    kind: Event.find(1).kind }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
