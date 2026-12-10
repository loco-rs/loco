# Logistics, ActiveRecord side (KPI 16, D1038). `ruby run.rb <db> [L01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "bigdecimal"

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

class Location < ActiveRecord::Base
  has_many :events, as: :subject
end
class Leg < ActiveRecord::Base; end
class Shipment < ActiveRecord::Base
  has_many :events, as: :subject
  default_scope { where(deleted_at: nil) }
end
class Event < ActiveRecord::Base
  belongs_to :subject, polymorphic: true
end

def ts(t) = t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
def dec(d, scale) = d.nil? ? nil : format("%.#{scale}f", d.to_d.round(scale, half: :up))
def code_of(s) = { tracking: s.tracking, status: s.status, v: s.lock_version }
def rows(sql) = ActiveRecord::Base.connection.select_rows(sql)

def walk(start, max)
  "WITH RECURSIVE routes(location_id, hops, hours) AS (" \
  "SELECT to_id, 1, hours FROM legs WHERE from_id = #{start} " \
  "UNION ALL SELECT legs.to_id, routes.hops + 1, routes.hours + legs.hours " \
  "FROM routes JOIN legs ON routes.location_id = legs.from_id WHERE routes.hops < #{max})"
end

STEPS = {}

STEPS["L01"] = lambda do
  rows("#{walk(1, 3)} SELECT location_id, hops, hours FROM routes WHERE location_id = 6 ORDER BY hours, hops")
    .map { |l, h, hr| { to: l.to_i, hops: h.to_i, hours: hr.to_i } }
end

STEPS["L02"] = lambda do
  rows("#{walk(1, 4)} SELECT locations.id, COUNT(*), MIN(routes.hours), MIN(routes.hops) FROM locations " \
       "JOIN routes ON routes.location_id = locations.id GROUP BY locations.id ORDER BY locations.id")
    .map { |l, n, h, k| { loc: l.to_i, walks: n.to_i, fastest: h&.to_i, fewest: k&.to_i } }
end

STEPS["L03"] = lambda do
  sql = "WITH RECURSIVE reach(location_id) AS (SELECT to_id FROM legs WHERE from_id = 2 " \
        "UNION SELECT legs.to_id FROM reach JOIN legs ON reach.location_id = legs.from_id) " \
        "SELECT code FROM locations WHERE id IN (SELECT location_id FROM reach) ORDER BY code"
  { reach: rows(sql).flatten }
end

STEPS["L04"] = lambda do
  mine = Shipment.find(1)
  theirs = Shipment.find(1)
  mine.update!(status: "picked_up")
  a = code_of(mine)
  lost = begin
    theirs.update!(status: "cancelled")
    nil
  rescue ActiveRecord::StaleObjectError
    "stale"
  end
  fresh = Shipment.find(1)
  fresh.update!(status: "in_transit")
  b = code_of(fresh)
  stale_delete = begin
    mine.update_columns(deleted_at: NOW) if false
    mine.with_lock { } if false
    # soft delete through the lock: UPDATE .. WHERE lock_version = old
    n = Shipment.where(id: mine.id, lock_version: mine.lock_version).update_all(deleted_at: NOW)
    n == 1 ? nil : "stale"
  end
  { a: a, lost: lost, b: b, stale_delete: stale_delete, now: code_of(Shipment.find(1)) }
end

STEPS["L05"] = lambda do
  light = Shipment.where(weight_kg: BigDecimal("3.00")..BigDecimal("10.00")).order(:tracking).pluck(:tracking)
  boxed = Location.where(lat: BigDecimal("48.0")..BigDecimal("52.0"), lng: BigDecimal("4.0")..BigDecimal("17.0")).order(:code).pluck(:code)
  { light: light, box: boxed, n: Shipment.count, total: dec(Shipment.sum(:weight_kg), 2), heaviest: dec(Shipment.maximum(:weight_kg), 2) }
end

STEPS["L06"] = lambda do
  ids = Shipment.where(status: "created").order(:id).pluck(:id)
  Shipment.transaction do
    n = Shipment.where(id: ids).update_all(status: "picked_up", updated_at: NOW)
    { updated: n, rows: Shipment.where(id: ids).order(:id).map { |s| code_of(s) } }
  end
end

STEPS["L07"] = lambda do
  Shipment.where(id: 11).update_all(["deleted_at = ?, updated_at = ?, lock_version = lock_version + 1", NOW, NOW])
  hidden = !Shipment.exists?(11)
  live = Shipment.count
  all = Shipment.unscoped.count
  gone = Shipment.unscoped.where.not(deleted_at: nil).order(:tracking).pluck(:tracking)
  back = Shipment.unscoped.where.not(deleted_at: nil).take
  Shipment.unscoped.where(id: back.id).update_all(["deleted_at = NULL, updated_at = ?, lock_version = lock_version + 1", NOW])
  back.deleted_at = nil
  removed = Shipment.where(status: "delivered").update_all(["deleted_at = ?, updated_at = ?, lock_version = lock_version + 1", NOW, NOW])
  still = Shipment.unscoped.where(status: "delivered").count
  forced = Shipment.unscoped.where(tracking: "LG-0012", deleted_at: nil).delete_all
  { hidden: hidden, live: live, all: all, gone: gone, restored: back.deleted_at.nil?, bulk_deleted: removed,
    kept: still, forced: forced, total: Shipment.unscoped.count }
end

STEPS["L08"] = lambda do
  on_ship = Event.where(subject_type: "Shipment").count
  on_loc = Event.where(subject_type: "Location").count
  ship = Shipment.find(5)
  Event.create!(subject: ship, kind: "scan", note: "hub FRA", occurred_at: NOW, created_at: NOW)
  Event.create!(subject: Location.find(2), kind: "closure", occurred_at: NOW, created_at: NOW)
  of5 = Event.where(subject_type: "Shipment", subject_id: ship.id).count
  { ship: on_ship, loc: on_loc, of_5: of5,
    events: Event.order(:id).map { |e| { id: e.id, kind: e.kind, note: e.note, subject: [e.subject_type, e.subject_id] } } }
end

STEPS["L09"] = lambda do
  Shipment.where(id: 3).update_all("deleted_at = #{Shipment.connection.quote(NOW)}, lock_version = lock_version + 1")
  err = begin
    Shipment.create!(tracking: "LG-0003", origin_id: 1, destination_id: 2, status: "created", weight_kg: BigDecimal("1.00"),
                     created_at: NOW, updated_at: NOW)
    nil
  rescue ActiveRecord::RecordNotUnique
    "unique_violation"
  end
  { error: err }
end

STEPS["L10"] = lambda do
  rows = (0...4).map do |n|
    { tracking: format("LG-1%03d", n), origin_id: 1 + n, destination_id: 8, status: "created",
      weight_kg: BigDecimal(250 + n * 10) / 100, lock_version: 0, created_at: NOW, updated_at: NOW }
  end
  Shipment.transaction do
    res = Shipment.insert_all!(rows, returning: %w[id])
    ids = res.rows.flatten
    Shipment.where(id: ids).order(:id).map do |s|
      { tracking: s.tracking, status: s.status, w: dec(s.weight_kg, 2), v: s.lock_version, created: ts(s.created_at) }
    end
  end
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
