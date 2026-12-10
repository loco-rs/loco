# Payroll, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [P01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "bigdecimal"
require "bigdecimal/util"
require "date"

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres
BUSY_ERROR = IS_PG ? ActiveRecord::LockWaitTimeout : SQLite3::BusyException

# AR quotes a Time with zero microseconds without the fraction; Loco and the seed write six digits
# and text keys compare byte-wise (same shim as booking).
module AlwaysFraction
  def quoted_date(value)
    out = super
    value.respond_to?(:usec) && out !~ /\.\d+\z/ ? "#{out}.000000" : out
  end
end
ActiveRecord::ConnectionAdapters::SQLite3Adapter.prepend(AlwaysFraction) if DIALECT == :sqlite

class Employee < ActiveRecord::Base; end
class PayPeriod < ActiveRecord::Base; end
class Timesheet < ActiveRecord::Base; end
class Deduction < ActiveRecord::Base; end
class Adjustment < ActiveRecord::Base; end
class Payslip < ActiveRecord::Base; end

STEPS = {}

class Abort < StandardError
  attr_reader :label
  def initialize(label) = (@label = label; super(label))
end

# Exact decimal string at `scale`, half away from zero (CONVENTIONS section 2).
def dec(x, scale)
  r = x.to_d.round(scale, :half_up)
  r = BigDecimal("0") if r.zero?
  int, frac = r.to_s("F").split(".")
  scale.zero? ? int : "#{int}.#{(frac || '').ljust(scale, '0')}"
end

def r2(x) = x.to_d.round(2, :half_up)

def err_label(e)
  case e
  when Abort then e.label
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::NotNullViolation then "not_null_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::CheckViolation then "check_violation"
  when ActiveRecord::StatementInvalid
    raise e unless e.message.include?("CHECK constraint failed")
    "check_violation"
  else raise e
  end
end

def guarded
  yield
rescue StandardError => e
  { error: err_label(e) }
end

Calc = Struct.new(:hours, :gross, :deducted, :net)

# One employee's pay for one period (see the SPEC): nil when there is nothing to pay.
def compute(e, period)
  hs = Timesheet.where(employee_id: e.id, period_id: period, approved: true).order(:worked_on).pluck(:hours)
  retro = Adjustment.where(employee_id: e.id, apply_period_id: period).pluck(:hours_delta)
  return nil if hs.empty? && retro.empty?
  deds = Deduction.where(employee_id: e.id).order(:code).pluck(:kind, :amount)
  eight = BigDecimal("8")
  reg = BigDecimal("0")
  ot = BigDecimal("0")
  hs.each do |h|
    reg += [h, eight].min
    ot += [h - eight, BigDecimal("0")].max
  end
  retro_sum = retro.sum(BigDecimal("0"))
  rate = e.hourly_rate
  gross = r2(reg * rate + ot * rate * BigDecimal("1.5") + retro_sum * rate)
  deducted = deds.sum(BigDecimal("0")) { |k, a| k == "flat" ? r2(a) : r2(gross * a / 100) }
  Calc.new(reg + ot + retro_sum, gross, deducted, gross - deducted)
end

def close_period(pid)
  res = ActiveRecord::Base.transaction do
    p = PayPeriod.lock.find_by(id: pid) or raise Abort, "period_missing"
    raise Abort, "already_closed" if p.status == "closed"
    n = 0
    gross = BigDecimal("0")
    net = BigDecimal("0")
    Employee.where(active: true).order(:id).each do |e|
      c = compute(e, pid) or next
      Payslip.create!(employee_id: e.id, period_id: pid, gross: c.gross, deducted: c.deducted, net: c.net, created_at: NOW)
      n += 1
      gross += c.gross
      net += c.net
    end
    p.update!(status: "closed", closed_at: NOW)
    [n, gross, net]
  end
  { payslips: res[0], gross: dec(res[1], 2), net: dec(res[2], 2) }
rescue StandardError => e
  { error: err_label(e) }
end

STEPS["P01"] = lambda do
  by_dept = Employee.group(:dept).order(:dept).count.map { |d, n| { dept: d, n: n } }
  { by_dept: by_dept, inactive: Employee.where(active: false).order(:code).pluck(:code) }
end

STEPS["P02"] = lambda do
  Employee.where("id <= 8").order(:id).map do |e|
    c = compute(e, 3)
    { code: e.code, hours: dec(c.hours, 2), gross: dec(c.gross, 2), deducted: dec(c.deducted, 2), net: dec(c.net, 2) }
  end
end

STEPS["P03"] = lambda do
  raise_ = Employee.where("id <= 8").order(:id).pluck(:code, :hourly_rate).map do |c, r|
    { code: c, rate: dec(r * BigDecimal("1.15"), 2) }
  end
  { raise: raise_, rate_sum: dec(Employee.sum(:hourly_rate), 2) }
end

STEPS["P04"] = lambda do
  first = close_period(3)
  again = close_period(3)
  p = PayPeriod.find(3)
  retro = Payslip.where(period_id: 3, employee_id: [2, 3, 5]).order(:employee_id).pluck(:employee_id, :gross)
  { first: first, again: again, status: p.status, closed: !p.closed_at.nil?,
    retro: retro.map { |e, g| { employee: e, gross: dec(g, 2) } } }
end

# n threads released together by a start latch.
def concurrently(n)
  latch = Queue.new
  threads = (0...n).map do
    Thread.new do
      latch.pop
      ActiveRecord::Base.connection_pool.with_connection { yield }
    end
  end
  n.times { latch << true }
  threads.map(&:value)
end

STEPS["P05"] = lambda do
  all = concurrently(4) { close_period(4) }
  winners = all.reject { |v| v.key?(:error) }
  losers = all.select { |v| v.key?(:error) }.map { |v| v[:error] }.sort
  { winners: winners.size, losers: losers, payslips: Payslip.where(period_id: 4).count, result: winners.first }
end

def add_timesheet(emp, period, worked_on, hours)
  ActiveRecord::Base.transaction do
    p = PayPeriod.lock.find_by(id: period) or raise Abort, "period_missing"
    raise Abort, "period_closed" if p.status == "closed"
    Timesheet.create!(employee_id: emp, period_id: period, worked_on: Date.parse(worked_on), hours: hours, approved: true)
  end
  "created"
rescue StandardError => e
  { error: err_label(e) }
end

STEPS["P06"] = lambda do
  { ok: add_timesheet(1, 5, "2026-02-07", BigDecimal("6.5")),
    duplicate: add_timesheet(1, 5, "2026-02-07", BigDecimal("4")),
    too_long: add_timesheet(1, 5, "2026-02-08", BigDecimal("25")),
    no_employee: add_timesheet(999, 5, "2026-02-08", BigDecimal("4")),
    closed: add_timesheet(1, 1, "2025-12-10", BigDecimal("4")),
    no_period: add_timesheet(1, 99, "2026-02-08", BigDecimal("4")) }
end

def retro(emp, source, delta)
  r = ActiveRecord::Base.transaction do
    src = PayPeriod.find(source)
    raise Abort, "not_closed" unless src.status == "closed"
    target = PayPeriod.where(status: "open").where("starts_on > ?", src.ends_on).order(:starts_on).first or raise Abort, "no_open_period"
    Adjustment.create!(employee_id: emp, source_period_id: source, apply_period_id: target.id, hours_delta: delta, note: "correction")
    c = compute(Employee.find(emp), target.id)
    [target.label, c.gross, c.net]
  end
  { applied_in: r[0], gross: dec(r[1], 2), net: dec(r[2], 2) }
rescue StandardError => e
  { error: err_label(e) }
end

STEPS["P07"] = lambda do
  before = compute(Employee.find(1), 3)
  { before: dec(before.gross, 2),
    closed_source: retro(1, 1, BigDecimal("2.25")),
    negative: retro(1, 2, BigDecimal("-1.75")),
    open_source: retro(1, 6, BigDecimal("1")),
    adjustments: Adjustment.count }
end

STEPS["P08"] = lambda do
  tree = <<~SQL
    WITH RECURSIVE org_node(id, depth) AS (
      SELECT id, 0 FROM employees WHERE id = 1
      UNION ALL
      SELECT e.id, o.depth + 1 FROM org_node o JOIN employees e ON e.manager_id = o.id
    )
  SQL
  sel = lambda do |sql|
    ActiveRecord::Base.connection.select_rows(tree + sql)
  end
  heads = sel.call("SELECT depth, COUNT(*) FROM org_node GROUP BY depth ORDER BY depth")
  net = sel.call("SELECT o.depth, COUNT(p.id), SUM(p.net) FROM org_node o JOIN payslips p ON p.employee_id = o.id AND p.period_id = 2 GROUP BY o.depth ORDER BY o.depth")
  { headcount: heads.map { |d, n| { depth: d.to_i, n: n.to_i } },
    net: net.map { |d, n, s| { depth: d.to_i, slips: n.to_i, net: dec(s.to_d, 2) } } }
end

STEPS["P09"] = lambda do
  (Date.new(2026, 2, 2)..Date.new(2026, 2, 15)).map do |d|
    ts = Timesheet.where(worked_on: d, approved: true)
    { day: d.to_s, entries: ts.count, hours: dec(ts.sum(:hours), 2) }
  end
end

STEPS["P10"] = lambda do
  # the named window is written once, as Loco renders it
  rows = Payslip.find_by_sql(<<~SQL)
    SELECT e.dept AS dept, e.code AS code, payslips.net AS net,
           RANK() OVER w AS rk, DENSE_RANK() OVER w AS dr,
           SUM(payslips.net) OVER w AS running, LAG(payslips.net) OVER w AS prev
    FROM payslips JOIN employees e ON e.id = payslips.employee_id
    WHERE payslips.period_id = 2
    WINDOW w AS (PARTITION BY e.dept ORDER BY payslips.net DESC, e.id ASC)
    ORDER BY e.dept, payslips.net DESC, e.id ASC
  SQL
  rows.select { |r| r.rk.to_i <= 2 }.map do |r|
    { dept: r.dept, code: r.code, net: dec(r.net, 2), rank: r.rk.to_i, dense: r.dr.to_i,
      running: dec(r.running, 2), prev: r.prev.nil? ? nil : dec(r.prev, 2) }
  end
end

STEPS["P11"] = lambda do
  by_code = Hash.new(BigDecimal("0"))
  checked = 0
  bad = 0
  Payslip.order(:period_id, :employee_id).each do |s|
    total = BigDecimal("0")
    Deduction.where(employee_id: s.employee_id).each do |d|
      a = d.kind == "flat" ? r2(d.amount) : r2(s.gross * d.amount / 100)
      by_code[d.code] += a
      total += a
    end
    checked += 1
    bad += 1 if r2(s.deducted) != total || r2(s.net) != r2(s.gross) - total
  end
  { checked: checked, mismatched: bad, by_code: by_code.sort.to_h { |k, v| [k, dec(v, 2)] } }
end

STEPS["P12"] = lambda do
  rows = Payslip.find_by_sql(<<~SQL)
    SELECT payslips.employee_id AS emp, pay_periods.label AS label, payslips.net AS net,
           SUM(payslips.net) OVER w AS ytd, LAG(payslips.net) OVER w AS prev
    FROM payslips JOIN pay_periods ON pay_periods.id = payslips.period_id
    WHERE payslips.employee_id <= 3
    WINDOW w AS (PARTITION BY payslips.employee_id ORDER BY pay_periods.starts_on)
    ORDER BY payslips.employee_id, pay_periods.starts_on
  SQL
  rows.map do |r|
    { employee: r.emp.to_i, period: r.label, net: dec(r.net, 2), ytd: dec(r.ytd, 2),
      change: r.prev.nil? ? nil : dec(r.net - r.prev, 2) }
  end
end

STEPS["P13"] = lambda do
  Payslip.create!(employee_id: 2, period_id: 5, gross: 1, deducted: 0, net: 1, created_at: NOW)
  result = close_period(5)
  p = PayPeriod.find(5)
  { result: result, status: p.status, payslips: Payslip.where(period_id: 5).count }
end

STEPS["P14"] = lambda do
  Deduction.where(employee_id: 3, code: "health").update_all(amount: BigDecimal("99999"))
  paid = 0
  skipped = []
  ActiveRecord::Base.transaction do
    p = PayPeriod.lock.find(6)
    Employee.where(active: true).order(:id).each do |e|
      c = compute(e, 6) or next
      begin
        ActiveRecord::Base.transaction(requires_new: true) do
          Payslip.create!(employee_id: e.id, period_id: 6, gross: c.gross, deducted: c.deducted, net: c.net, created_at: NOW)
        end
        paid += 1
      rescue StandardError => er
        skipped << { code: e.code, error: err_label(er) }
      end
    end
    p.update!(status: "closed", closed_at: NOW)
  end
  { paid: paid, skipped: skipped, status: PayPeriod.find(6).status, payslips: Payslip.where(period_id: 6).count }
end

STEPS["P15"] = lambda do
  rows = Payslip.find_by_sql(<<~SQL)
    WITH dept_peak(dept, peak) AS (
      SELECT e.dept, MAX(p.net) FROM payslips p JOIN employees e ON e.id = p.employee_id
      WHERE p.period_id = 2 GROUP BY e.dept
    )
    SELECT dept_peak.dept AS dept, e.code AS code, p.net AS net
    FROM dept_peak JOIN employees e ON e.dept = dept_peak.dept
    JOIN payslips p ON p.employee_id = e.id AND p.period_id = 2 AND p.net = dept_peak.peak
    ORDER BY dept_peak.dept
  SQL
  rows.map { |r| { dept: r.dept, code: r.code, net: dec(r.net, 2) } }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
