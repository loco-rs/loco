# Billing, ActiveRecord side, written from SPEC.md only. `ruby run.rb <sqlite-path|postgres-url> [B01 ..]`
# prints one {"step","value"} line per step. Loco's migrations own the schema: only models are declared.
require "active_record"
require "json"
require "bigdecimal"
require "date"

ActiveRecord.default_timezone = :utc
path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

NOW = Time.utc(2026, 3, 15, 12, 0, 0)
unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end
class << Time
  def now(**) = NOW.dup
end

def ts(t) = t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
def tm(s) = Time.utc(*s.scan(/\d+/).map(&:to_i)[0, 6], (s[/\.(\d+)/, 1] || "0").ljust(6, "0").to_i)
def dec(d, scale) = d.nil? ? nil : format("%.#{scale}f", BigDecimal(d.to_s).round(scale, half: :up))
def money(d) = dec(d, 2)
def q3(d) = dec(d, 3)
def p4(d) = dec(d, 4)
def cents(d) = (BigDecimal(d.to_s).round(2, half: :up) * 100).to_i
def from_cents(c) = BigDecimal(c) / 100
def round2(d) = BigDecimal(d.to_s).round(2, half: :up)

def prorate(amount, rem, total)
  n = cents(amount) * rem
  q = (2 * n.abs + total) / (2 * total)
  from_cents(n.negative? ? -q : q)
end

def tax_of(sub)
  c = cents(sub)
  q = (2 * c.abs * 825 + 10_000) / 20_000
  from_cents(c.negative? ? -q : q)
end

def line(qty, unit) = round2(BigDecimal(qty.to_s) * BigDecimal(unit.to_s))

class Plan < ActiveRecord::Base; self.locking_column = nil; end
class Tenant < ActiveRecord::Base
  self.locking_column = "lock_version"
  scope :live, -> { where(deleted_at: nil) }
end
class Subscription < ActiveRecord::Base
  self.locking_column = "lock_version"
  belongs_to :plan
end
class Invoice < ActiveRecord::Base; self.locking_column = nil; end
class InvoiceItem < ActiveRecord::Base; self.locking_column = nil; end
class UsageEvent < ActiveRecord::Base; self.locking_column = nil; end
class Payment < ActiveRecord::Base; self.locking_column = nil; end
class Credit < ActiveRecord::Base; self.locking_column = nil; end

class Abort < StandardError
  attr_reader :label
  def initialize(label) = (super(label); @label = label)
end

def err_label(e)
  case e
  when Abort then e.label
  when ActiveRecord::StaleObjectError then "stale"
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::NotNullViolation then "not_null_violation"
  when ActiveRecord::RecordNotFound then "not_found"
  when ActiveRecord::CheckViolation then "check_violation"
  when ActiveRecord::StatementInvalid
    e.message =~ /CHECK constraint failed|violates check constraint/i ? "check_violation" : raise(e)
  else raise e
  end
end

def guarded
  yield
rescue StandardError => e
  { error: err_label(e) }
end

def attempt(&blk)
  blk.call
  "ok"
rescue StandardError => e
  err_label(e)
end

MONTH = ->(y, m) { [Time.utc(y, m, 1), m == 12 ? Time.utc(y + 1, 1, 1) : Time.utc(y, m + 1, 1)] }
FEB = MONTH.call(2026, 2)

def live_slugs = Tenant.live.order(:slug).pluck(:slug)

def usage_in(tenant_id, metric, from, to)
  UsageEvent.where(tenant_id: tenant_id, metric: metric).where("occurred_at >= ? AND occurred_at < ?", from, to)
end

def sum_q(rel) = rel.map { |e| BigDecimal(e.quantity.to_s) }.sum(BigDecimal(0)).round(3, half: :up)

def mrr_rows
  Subscription.where.not(status: "canceled").where(tenant_id: Tenant.live.select(:id)).includes(:plan).to_a
end

def total_mrr = mrr_rows.sum(0) { |s| cents(s.plan.price) }

def item_view(i, keys)
  h = { kind: i.kind, description: i.description, quantity: q3(i.quantity), unit_price: p4(i.unit_price), amount: money(i.amount) }
  h.slice(*keys)
end

def finish_invoice!(inv)
  sub = InvoiceItem.where(tenant_id: inv.tenant_id, invoice_id: inv.id).sum(:amount)
  sub = round2(sub)
  tx = tax_of(sub)
  inv.update!(subtotal: sub, tax: tx, total: sub + tx)
  inv
end

def new_invoice(tenant_id, sub_id, number, status, ps, pe, issued: nil, due: nil)
  Invoice.create!(tenant_id: tenant_id, subscription_id: sub_id, number: number, status: status,
                  period_start: ps, period_end: pe, subtotal: 0, tax: 0, total: 0, amount_paid: 0,
                  issued_at: issued, due_on: due, created_at: NOW)
end

def add_item!(inv, kind, desc, qty, unit, amount)
  InvoiceItem.create!(tenant_id: inv.tenant_id, invoice_id: inv.id, kind: kind, description: desc,
                      quantity: qty, unit_price: unit, amount: amount, created_at: NOW)
end

def settle!(inv)
  paid = round2(Payment.where(tenant_id: inv.tenant_id, invoice_id: inv.id).sum(:amount))
  inv.amount_paid = paid
  inv.status = "paid" if paid == inv.total
  inv.save!
  inv
end

STEPS = {}

STEPS["B01"] = lambda do
  Tenant.live.order(:slug).map do |t|
    s = Subscription.where(tenant_id: t.id).where.not(status: "canceled").first
    { slug: t.slug, name: t.name, status: t.status, plan: s&.plan&.code, seats: s&.seats }
  end
end

STEPS["B02"] = lambda do
  Plan.order(Arel.sql("CASE WHEN usage_unit_price IS NULL THEN 0 ELSE 1 END, usage_unit_price ASC, code ASC")).map do |p|
    { code: p.code, price: money(p.price), usage_unit_price: p.usage_unit_price && p4(p.usage_unit_price),
      included_units: q3(p.included_units), active: p.active }
  end
end

STEPS["B03"] = lambda do
  groups = mrr_rows.group_by { |s| s.plan.code }.map do |code, ss|
    { plan: code, subscriptions: ss.size, seats: ss.sum(&:seats), mrr_c: ss.sum { |s| cents(s.plan.price) } }
  end
  groups.sort_by! { |g| [-g[:mrr_c], g[:plan]] }
  { plans: groups.map { |g| { plan: g[:plan], subscriptions: g[:subscriptions], seats: g[:seats], mrr: money(from_cents(g[:mrr_c])) } },
    total_mrr: money(from_cents(groups.sum { |g| g[:mrr_c] })) }
end

STEPS["B04"] = lambda do
  rows = UsageEvent.where(tenant_id: 1).where("occurred_at >= ? AND occurred_at < ?", *FEB).to_a
  rows.group_by(&:metric).sort.map do |m, es|
    { metric: m, events: es.size, quantity: q3(es.sum(BigDecimal(0)) { |e| BigDecimal(e.quantity.to_s) }),
      first_at: ts(es.map(&:occurred_at).min), last_at: ts(es.map(&:occurred_at).max) }
  end
end

STEPS["B05"] = lambda do
  rows = usage_in(1, "api_calls", Time.utc(2026, 3, 1), Time.utc(2026, 3, 15)).to_a
  run = BigDecimal(0)
  rows.group_by { |e| e.occurred_at.utc.to_date }.sort.map do |day, es|
    s = es.sum(BigDecimal(0)) { |e| BigDecimal(e.quantity.to_s) }.round(3, half: :up)
    run += s
    { day: day.to_s, quantity: q3(s), running: q3(run) }
  end
end

STEPS["B06"] = lambda do
  out = []
  Tenant.live.order(:slug).each do |t|
    sub = Subscription.where(tenant_id: t.id).where.not(status: "canceled").first
    next unless sub
    ev = usage_in(t.id, "api_calls", *FEB).to_a
    next if ev.empty?
    used = sum_q(ev)
    plan = sub.plan
    inc = BigDecimal(plan.included_units.to_s)
    over = [used - inc, 0].max
    amt = plan.usage_unit_price.nil? ? BigDecimal(0) : line(over, plan.usage_unit_price)
    out << { tenant: t.slug, plan: plan.code, used: q3(used), included: q3(inc), overage_units: q3(over), overage_amount: money(amt) }
  end
  out
end

STEPS["B07"] = lambda do
  invs = Invoice.where(status: "open", tenant_id: Tenant.live.select(:id)).to_a
  today = Date.new(2026, 3, 15)
  b = Hash.new { |h, k| h[k] = [0, 0] }
  invs.each do |i|
    key = i.due_on >= today ? "current" : (i.due_on >= Date.new(2026, 2, 13) ? "1-30" : "31+")
    b[key][0] += 1
    b[key][1] += cents(i.total) - cents(i.amount_paid)
  end
  %w[current 1-30 31+].map { |k| { bucket: k, invoices: b[k][0], outstanding: money(from_cents(b[k][1])) } }
end

STEPS["B08"] = lambda do
  inv = Invoice.where(tenant_id: 1).find_by!(number: "INV-1-2026-02")
  items = InvoiceItem.where(tenant_id: 1, invoice_id: inv.id).order(:id).to_a
  sum = round2(InvoiceItem.where(tenant_id: 1, invoice_id: inv.id).sum(:amount))
  { number: inv.number, status: inv.status, issued_at: ts(inv.issued_at), due_on: inv.due_on&.to_s,
    subtotal: money(inv.subtotal), tax: money(inv.tax), total: money(inv.total), amount_paid: money(inv.amount_paid),
    items: items.map { |i| item_view(i, %i[kind description quantity unit_price amount]) },
    items_sum: money(sum), balanced: sum == round2(inv.subtotal),
    payments: Payment.where(tenant_id: 1, invoice_id: inv.id).count }
end

STEPS["B09"] = lambda do
  rows = Credit.where(tenant_id: 1).order(:created_at, :id).to_a
  run = 0
  { rows: rows.map { |c| run += cents(c.amount); { created_at: ts(c.created_at), reason: c.reason, amount: money(c.amount), running: money(from_cents(run)) } },
    balance: money(from_cents(run)) }
end

STEPS["B10"] = lambda do
  base = Invoice.where(tenant_id: 1)
  {
    issued_desc_nulls_first: base.order(Arel.sql("CASE WHEN issued_at IS NULL THEN 0 ELSE 1 END, issued_at DESC, number ASC")).pluck(:number),
    due_asc_nulls_last: base.order(Arel.sql("CASE WHEN due_on IS NULL THEN 1 ELSE 0 END, due_on ASC, number ASC")).pluck(:number),
    issued_asc_nulls_first: base.order(Arel.sql("CASE WHEN issued_at IS NULL THEN 0 ELSE 1 END, issued_at ASC, number ASC")).pluck(:number)
  }
end

STEPS["B11"] = lambda do
  w = [["w1", Time.utc(2026, 2, 28, 23, 59, 59, 999_999), Time.utc(2026, 3, 1)],
       ["w2", Time.utc(2026, 3, 1), Time.utc(2026, 3, 1, 0, 0, 0, 1)],
       ["w3", Time.utc(2026, 3, 1, 0, 0, 0, 1), Time.utc(2026, 3, 1, 0, 0, 0, 2)]]
  windows = w.map do |n, a, b|
    es = usage_in(2, "api_calls", a, b).to_a
    { window: n, events: es.size, quantity: q3(sum_q(es)) }
  end
  around = usage_in(2, "api_calls", Time.utc(2026, 2, 28, 23, 59, 59), Time.utc(2026, 3, 1, 0, 0, 1)).order(:occurred_at, :id)
  { windows: windows, around: around.map { |e| { occurred_at: ts(e.occurred_at), quantity: q3(e.quantity) } } }
end

STEPS["B12"] = lambda do
  Tenant.live.order(:slug).filter_map do |t|
    qs = UsageEvent.where(tenant_id: t.id, metric: "storage_gb").map { |e| BigDecimal(e.quantity.to_s).round(3, half: :up) }
    next if qs.empty?
    { tenant: t.slug, events: qs.size, total: q3(qs.sum(BigDecimal(0))), smallest: q3(qs.min), largest: q3(qs.max) }
  end
end

STEPS["B13"] = lambda do
  pages = []
  cur = nil
  loop do
    rel = Invoice.where(tenant_id: 1).where.not(issued_at: nil)
    rel = rel.where("issued_at < ? OR (issued_at = ? AND id < ?)", cur.issued_at, cur.issued_at, cur.id) if cur
    page = rel.order(issued_at: :desc, id: :desc).limit(2).to_a
    pages << page.map(&:number)
    break if page.empty?
    cur = page.last
  end
  pages
end

STEPS["B14"] = lambda do
  me = 2
  lookup = guarded { Invoice.where(tenant_id: me).find_by!(number: "INV-1-2026-02").number }
  lookup = lookup.is_a?(Hash) ? lookup : lookup
  tenants = InvoiceItem.joins("JOIN invoices ON invoices.id = invoice_items.invoice_id AND invoices.tenant_id = invoice_items.tenant_id")
                       .where(invoices: { tenant_id: me }).distinct.pluck("invoice_items.tenant_id").sort
  { lookup: lookup, invoices: Invoice.where(tenant_id: me).count, item_tenants: tenants,
    foreign_items: InvoiceItem.where(tenant_id: me, invoice_id: 6).count,
    balance: money(round2(Credit.where(tenant_id: me).sum(:amount))), events: UsageEvent.where(tenant_id: me).count }
end

STEPS["B15"] = lambda do
  ActiveRecord::Base.transaction do
    t = Tenant.create!(slug: "newco", name: "NewCo", status: "active", billing_currency: "USD", created_at: NOW, updated_at: NOW)
    plan = Plan.find_by!(code: "starter")
    sub = Subscription.create!(tenant_id: t.id, plan_id: plan.id, status: "active", seats: 4,
                               period_start: Date.new(2026, 3, 15), period_end: Date.new(2026, 3, 31), created_at: NOW, updated_at: NOW)
    inv = new_invoice(t.id, sub.id, "INV-newco-2026-03", "open", Date.new(2026, 3, 15), Date.new(2026, 3, 31), issued: NOW, due: Date.new(2026, 3, 29))
    amt = prorate(plan.price, 17, 31)
    add_item!(inv, "plan", "Starter 2026-03-15..2026-03-31", 1, amt, amt)
    finish_invoice!(inv)
  end
  t = Tenant.live.find_by!(slug: "newco")
  sub = Subscription.where(tenant_id: t.id).first
  inv = Invoice.where(tenant_id: t.id).first
  { tenant: { slug: t.slug, status: t.status, lock_version: t.lock_version },
    subscription: { plan: sub.plan.code, status: sub.status, seats: sub.seats, period_start: sub.period_start.to_s, period_end: sub.period_end.to_s },
    invoice: { number: inv.number, status: inv.status, subtotal: money(inv.subtotal), tax: money(inv.tax), total: money(inv.total),
               due_on: inv.due_on.to_s, issued_at: ts(inv.issued_at) },
    items: InvoiceItem.where(tenant_id: t.id, invoice_id: inv.id).order(:id).map { |i| item_view(i, %i[kind description quantity unit_price amount]) } }
end

STEPS["B16"] = lambda do
  ActiveRecord::Base.transaction do
    sub = Subscription.where(tenant_id: 1).find(1)
    old_plan = sub.plan
    new_plan = Plan.find_by!(code: "scale")
    sub.update!(plan_id: new_plan.id)
    inv = new_invoice(1, sub.id, "INV-1-2026-03-P1", "open", Date.new(2026, 3, 15), Date.new(2026, 3, 31), issued: NOW, due: Date.new(2026, 3, 29))
    a = -prorate(old_plan.price, 17, 31)
    b = prorate(new_plan.price, 17, 31)
    add_item!(inv, "proration", "Credit unused Pro", 1, a, a)
    add_item!(inv, "proration", "Charge Scale", 1, b, b)
    finish_invoice!(inv)
  end
  sub = Subscription.where(tenant_id: 1).find(1)
  inv = Invoice.where(tenant_id: 1).find_by!(number: "INV-1-2026-03-P1")
  { subscription: { plan: sub.plan.code, lock_version: sub.lock_version },
    invoice: { number: inv.number, subtotal: money(inv.subtotal), tax: money(inv.tax), total: money(inv.total), status: inv.status },
    items: InvoiceItem.where(tenant_id: 1, invoice_id: inv.id).order(:id).map { |i| item_view(i, %i[kind description amount]) } }
end

STEPS["B17"] = lambda do
  credit = nil
  ActiveRecord::Base.transaction do
    sub = Subscription.where(tenant_id: 2).find(2)
    old = sub.plan
    sub.update!(plan_id: Plan.find_by!(code: "free").id)
    credit = prorate(old.price, 22, 31)
    Credit.create!(tenant_id: 2, amount: credit, reason: "downgrade-proration", created_at: NOW)
  end
  sub = Subscription.where(tenant_id: 2).find(2)
  { plan: sub.plan.code, lock_version: sub.lock_version, credit_added: money(credit),
    balance: money(round2(Credit.where(tenant_id: 2).sum(:amount))),
    invoices_created: Invoice.where(tenant_id: 2, created_at: NOW).count }
end

STEPS["B18"] = lambda do
  specs = [[10, "0.0125"], [3, "0.0050"], [-10, "0.0125"], [7, "0.0050"], [1, "0.0049"], [2.5, "0.0150"]]
  inv = nil
  ActiveRecord::Base.transaction do
    inv = new_invoice(1, nil, "INV-1-TIES", "draft", Date.new(2026, 3, 1), Date.new(2026, 3, 31))
    specs.each { |q, u| add_item!(inv, "usage", "Ties", BigDecimal(q.to_s), BigDecimal(u), line(BigDecimal(q.to_s), BigDecimal(u))) }
    finish_invoice!(inv)
  end
  items = InvoiceItem.where(tenant_id: 1, invoice_id: inv.id).order(:id)
  inv.reload
  { items: items.map { |i| { quantity: q3(i.quantity), unit_price: p4(i.unit_price), amount: money(i.amount) } },
    positive: money(round2(items.where("amount > 0").sum(:amount))), negative: money(round2(items.where("amount < 0").sum(:amount))),
    subtotal: money(inv.subtotal), tax: money(inv.tax), total: money(inv.total) }
end

STEPS["B19"] = lambda do
  results = []
  ActiveRecord::Base.transaction do
    [["k-new-1", "10.000"], ["k-existing", "5.000"], ["k-new-2", "2.500"], ["k-new-1", "1.000"]].each do |key, q|
      outcome = attempt do
        ActiveRecord::Base.transaction(requires_new: true) do
          UsageEvent.create!(tenant_id: 1, subscription_id: 1, metric: "api_calls", quantity: BigDecimal(q), occurred_at: NOW, idempotency_key: key)
        end
      end
      results << { key: key, outcome: outcome }
    end
  end
  stored = UsageEvent.where(tenant_id: 1).where("idempotency_key LIKE 'k-%'").order(:idempotency_key).to_a
  { results: results, stored: stored.map { |e| { key: e.idempotency_key, quantity: q3(e.quantity) } }, total: q3(sum_q(stored)) }
end

STEPS["B20"] = lambda do
  plan = Plan.find_by!(code: "starter")
  used = sum_q(usage_in(2, "api_calls", *FEB))
  over = [used - BigDecimal(plan.included_units.to_s), 0].max
  inv = nil
  ActiveRecord::Base.transaction do
    inv = new_invoice(2, 2, "INV-2-2026-02-U", "open", Date.new(2026, 2, 1), Date.new(2026, 2, 28), issued: NOW, due: Date.new(2026, 3, 29))
    add_item!(inv, "usage", "API calls overage 2026-02", over, plan.usage_unit_price, line(over, plan.usage_unit_price)) if over > 0
    finish_invoice!(inv)
  end
  inv.reload
  { used: q3(used), overage_units: q3(over),
    invoice: { number: inv.number, status: inv.status, subtotal: money(inv.subtotal), tax: money(inv.tax), total: money(inv.total) },
    items: InvoiceItem.where(tenant_id: 2, invoice_id: inv.id).order(:id).map { |i| item_view(i, %i[description quantity unit_price amount]) } }
end

STEPS["B21"] = lambda do
  [20, "11.39"].map do |amt|
    ActiveRecord::Base.transaction do
      inv = Invoice.where(tenant_id: 3).find_by!(number: "INV-3-2026-02")
      Payment.create!(tenant_id: 3, invoice_id: inv.id, amount: BigDecimal(amt.to_s), method: "card", received_at: NOW, created_at: NOW)
      settle!(inv)
    end
    inv = Invoice.where(tenant_id: 3).find_by!(number: "INV-3-2026-02")
    { status: inv.status, amount_paid: money(inv.amount_paid), outstanding: money(inv.total - inv.amount_paid),
      payments: Payment.where(tenant_id: 3, invoice_id: inv.id).count }
  end
end

STEPS["B22"] = lambda do
  inv = -> { Invoice.where(tenant_id: 3).find_by!(number: "INV-3-2026-02") }
  cases = {
    "overpay" => -> { inv.call.update!(amount_paid: BigDecimal("99999.00")) },
    "zero_payment" => -> { Payment.create!(tenant_id: 3, invoice_id: inv.call.id, amount: 0, method: "card", received_at: NOW, created_at: NOW) },
    "negative_usage" => -> { UsageEvent.create!(tenant_id: 1, subscription_id: 1, metric: "api_calls", quantity: BigDecimal("-1.000"), occurred_at: NOW) },
    "zero_seats" => -> { Subscription.where(tenant_id: 1).find(1).update!(seats: 0) },
    "negative_price" => -> { Plan.find(2).update!(price: BigDecimal("-1.00")) },
    "bad_status" => -> { Tenant.find(3).update!(status: "broken") }
  }
  cases.map { |n, f| { case: n, error: attempt { ActiveRecord::Base.transaction { f.call } } } }
end

STEPS["B23"] = lambda do
  applied = 2.times.map do
    ActiveRecord::Base.transaction do
      inv = Invoice.where(tenant_id: 1).find_by!(number: "INV-1-2026-02")
      bal = round2(Credit.where(tenant_id: 1).sum(:amount))
      due = inv.total - inv.amount_paid
      ap = [bal, due].min
      if ap > 0
        Credit.create!(tenant_id: 1, amount: -ap, reason: "applied:INV-1-2026-02", created_at: NOW)
        Payment.create!(tenant_id: 1, invoice_id: inv.id, amount: ap, method: "credit", received_at: NOW, created_at: NOW)
        inv.amount_paid = round2(Payment.where(tenant_id: 1, invoice_id: inv.id).sum(:amount))
        inv.save!
        money(ap)
      else
        money(0)
      end
    end
  end
  inv = Invoice.where(tenant_id: 1).find_by!(number: "INV-1-2026-02")
  { applied: applied, balance: money(round2(Credit.where(tenant_id: 1).sum(:amount))),
    amount_paid: money(inv.amount_paid), outstanding: money(inv.total - inv.amount_paid) }
end

STEPS["B24"] = lambda do
  mk_sub = ->(status) { Subscription.create!(tenant_id: 1, plan_id: 2, status: status, seats: 1, period_start: Date.new(2026, 3, 15),
                                              period_end: Date.new(2026, 3, 31), canceled_at: status == "canceled" ? NOW : nil, created_at: NOW, updated_at: NOW) }
  cases = {
    "second_live_subscription" => -> { mk_sub.call("active") },
    "second_canceled_subscription" => -> { mk_sub.call("canceled") },
    "duplicate_number" => -> { new_invoice(1, nil, "INV-1-2026-02", "draft", Date.new(2026, 3, 1), Date.new(2026, 3, 31)) },
    "same_number_other_tenant" => -> { new_invoice(2, nil, "INV-1-2026-02", "draft", Date.new(2026, 3, 1), Date.new(2026, 3, 31)) },
    "duplicate_slug" => -> { Tenant.create!(slug: "acme", name: "Dup", status: "active", billing_currency: "USD", created_at: NOW, updated_at: NOW) },
    "deleted_slug" => -> { Tenant.create!(slug: "umbrella", name: "Dup", status: "active", billing_currency: "USD", created_at: NOW, updated_at: NOW) }
  }
  cases.map { |n, f| { case: n, result: attempt { ActiveRecord::Base.transaction { f.call } } } }
end

STEPS["B25"] = lambda do
  cases = {
    "payment_missing_invoice" => -> { Payment.create!(tenant_id: 1, invoice_id: 99_999, amount: 1, method: "card", received_at: NOW, created_at: NOW) },
    "subscription_missing_plan" => -> { Subscription.create!(tenant_id: 1, plan_id: 999, status: "canceled", seats: 1, period_start: Date.new(2026, 3, 1), period_end: Date.new(2026, 3, 31), created_at: NOW, updated_at: NOW) },
    "delete_plan_in_use" => -> { Plan.where(id: 3).delete_all },
    "delete_tenant_in_use" => -> { Tenant.where(id: 1).delete_all },
    "item_foreign_invoice" => -> { InvoiceItem.create!(tenant_id: 2, invoice_id: 6, kind: "adjustment", description: "x", quantity: 1, unit_price: 1, amount: 1, created_at: NOW) }
  }
  cases.map { |n, f| { case: n, error: attempt { ActiveRecord::Base.transaction { f.call } } } }
end

STEPS["B26"] = lambda do
  a = Tenant.find(2)
  b = Tenant.find(2)
  first = guarded_ok = (attempt { a.update!(name: "Globex Inc") })
  second = attempt { b.update!(status: "suspended") }
  retry_ = attempt { Tenant.find(2).update!(status: "suspended") }
  wrap = ->(l) { l == "ok" ? "ok" : { error: l } }
  t = Tenant.find(2)
  { first: wrap.(first), second: wrap.(second), retry: wrap.(retry_), name: t.name, status: t.status, lock_version: t.lock_version }
end

STEPS["B27"] = lambda do
  canceled = voided = 0
  ActiveRecord::Base.transaction do
    t = Tenant.live.find(5)
    t.update!(deleted_at: NOW, updated_at: NOW)
    canceled = Subscription.where(tenant_id: 5).where.not(status: "canceled").update_all(status: "canceled", canceled_at: NOW, updated_at: NOW)
    voided = Invoice.where(tenant_id: 5, status: %w[draft open]).update_all(status: "void")
  end
  t = Tenant.find(5)
  lookup = guarded { Tenant.live.find_by!(slug: "hooli").slug }
  { live: live_slugs, lookup: lookup, deleted_at: ts(t.deleted_at), lock_version: t.lock_version,
    canceled: canceled, voided: voided,
    children: { invoices: Invoice.where(tenant_id: 5).count, items: InvoiceItem.where(tenant_id: 5).count, usage_events: UsageEvent.where(tenant_id: 5).count },
    mrr: money(from_cents(total_mrr)) }
end

STEPS["B28"] = lambda do
  create = attempt { Tenant.create!(slug: "umbrella", name: "Umbrella 2", status: "active", billing_currency: "USD", created_at: NOW, updated_at: NOW) }
  t = Tenant.find(4)
  t.update!(deleted_at: nil, updated_at: NOW)
  live_after = live_slugs.include?("umbrella")
  lock_restore = Tenant.find(4).lock_version
  Tenant.find(4).update!(deleted_at: NOW, updated_at: NOW)
  t = Tenant.find(4)
  { create_live_slug: create, live_after_restore: live_after, lock_after_restore: lock_restore,
    deleted_after: ts(t.deleted_at), lock_after_delete: t.lock_version }
end

STEPS["B29"] = lambda do
  target = Invoice.find_by!(number: "INV-1-2026-02", tenant_id: 1).id
  me = 2
  updated = Invoice.where(tenant_id: me, id: target).update_all(status: "void")
  deleted = InvoiceItem.where(tenant_id: me, invoice_id: target).delete_all
  Credit.create!(tenant_id: me, amount: BigDecimal("5.00"), reason: "own", created_at: NOW)
  { updated: updated, deleted: deleted, t1_status: Invoice.where(tenant_id: 1, id: target).first.status,
    t1_items: InvoiceItem.where(tenant_id: 1, invoice_id: target).count,
    t1_balance: money(round2(Credit.where(tenant_id: 1).sum(:amount))), t2_balance: money(round2(Credit.where(tenant_id: 2).sum(:amount))) }
end

STEPS["B30"] = lambda do
  inner = nil
  ActiveRecord::Base.transaction do
    Credit.create!(tenant_id: 3, amount: BigDecimal("7.00"), reason: "sp-a", created_at: NOW)
    inner = attempt do
      ActiveRecord::Base.transaction(requires_new: true) do
        Credit.create!(tenant_id: 3, amount: BigDecimal("8.00"), reason: "sp-b", created_at: NOW)
        inv = Invoice.where(tenant_id: 3).find_by!(number: "INV-3-2026-02")
        Payment.create!(tenant_id: 3, invoice_id: inv.id, amount: 0, method: "card", received_at: NOW, created_at: NOW)
      end
    end
    Credit.create!(tenant_id: 3, amount: BigDecimal("9.00"), reason: "sp-c", created_at: NOW)
  end
  outer = attempt do
    ActiveRecord::Base.transaction do
      Credit.create!(tenant_id: 3, amount: BigDecimal("4.00"), reason: "sp-d", created_at: NOW)
      raise Abort.new("conflict")
    end
  end
  { inner: inner, outer: outer, reasons: Credit.where(tenant_id: 3).where("reason LIKE 'sp-%'").order(:reason).pluck(:reason),
    balance: money(round2(Credit.where(tenant_id: 3).sum(:amount))) }
end

STEPS["B31"] = lambda do
  n = Subscription.where(tenant_id: [1, 2], status: "active").update_all(["seats = seats + 2, lock_version = lock_version + 1, updated_at = ?", NOW])
  rows = Subscription.where(tenant_id: [1, 2]).where.not(status: "canceled").order(:tenant_id).map do |s|
    { tenant: s.tenant_id, seats: s.seats, lock_version: s.lock_version, updated_at: ts(s.updated_at) }
  end
  { affected: n, rows: rows }
end

STEPS.sort_by { |k, _| k }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
