# Booking, ActiveRecord side. `ruby run.rb <sqlite-path> [B01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "date"
require "tzinfo"

NOW = 1_772_809_200
GRID = 900

path, *wanted = ARGV
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: path, timeout: 5000, pool: 40)
ActiveRecord::Base.connection.execute("PRAGMA foreign_keys = ON")
ActiveRecord::Base.connection.execute("PRAGMA busy_timeout = 5000")

# Every timestamp a step writes equals NOW exactly.
module FrozenNow
  def current_time_from_proper_timezone
    Time.at(NOW).utc
  end
end
ActiveRecord::Base.singleton_class.prepend(FrozenNow)

class Location < ActiveRecord::Base; end
class Resource < ActiveRecord::Base; end
class Service < ActiveRecord::Base; end
class WeeklyHour < ActiveRecord::Base; end
class Closure < ActiveRecord::Base; end
class Customer < ActiveRecord::Base; end
class Series < ActiveRecord::Base
  self.table_name = "series"
  self.inheritance_column = nil
end
class Booking < ActiveRecord::Base; end
class BookingSlot < ActiveRecord::Base
  self.primary_key = %w[resource_id slot_start]
end
class WaitlistEntry < ActiveRecord::Base
  self.table_name = "waitlist_entries"
end

# ---- T-rules ------------------------------------------------------------------------------
ZONES = Hash.new { |h, k| h[k] = TZInfo::Timezone.get(k) }

def off(zone, utc)
  ZONES[zone].period_for_utc(Time.at(utc).utc).utc_total_offset
end

def naive_secs(date, secs_of_day)
  Time.utc(date.year, date.month, date.day).to_i + secs_of_day
end

# T2 as one algorithm for both languages.
def t2(zone, date, secs_of_day)
  l = naive_secs(date, secs_of_day)
  oa = off(zone, l - 86_400)
  ob = off(zone, l + 86_400)
  valid = [oa, ob].select { |o| off(zone, l - o) == o }
  valid.empty? ? l - oa : l - valid.max
end

def fmt_off(secs)
  sign = secs < 0 ? "-" : "+"
  a = secs.abs
  format("%s%02d:%02d", sign, a / 3600, a % 3600 / 60)
end

def t10(zone, utc)
  o = off(zone, utc)
  Time.at(utc + o).utc.strftime("%Y-%m-%dT%H:%M:%S") + fmt_off(o)
end

def out_ts(utc)
  Time.at(utc).utc.strftime("%Y-%m-%dT%H:%M:%S.000000Z")
end

def tod(t) # a `time` column value -> seconds of day
  t.hour * 3600 + t.min * 60 + t.sec
end

def hms(sec)
  format("%02d:%02d:%02d", sec / 3600, sec % 3600 / 60, sec % 60)
end

def money(d)
  format("%.2f", d)
end

LIVE = %w[held confirmed completed no_show].freeze

# SQLite stores instants as text with six fractional digits; a bound Time with zero microseconds
# is quoted without them and would compare wrongly at equality, so raw comparisons bind this text.
def utc_time(secs)
  Time.at(secs).utc.strftime("%Y-%m-%d %H:%M:%S.000000")
end

def stale?(b)
  b.status == "held" && b.hold_expires_at.to_i <= NOW
end

def shape(b, zone)
  {
    external_calendar_id: b.external_calendar_id,
    status: b.status,
    starts_at: out_ts(b.starts_at.to_i),
    ends_at: out_ts(b.ends_at.to_i),
    local_date: b.local_date.to_s,
    local_start: t10(zone, b.starts_at.to_i)
  }
end

def zone_of_resource(res)
  Location.find(res.location_id).time_zone
end

def resource_named(name)
  r = Resource.find_by!(name: name)
  [r, zone_of_resource(r)]
end

def service_named(location_id, name)
  Service.find_by!(location_id: location_id, name: name)
end

def intervals(resource_id, zone, date)
  WeeklyHour.where(resource_id: resource_id, weekday: date.cwday).order(:opens_at).map do |h|
    [t2(zone, date, tod(h.opens_at)), t2(zone, date, tod(h.closes_at))]
  end
end

def closed?(res, date)
  Closure.where(location_id: res.location_id, local_date: date)
         .where("resource_id IS NULL OR resource_id = ?", res.id).exists?
end

def blocking(resource_id, lo, hi)
  buf = Service.pluck(:id, :buffer_minutes).to_h
  rows = Booking.where(resource_id: resource_id)
                .where("starts_at >= ? AND starts_at < ?", utc_time(lo - 86_400), utc_time(hi))
  rows.select { |b| %w[confirmed completed no_show].include?(b.status) || (b.status == "held" && !stale?(b)) }
      .map { |b| [b.starts_at.to_i, b.ends_at.to_i + buf[b.service_id] * 60] }
end

def availability(res, zone, svc, date, only = nil)
  rows = WeeklyHour.where(resource_id: res.id, weekday: date.cwday).order(:opens_at).to_a
  rows = rows.select { |h| tod(h.closes_at) == only } if only
  ivs = rows.map { |h| [t2(zone, date, tod(h.opens_at)), t2(zone, date, tod(h.closes_at))] }
  open_min = ivs.sum { |a, b| (b - a) / 60 }
  return [open_min, []] if ivs.empty? || closed?(res, date)

  busy = blocking(res.id, ivs.map(&:first).min, ivs.map(&:last).max)
  need = (svc.duration_minutes + svc.buffer_minutes) * 60
  out = []
  ivs.each do |a, b|
    t = a
    while t + need <= b
      out << t10(zone, t) if t >= NOW && busy.none? { |s, e| s < t + need && t < e }
      t += GRID
    end
  end
  [open_min, out]
end


def d(y, m, day)
  Date.new(y, m, day)
end

def expand(s)
  iv = s.interval
  out = []
  case s.freq
  when "daily"
    dt = s.starts_on
    while dt <= s.until_on
      out << dt
      dt += iv
    end
  when "weekly"
    dt = s.starts_on + ((s.weekday - s.starts_on.cwday) % 7)
    while dt <= s.until_on
      out << dt
      dt += 7 * iv
    end
  else
    y = s.starts_on.year
    m = s.starts_on.month
    loop do
      if Date.valid_date?(y, m, s.day_of_month)
        dt = Date.new(y, m, s.day_of_month)
        break if dt > s.until_on

        out << dt if dt >= s.starts_on
      elsif Date.new(y, m, 1) > s.until_on
        break
      end
      idx = y * 12 + (m - 1) + iv
      y = idx / 12
      m = idx % 12 + 1
    end
  end
  out
end

STEPS = {}

# ---- reads ----------------------------------------------------------------------------------
STEPS["B01"] = lambda do
  Location.order(:name).map do |l|
    { name: l.name, time_zone: l.time_zone, offset: fmt_off(off(l.time_zone, NOW)) }
  end
end

STEPS["B02"] = lambda do
  r, z = resource_named("NY Chair 1")
  availability(r, z, service_named(r.location_id, "Haircut 45"), d(2026, 3, 9)).last
end

gap = lambda do |date|
  r, z = resource_named("NY Night Desk")
  m, starts = availability(r, z, service_named(r.location_id, "Consult 60"), date)
  { minutes_open: m, starts: starts }
end
STEPS["B03"] = -> { gap.call(d(2026, 3, 8)) }
STEPS["B04"] = -> { gap.call(d(2026, 11, 1)) }

STEPS["B05"] = lambda do
  r, z = resource_named("Lord Howe Studio")
  s = service_named(r.location_id, "Consult 60")
  [d(2026, 4, 5), d(2026, 10, 4)].map do |date|
    m, starts = availability(r, z, s, date, 6 * 3600)
    { date: date.to_s, minutes_open: m, starts: starts }
  end
end

STEPS["B06"] = lambda do
  [
    ["America/New_York", d(2026, 3, 8), 2 * 3600 + 1800], ["America/New_York", d(2026, 11, 1), 3600 + 1800],
    ["Europe/London", d(2026, 3, 29), 3600 + 1800], ["Europe/London", d(2026, 10, 25), 3600 + 1800],
    ["Australia/Lord_Howe", d(2026, 10, 4), 2 * 3600 + 900], ["Australia/Lord_Howe", d(2026, 4, 5), 3600 + 2700],
    ["Pacific/Chatham", d(2026, 9, 27), 3 * 3600], ["Pacific/Chatham", d(2026, 4, 5), 3 * 3600],
    ["Asia/Kolkata", d(2026, 3, 9), 9 * 3600 + 1800], ["America/Sao_Paulo", d(2026, 11, 1), 0]
  ].map do |zn, date, sec|
    t = t2(zn, date, sec)
    { instant: out_ts(t), local: t10(zn, t) }
  end
end

STEPS["B07"] = lambda do
  ny = Location.find_by!(name: "New York")
  z = ny.time_zone
  rids = Resource.where(location_id: ny.id).pluck(:id)
  a = Booking.where(resource_id: rids, local_date: d(2026, 3, 8)).order(:starts_at, :id).pluck(:id)
  lo = utc_time(t2(z, d(2026, 3, 8), 0))
  hi = utc_time(t2(z, d(2026, 3, 9), 0))
  b = Booking.where(resource_id: rids).where("starts_at >= ? AND starts_at < ?", lo, hi).order(:starts_at, :id).pluck(:id)
  { by_column: a, by_range: b, equal: a == b }
end

STEPS["B08"] = lambda do
  r, z = resource_named("NY Chair 1")
  out = {}
  { a: 10 * 3600 + 1800, b: 10 * 3600 + 2700 }.each do |key, from|
    a = utc_time(t2(z, d(2026, 3, 9), from))
    b = utc_time(t2(z, d(2026, 3, 9), 11 * 3600 + 1800))
    rows = Booking.where(resource_id: r.id, status: LIVE)
                  .where("starts_at < ? AND ends_at > ?", b, a).order(:starts_at, :id)
    out[key] = rows.reject { |x| stale?(x) }.map { |x| shape(x, z) }
  end
  out
end

STEPS["B09"] = lambda do
  alice = Customer.find_by!(email: "alice@example.com")
  rows = Booking.where(customer_id: alice.id, status: %w[held confirmed])
                .where("starts_at >= ?", utc_time(NOW)).order(:starts_at, :id)
  res = Resource.pluck(:id, :name).to_h
  rows.map do |b|
    { external_calendar_id: b.external_calendar_id, resource: res[b.resource_id],
      starts_display: t10(alice.time_zone, b.starts_at.to_i) }
  end
end

STEPS["B10"] = lambda do
  ["London Night", "London Room A"].map do |name|
    r, z = resource_named(name)
    ivs = (0...7).flat_map { |i| intervals(r.id, z, d(2026, 3, 23) + i) }
    open = ivs.sum { |a, b| (b - a) / 60 }
    lo = t2(z, d(2026, 3, 23), 0)
    hi = t2(z, d(2026, 3, 30), 0)
    rows = Booking.where(resource_id: r.id, status: LIVE)
                  .where("starts_at >= ? AND starts_at < ?", utc_time(lo - 86_400), utc_time(hi))
    booked = 0
    rows.each do |b|
      s = b.starts_at.to_i
      e = b.ends_at.to_i
      ivs.each do |a, c|
        ov = [e, c].min - [s, a].max
        booked += ov / 60 if ov > 0
      end
    end
    { resource: r.name, open_minutes: open, booked_minutes: booked }
  end
end

STEPS["B11"] = lambda do
  lh = Location.find_by!(name: "Lord Howe")
  rids = Resource.where(location_id: lh.id).pluck(:id)
  rows = Booking.where(resource_id: rids, status: LIVE, local_date: d(2026, 4, 1)..d(2026, 4, 7)).to_a
  (0...7).map do |i|
    date = d(2026, 4, 1) + i
    { date: date.to_s, count: rows.count { |b| b.local_date == date } }
  end
end

def zones_by_resource
  locs = Location.pluck(:id, :time_zone).to_h
  Resource.pluck(:id, :location_id).to_h { |id, l| [id, locs[l]] }
end

STEPS["B12"] = lambda do
  zs = zones_by_resource
  Booking.where(local_date: d(2028, 2, 29)).order(:starts_at, :id).map { |b| shape(b, zs[b.resource_id]) }
end

STEPS["B13"] = lambda do
  s = Series.find_by!(label: "anchor-weekly-ny")
  z = zones_by_resource[s.resource_id]
  booked = Booking.where(series_id: s.id).where.not(status: "cancelled").map { |b| b.starts_at.to_i }
  expand(s).map do |date|
    t = t2(z, date, tod(s.local_start_time))
    { local: t10(z, t), instant: out_ts(t), booked: booked.include?(t) }
  end
end

STEPS["B14"] = -> { expand(Series.find_by!(label: "anchor-monthly-31")).map(&:to_s) }

STEPS["B15"] = lambda do
  k, kz = resource_named("Kolkata Clinic")
  kol = availability(k, kz, service_named(k.location_id, "Consult 60"), d(2026, 3, 14)).last
  sp, sz = resource_named("Sao Paulo Sala")
  sao = availability(sp, sz, service_named(sp.location_id, "Consult 60"), d(2026, 3, 9)).last
  n = Closure.where(location_id: sp.location_id, local_date: d(2026, 3, 9)).count
  { kolkata: kol, sao_paulo: sao, sao_paulo_closures: n }
end

STEPS["B16"] = lambda do
  r, = resource_named("NY Chair 1")
  WaitlistEntry.where(resource_id: r.id, local_date: d(2026, 3, 9)).order(:position).map do |w|
    { position: w.position, email: Customer.find(w.customer_id).email,
      earliest: hms(tod(w.earliest)), latest: hms(tod(w.latest)) }
  end
end

STEPS["B17"] = lambda do
  agg = Hash.new { |h, k| h[k] = [0, 0] }
  Booking.where(status: %w[completed no_show]).pluck(:customer_id, :status).each do |c, st|
    agg[c][0] += 1
    agg[c][1] += 1 if st == "no_show"
  end
  emails = Customer.pluck(:id, :email).to_h
  rows = agg.select { |_, (t, _)| t >= 5 }.map { |c, (t, n)| [100 * n / t, emails[c], t, n] }
  rows.sort_by { |pct, email, _, _| [-pct, email.b] }.first(20).map do |pct, email, t, n|
    { email: email, total: t, no_shows: n, pct: pct }
  end
end

STEPS["B18"] = lambda do
  ny = Location.find_by!(name: "New York")
  rids = Resource.where(location_id: ny.id).pluck(:id)
  hours = Hash.new(0)
  Booking.where(resource_id: rids, status: LIVE, local_date: d(2025, 1, 1)..d(2025, 12, 31)).pluck(:starts_at).each do |t|
    hours[(t.to_i + off(ny.time_zone, t.to_i)) % 86_400 / 3600] += 1
  end
  hours.keys.sort.map { |h| { hour: h, count: hours[h] } }
end

STEPS["B19"] = lambda do
  locs = Location.pluck(:id, :name).to_h
  res = Resource.pluck(:id, :location_id).to_h
  svc = Service.pluck(:id, :name).to_h
  agg = Hash.new { |h, k| h[k] = [0, BigDecimal("0")] }
  Booking.where(status: "completed", local_date: d(2026, 1, 1)..d(2026, 3, 31)).each do |b|
    e = agg[[locs[res[b.resource_id]], svc[b.service_id], b.service_id]]
    e[0] += 1
    e[1] += b.price
  end
  agg.sort_by { |(l, s, id), _| [l.b, s.b, id] }.map do |(l, s, _), (n, sum)|
    { location: l, service: s, bookings: n, revenue: money(sum) }
  end
end

STEPS["B20"] = lambda do
  ldn = Location.find_by!(name: "London")
  rids = Resource.where(location_id: ldn.id).pluck(:id)
  rows = Booking.where(resource_id: rids)
                .where("created_at >= ? AND created_at < ?", utc_time(1_735_689_600), utc_time(1_767_225_600)).to_a
  sum = rows.sum { |b| (b.starts_at.to_i - b.created_at.to_i).div(86_400) }
  n = rows.size
  { bookings: n, avg_days: n.zero? ? 0 : sum.div(n) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
