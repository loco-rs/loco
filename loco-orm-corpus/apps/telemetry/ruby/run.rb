# Telemetry, ActiveRecord side (KPI 16, D1036). `ruby run.rb <db> [T01 ..]` prints one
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

class Device < ActiveRecord::Base
  has_many :readings
end
class Reading < ActiveRecord::Base
  belongs_to :device
end
class DeviceState < ActiveRecord::Base
  self.table_name = "device_states"
end

def ts(t) = t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
def dec(d, scale) = d.nil? ? nil : format("%.#{scale}f", d.to_d.round(scale, half: :up))

def reading(device, metric, n, milli)
  { device_id: device, metric: metric, value: BigDecimal(milli) / 1000,
    recorded_at: NOW + 600 * (n + 1), payload: { "unit" => "C", "seq" => n }, created_at: NOW }
end

STEPS = {}

STEPS["T01"] = lambda do
  rows = (0...500).map { |n| reading(1, "temp", n, 20_000 + n * 3) }
  Reading.insert_all!(rows)
  r = Reading.where("recorded_at > ?", NOW)
  { rows: r.count, sum: dec(r.sum(:value), 3), min: dec(r.minimum(:value), 3), max: dec(r.maximum(:value), 3) }
end

STEPS["T02"] = lambda do
  rows = (0...40).map do |n|
    { device_id: 2, metric: "humidity", value: BigDecimal(41_500 + n) / 1000, recorded_at: NOW + 60 * (n + 1),
      payload: (n % 3 == 0 ? nil : { "unit" => "%", "n" => n }), created_at: NOW }
  end
  Reading.insert_all!(rows)
  r = Reading.where("recorded_at > ?", NOW)
  { with_payload: r.where.not(payload: nil).count, without_payload: r.where(payload: nil).count }
end

STEPS["T03"] = lambda do
  greatest = IS_PG ? "GREATEST" : "MAX"
  2.times do |round|
    (1..3).each do |dev|
      seen = NOW + 60 * round
      DeviceState.upsert_all(
        [{ device_id: dev, last_value: BigDecimal(1_000 * (round + 1) + dev) / 1000, last_seen_at: seen,
           readings_count: 1, updated_at: NOW }],
        unique_by: :device_id,
        on_duplicate: Arel.sql("readings_count = device_states.readings_count + excluded.readings_count, " \
                               "last_value = excluded.last_value, " \
                               "last_seen_at = #{greatest}(device_states.last_seen_at, excluded.last_seen_at), " \
                               "updated_at = excluded.updated_at"))
    end
  end
  DeviceState.order(:device_id).map do |s|
    { device: s.device_id, last: dec(s.last_value, 3), seen: ts(s.last_seen_at), n: s.readings_count, updated: ts(s.updated_at) }
  end
end

STEPS["T04"] = lambda do
  mk = lambda do |serial, name, fw|
    { serial: serial, name: name, kind: "meter", firmware: fw, online: true, created_at: NOW, updated_at: NOW }
  end
  rows = [mk.("M-0001", "Main meter v2", "3.0.0"), mk.("M-0003", "East meter", nil),
          mk.("M-0003", "East meter (dup)", "1.1.1"), mk.("M-0004", "West meter", "1.1.1")]
  rows = rows.reverse.uniq { |r| r[:serial] }.reverse
  Device.upsert_all(rows, unique_by: :serial, record_timestamps: false,
                    update_only: %i[name kind firmware online updated_at])
  Device.order(:serial).map do |d|
    { serial: d.serial, name: d.name, fw: d.firmware, online: d.online, created: ts(d.created_at), updated: ts(d.updated_at) }
  end
end

STEPS["T05"] = lambda do
  groups = Reading.where(device_id: 1).pluck(:recorded_at, :metric, :value).group_by do |at, metric, _|
    [Time.utc(at.year, at.month, at.day, at.hour), metric]
  end
  groups.sort_by { |k, _| [k[0], k[1]] }.first(12).map do |(hour, metric), vs|
    vals = vs.map { |v| v[2] }
    { hour: ts(hour), metric: metric, n: vs.size, min: dec(vals.min, 3), max: dec(vals.max, 3), sum: dec(vals.sum, 3) }
  end
end

STEPS["T06"] = lambda do
  groups = Reading.pluck(:recorded_at, :device_id).group_by { |at, dev| [at.utc.to_date.to_s, dev] }
  groups.select { |_, v| v.size > 70 }.sort_by { |k, _| k }.map { |(day, dev), v| { day: day, device: dev, n: v.size } }
end

STEPS["T07"] = lambda do
  units = Reading.pluck(:payload).map { |p| p && p["unit"] }
  per = units.group_by { |u| u }.map { |u, v| { unit: u, n: v.size } }.sort_by { |h| [h[:unit].nil? == IS_PG ? 1 : 0, h[:unit].to_s] }
  { celsius: units.count("C"), per_unit: per }
end

STEPS["T08"] = lambda do
  deleted = Reading.where("recorded_at < ?", NOW - 12 * 3600).delete_all
  { deleted: deleted, left: Reading.count, oldest: ts(Reading.minimum(:recorded_at)) }
end

STEPS["T09"] = lambda do
  DeviceState.upsert_all([{ device_id: 2, last_seen_at: NOW, readings_count: 3, updated_at: NOW }], unique_by: :device_id)
  Device.find(2).destroy!
  { readings: Reading.where(device_id: 2).count, states: DeviceState.where(device_id: 2).count, devices: Device.count }
end

STEPS["T10"] = lambda do
  Reading.transaction do
    (0...6000).map { |n| reading(3, "power", n, 100_000 + n) }.each_slice(1000) { |s| Reading.insert_all!(s) }
  end
  { rows: Reading.where(metric: "power").count }
end

STEPS["T11"] = lambda do
  before = Reading.count
  rows = (0...50).map { |n| reading(1, "temp", n, 20_000 + n) }
  rows << { device_id: 1, metric: "temp", value: BigDecimal(1), recorded_at: NOW, payload: nil, created_at: NOW }
  err = begin
    Reading.transaction { Reading.insert_all!(rows) }
    nil
  rescue ActiveRecord::RecordNotUnique
    "unique_violation"
  end
  { error: err, before: before, after: Reading.count }
end

STEPS["T12"] = lambda do
  key = %i[device_id metric recorded_at]
  row = ->(at) { { device_id: 1, metric: "temp", value: BigDecimal(9), recorded_at: at, payload: nil, created_at: NOW } }
  a = Reading.insert_all([row.(NOW)], unique_by: key, returning: %w[recorded_at]).to_a
  b = Reading.insert_all([row.(NOW + 86_400)], unique_by: key, returning: %w[recorded_at]).to_a
  stored = Reading.where(device_id: 1, metric: "temp", recorded_at: NOW).first
  { conflict_returned: !a.empty?, fresh_returned: b.empty? ? nil : ts(Time.parse(b[0]["recorded_at"].to_s + (b[0]["recorded_at"].is_a?(String) && !b[0]["recorded_at"].end_with?("Z") ? " UTC" : ""))), stored_value: stored && dec(stored.value, 3) }
end

STEPS["T13"] = lambda do
  rows = Reading.where(device_id: 3, metric: "temp").order(:recorded_at).limit(6).to_a
  prev = nil
  rows.map do |r|
    h = { device: r.device_id, metric: r.metric, at: ts(r.recorded_at), value: dec(r.value, 3),
          delta: prev.nil? ? nil : dec(r.value - prev, 3) }
    prev = r.value
    h
  end
end

STEPS["T14"] = lambda do
  since = NOW - 3600
  Device.order(:serial).map { |d| { serial: d.serial, recent: d.readings.where("recorded_at >= ?", since).count } }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
