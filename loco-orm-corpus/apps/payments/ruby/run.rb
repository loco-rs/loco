# Payments, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [P01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
# Money is computed in plain Ruby over BigDecimal (no shared SQL): the rounding modes are
# BigDecimal's own.
require "active_record"
require "json"
require "bigdecimal"
require "bigdecimal/util"

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Currency < ActiveRecord::Base
  self.primary_key = :code
end
class FxRate < ActiveRecord::Base; end
class Payment < ActiveRecord::Base; end
class Capture < ActiveRecord::Base; end

# Exact decimal string at `scale`, half away from zero (CONVENTIONS section 2).
def dec(x, scale)
  r = x.to_d.round(scale, :half_up)
  r = BigDecimal("0") if r.zero?
  int, frac = r.to_s("F").split(".")
  scale.zero? ? int : "#{int}.#{(frac || '').ljust(scale, '0')}"
end

def odec(x, scale)
  x.nil? ? nil : dec(x, scale)
end

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::CheckViolation then "check_violation"
  else "#{e.class}:#{e.message}"
  end
end

def capture_label
  yield
  nil
rescue StandardError => e
  label(e)
end

def d(s)
  BigDecimal(s)
end

STEPS = {}

def rate_on(cur, date)
  FxRate.find_by(currency: cur, as_of: Date.parse(date))
end

# Payments with their 02-27 rate, by reference.
def priced
  Payment.order(:reference).map { |p| [p, rate_on(p.currency, "2026-02-27")] }
end

STEPS["P01"] = lambda do
  Payment.all.group_by(&:currency).sort.map do |cur, ps|
    amts = ps.map(&:amount)
    [cur, ps.size, dec(amts.sum, 4), dec(amts.min, 4), dec(amts.max, 4), dec(amts.sum / amts.size, 4)]
  end
end

STEPS["P02"] = lambda do
  %w[2026-02-26 2026-02-28 2026-03-01 2026-02-25].to_h do |date|
    newest = FxRate.where("as_of <= ?", Date.parse(date)).order(:currency, as_of: :desc)
                   .group_by(&:currency).sort.map { |cur, rs| [cur, dec(rs.first.usd_per_unit, 8)] }
    [date, newest]
  end
end

STEPS["P03"] = lambda do
  priced.map do |p, r|
    x = p.amount * r.usd_per_unit
    [p.reference, dec(x, 8), dec(x, 2), dec(x.round(2, :half_even), 2), dec(x.round(2, :floor), 2)]
  end
end

STEPS["P04"] = lambda do
  Currency.order(:code).map do |c|
    digits = [c.exponent - 1, 0].max
    rows = Payment.where(currency: c.code).order(:reference).map do |p|
      [p.reference, dec(p.amount, digits), dec(p.amount.round(digits, :half_even), digits),
       dec(p.amount.round(digits, :down), digits)]
    end
    [c.code, rows]
  end
end

STEPS["P05"] = lambda do
  xs = priced.map { |p, r| p.amount * r.usd_per_unit }
  lines = xs.sum { |x| x.round(2, :half_up) }
  whole = xs.sum.round(2, :half_up)
  even = xs.sum { |x| x.round(2, :half_even) }
  { "sum_of_rounded" => dec(lines, 2), "rounded_sum" => dec(whole, 2),
    "sum_of_half_even" => dec(even, 2), "drift" => dec(lines - whole, 2) }
end

def settle(p)
  total = Capture.where(payment_id: p.id).sum(:amount).to_d
  Payment.where(id: p.id).update_all(captured: total)
  total
end

def capture(reference, key, amount)
  p = Payment.find_by!(reference: reference)
  existing = Capture.find_by(idem_key: key)
  return [existing, false] if existing
  c = Capture.create!(payment_id: p.id, idem_key: key, amount: amount, created_at: NOW)
  settle(p)
  [c, true]
end

STEPS["P06"] = lambda do
  a, first = capture("p-001", "k-001", d("40.00"))
  b, replay = capture("p-001", "k-001", d("40.00"))
  _, second = capture("p-001", "k-002", d("35.50"))
  c, retried = capture("p-001", "k-002", d("99.00"))
  p = Payment.find_by!(reference: "p-001")
  { "first_created" => first, "replay_created" => replay, "second_created" => second,
    "retry_created" => retried, "same_row" => a.id == b.id, "retry_amount" => dec(c.amount, 4),
    "captured" => dec(p.captured, 4), "captures" => Capture.where(payment_id: p.id).count }
end

STEPS["P07"] = lambda do
  p = Payment.find_by!(reference: "p-001")
  err = capture_label do
    ActiveRecord::Base.transaction do
      Capture.create!(payment_id: p.id, idem_key: "k-over", amount: d("100.00"), created_at: NOW)
      settle(p)
    end
  end
  p = Payment.find_by!(reference: "p-001")
  { "error" => err, "captured" => dec(p.captured, 4),
    "captures" => Capture.where(payment_id: p.id).count,
    "over_key" => Capture.where(idem_key: "k-over").count }
end

STEPS["P08"] = lambda do
  p = Payment.find_by!(reference: "p-012")
  cents = (p.amount * 100).truncate
  share = cents / 3
  rest = cents - share * 3
  parts = (0..2).map do |i|
    c = i.zero? ? share + rest : share
    row, = capture("p-012", "split-#{i}", BigDecimal(c) / 100)
    dec(row.amount, 4)
  end
  p = Payment.find_by!(reference: "p-012")
  { "parts" => parts, "captured" => dec(p.captured, 4), "whole" => dec(p.amount, 4),
    "exact" => p.captured == p.amount }
end

STEPS["P09"] = lambda do
  Payment.where("captured > 0 AND captured < amount").update_all(status: "partial")
  Payment.where("captured = amount").update_all(status: "captured")
  voided = Payment.where(reference: "p-009", captured: 0).update_all(status: "void")
  rows = Payment.group(:status).order(:status).count.map { |s, n| [s, n] }
  { "voided" => voided, "by_status" => rows }
end

STEPS["P10"] = lambda do
  running = Hash.new(BigDecimal("0"))
  Capture.order(:id).map do |c|
    running[c.payment_id] += c.amount
    [c.payment_id, c.id, dec(c.amount, 4), dec(running[c.payment_id], 4)]
  end
end

STEPS["P11"] = lambda do
  Currency.create!(code: "CHF", exponent: 2)
  Payment.create!(reference: "p-013", merchant: "acme", currency: "CHF", amount: d("10.0000"),
                  captured: 0, status: "authorized", placed_on: Date.parse("2026-02-27"))
  rows = Payment.where(reference: %w[p-001 p-013 p-005]).order(:reference).map do |p|
    r = rate_on(p.currency, "2026-02-27")
    [p.reference, r && odec(p.amount * r.usd_per_unit, 8)]
  end
  unpriced = Payment.all.count { |p| rate_on(p.currency, "2026-02-27").nil? }
  { "rows" => rows, "unpriced" => unpriced }
end

STEPS["P12"] = lambda do
  p = Payment.find_by!(reference: "p-002")
  fk = capture_label { Capture.create!(payment_id: 9999, idem_key: "fk", amount: d("1"), created_at: NOW) }
  zero = capture_label { Capture.create!(payment_id: p.id, idem_key: "zero", amount: d("0"), created_at: NOW) }
  rate = capture_label { FxRate.create!(currency: "EUR", as_of: Date.parse("2026-02-27"), usd_per_unit: d("1.5")) }
  negative = capture_label { FxRate.create!(currency: "EUR", as_of: Date.parse("2026-03-02"), usd_per_unit: d("-1")) }
  over = capture_label { Payment.where(id: p.id).update_all(captured: d("1000")) }
  { "foreign_key" => fk, "zero_capture" => zero, "duplicate_rate" => rate,
    "negative_rate" => negative, "captured_over_amount" => over }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
