# Clinic schedule, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [C01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "bigdecimal"

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

# AR quotes a Time with zero microseconds without the fraction; Loco and the seed write six digits
# and text keys compare byte-wise (same shim as booking).
module AlwaysFraction
  def quoted_date(value)
    out = super
    value.respond_to?(:usec) && out !~ /\.\d+\z/ ? "#{out}.000000" : out
  end
end
ActiveRecord::ConnectionAdapters::SQLite3Adapter.prepend(AlwaysFraction) if DIALECT == :sqlite

class Provider < ActiveRecord::Base; end
class Patient < ActiveRecord::Base
  has_many :appointments
end
class Slot < ActiveRecord::Base; end
class Appointment < ActiveRecord::Base
  belongs_to :patient, optional: true
end

def at(day, hhmm)
  Time.utc(*day.split("-").map(&:to_i), *hhmm.split(":").map(&:to_i))
end

def hhmm(t) = t.utc.strftime("%H:%M")
def full(t) = t.utc.strftime("%Y-%m-%d %H:%M")

def overlapping(provider, s, e, except = nil)
  q = Appointment.where(provider_id: provider).where.not(status: "cancelled")
                 .where("starts_at < ?", e).where("ends_at > ?", s)
  q = q.where.not(id: except) if except
  q
end

def free_slots(provider, day)
  start = at(day, "00:00")
  wd = start.wday
  templates = Slot.where(provider_id: provider, weekday: wd).order(:start_min).pluck(:start_min, :end_min)
  taken = Appointment.where(provider_id: provider).where.not(status: "cancelled")
                     .where("starts_at >= ? AND starts_at < ?", start, start + 86_400).pluck(:starts_at).map(&:utc)
  out = []
  templates.each do |a, b|
    m = a
    while m + 30 <= b
      t = start + m * 60
      out << hhmm(t) unless taken.include?(t)
      m += 30
    end
  end
  out
end

def book(provider, mrn, start, minutes)
  fin = start + minutes * 60
  Appointment.transaction do
    p = Provider.find_by(id: provider)
    return { error: "provider_missing" } unless p
    return { error: "provider_inactive" } unless p.active
    pt = Patient.find_by(mrn: mrn)
    return { error: "patient_missing" } unless pt
    from = start.hour * 60 + start.min
    inside = Slot.where(provider_id: provider, weekday: start.wday).where("start_min <= ? AND end_min >= ?", from, from + minutes).count
    return { error: "outside_hours" } if inside.zero?
    return { error: "conflict" } if overlapping(provider, start, fin).count > 0
    a = Appointment.create!(provider_id: provider, patient_id: pt.id, starts_at: start, ends_at: fin,
                            status: "booked", reason: "checkup", cancelled_at: nil, cancel_reason: nil, created_at: NOW)
    { id: a.id }
  end
rescue ActiveRecord::RecordNotUnique
  { error: "unique_violation" }
end

STEPS = {}

STEPS["C01"] = lambda do
  Appointment.joins(:patient).where(provider_id: 1).where("appointments.starts_at >= ? AND appointments.starts_at < ?", at("2026-03-04", "00:00"), at("2026-03-05", "00:00"))
             .order("appointments.starts_at").pluck("appointments.starts_at", "patients.mrn", "appointments.status")
             .map { |t, m, s| { at: hhmm(t), mrn: m, status: s } }
end

STEPS["C02"] = lambda do
  [["09:15", "09:45"], ["12:00", "12:30"], ["08:00", "13:00"], ["09:30", "10:00"]].map do |a, b|
    { from: a, to: b, overlaps: overlapping(1, at("2026-03-04", a), at("2026-03-04", b)).count }
  end
end

STEPS["C03"] = lambda do
  free = free_slots(1, "2026-03-04")
  first = free.first || "09:00"
  t = at("2026-03-04", first)
  ok = book(1, "M0001", t, 30)
  again = book(1, "M0002", t, 30)
  half = book(1, "M0003", t + 15 * 60, 30)
  { slot: first, ok: ok, again: again, half: half,
    inactive: book(5, "M0001", at("2026-03-02", "09:00"), 30),
    sunday: book(1, "M0001", at("2026-03-01", "09:00"), 30),
    after_hours: book(1, "M0001", at("2026-03-04", "11:45"), 30),
    no_patient: book(1, "M9999", t, 30),
    live_after: Appointment.where(provider_id: 1).where.not(status: "cancelled").count }
end

def cancel(id)
  Appointment.transaction do
    a = Appointment.find_by(id: id)
    return { error: "not_found" } unless a
    return { error: "conflict" } if a.status == "cancelled"
    a.update!(status: "cancelled", cancelled_at: NOW, cancel_reason: "patient request")
    "cancelled"
  end
end

STEPS["C04"] = lambda do
  a = Appointment.where(provider_id: 1, status: "booked").where("starts_at >= ?", NOW).order(:starts_at, :id).first
  first = cancel(a.id)
  second = cancel(a.id)
  missing = cancel(999_999)
  rebook = book(1, "M0001", a.starts_at.utc, 30)
  { slot: full(a.starts_at), first: first, second: second, missing: missing, rebook: rebook }
end

STEPS["C05"] = lambda do
  live = Appointment.where(status: "booked").where("starts_at >= ?", NOW).order(:id).first
  attempt = lambda do |&blk|
    ActiveRecord::Base.transaction(requires_new: true) { blk.call }
    "created"
  rescue ActiveRecord::NotNullViolation then { error: "not_null_violation" }
  rescue ActiveRecord::CheckViolation then { error: "check_violation" }
  rescue ActiveRecord::RecordNotUnique then { error: "unique_violation" }
  rescue ActiveRecord::InvalidForeignKey then { error: "foreign_key_violation" }
  end
  mk = lambda do |provider, patient, s, e, status, cancelled|
    Appointment.create!(provider_id: provider, patient_id: patient, starts_at: s, ends_at: e, status: status,
                        reason: nil, cancelled_at: cancelled ? NOW : nil, cancel_reason: nil, created_at: NOW)
  end
  {
    same_start: attempt.call { mk.call(live.provider_id, 1, live.starts_at, live.ends_at, "booked", false) },
    cancelled_twin: attempt.call { mk.call(live.provider_id, 1, live.starts_at, live.ends_at, "cancelled", true) },
    bad_span: attempt.call { mk.call(2, 1, live.ends_at, live.starts_at, "booked", false) },
    bad_status: attempt.call { mk.call(2, 1, at("2026-03-02", "09:00"), at("2026-03-02", "09:30"), "bogus", false) },
    orphan: attempt.call { mk.call(2, 9999, at("2026-03-02", "09:00"), at("2026-03-02", "09:30"), "booked", false) },
  }
end

STEPS["C06"] = lambda do
  Appointment.group(:status).order(:status).count.map { |s, n| { status: s, n: n } }
end

STEPS["C07"] = lambda do
  rows = Appointment.joins("JOIN providers ON providers.id = appointments.provider_id")
                    .where(status: %w[booked completed]).group("providers.name")
                    .having("COUNT(appointments.id) >= 10").count
  rows.sort_by { |p, n| [-n, p] }.map { |p, n| { provider: p, visits: n } }
end

STEPS["C08"] = lambda do
  Patient.where.not(id: Appointment.select(:patient_id)).order(:mrn).pluck(:mrn)
end

STEPS["C09"] = lambda do
  swept = Appointment.where(status: "booked").where("starts_at < ?", NOW).update_all(status: "no_show")
  { swept: swept, left: Appointment.where(status: "booked").where("starts_at < ?", NOW).count,
    no_show: Appointment.where(status: "no_show").count }
end

STEPS["C10"] = lambda do
  [["2026-03-04", 1], ["2026-03-04", 2], ["2026-03-04", 5], ["2026-03-03", 2], ["2026-03-03", 1]].map do |day, p|
    { day: day, provider: p, free: free_slots(p, day) }
  end
end

STEPS["C11"] = lambda do
  month = IS_PG ? "EXTRACT(MONTH FROM starts_at)::int" : "CAST(strftime('%m', starts_at) AS INTEGER)"
  Appointment.where.not(status: "cancelled").group(Arel.sql(month)).order(Arel.sql(month)).count.map { |m, n| { month: m.to_i, n: n } }
end

STEPS["C12"] = lambda do
  [["M0005", "Renamed Five"], ["M0500", "Brand New"]].each do |mrn, name|
    Patient.upsert_all([{ mrn: mrn, name: name, email: nil, born_on: Date.new(1990, 1, 1), created_at: NOW, updated_at: NOW }],
                       unique_by: :mrn, update_only: %i[name updated_at], record_timestamps: false)
  end
  { names: Patient.where(mrn: %w[M0005 M0500]).order(:mrn).pluck(:name), patients: Patient.count }
end

STEPS["C13"] = lambda do
  rows = Appointment.where(provider_id: 1).where.not(status: "cancelled").where("starts_at >= ?", NOW)
                    .order(:starts_at, :id).limit(5).pluck(:id, :starts_at)
  rows.each_with_index.map { |(id, t), i| { id: id, at: full(t), pos: i + 1 } }
end

def reschedule(id, start)
  Appointment.transaction do
    a = Appointment.find_by(id: id)
    return { error: "not_found" } unless a
    fin = start + (a.ends_at - a.starts_at)
    return { error: "conflict" } if overlapping(a.provider_id, start, fin, id).count > 0
    a.update!(starts_at: start, ends_at: fin)
    "moved"
  end
end

STEPS["C14"] = lambda do
  mine = Appointment.where(provider_id: 2, status: "booked").where("starts_at >= ?", at("2026-03-02", "00:00"))
                    .order(:starts_at, :id).limit(2).to_a
  a, b = mine
  free = free_slots(2, "2026-03-06")
  target = free.first || "09:00"
  { to_free: reschedule(a.id, at("2026-03-06", target)), target: target,
    shift_15: reschedule(b.id, b.starts_at.utc + 15 * 60),
    onto_other: reschedule(b.id, at("2026-03-06", target)),
    missing: reschedule(999_999, NOW) }
end

STEPS["C15"] = lambda do
  %w[2026-03-02 2026-03-03 2026-03-04 2026-03-05 2026-03-06].map do |day|
    { day: day, p2: free_slots(2, day).size, p4: free_slots(4, day).size }
  end
end

STEPS["C16"] = lambda do
  attempt = lambda do |&blk|
    ActiveRecord::Base.transaction(requires_new: true) { blk.call }
    "deleted"
  rescue ActiveRecord::InvalidForeignKey then { error: "foreign_key_violation" }
  end
  blocked = attempt.call { Patient.find(1).destroy! }
  idle = Patient.create!(mrn: "M0900", name: "Idle", email: nil, born_on: Date.new(1980, 5, 5), created_at: NOW, updated_at: NOW)
  gone = attempt.call { idle.destroy! }
  prov = attempt.call { Provider.find(1).destroy! }
  { patient_with_visits: blocked, idle_patient: gone, provider_with_slots: prov, patients: Patient.count }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
