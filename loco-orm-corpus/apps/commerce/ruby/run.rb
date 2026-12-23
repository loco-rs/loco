# Commerce, ActiveRecord side. `ruby run.rb <sqlite-path> [01 ..]` prints one {"step","value"} line per
# step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "bigdecimal"
require "json"
require "time"
require "digest"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

NOW = Time.utc(2025, 11, 28, 14, 0, 0)
CAPTURED = %w[paid fulfilled partially_refunded refunded].freeze

class Customer < ActiveRecord::Base
  self.locking_column = nil
  has_many :orders
  has_many :addresses
end
class Address < ActiveRecord::Base
  self.table_name = "addresses"
end
class Product < ActiveRecord::Base
  self.locking_column = nil
  has_many :variants, -> { order(:position, :id) }
end
class Variant < ActiveRecord::Base
  belongs_to :product
  has_many :inventory_levels
end
class Warehouse < ActiveRecord::Base; end
class InventoryLevel < ActiveRecord::Base
  belongs_to :variant
  belongs_to :warehouse
  has_many :stock_movements
end
class DiscountCode < ActiveRecord::Base; end
class Order < ActiveRecord::Base
  self.locking_column = nil
  has_many :line_items, -> { order(:id) }
  has_many :payments, -> { order(:id) }
  has_many :order_discounts
end
class LineItem < ActiveRecord::Base; end
class Payment < ActiveRecord::Base; end
class StockMovement < ActiveRecord::Base
  belongs_to :inventory_level
end
class OrderDiscount < ActiveRecord::Base
  self.primary_key = %w[order_id discount_code_id]
end

# A decimal at scale 2 (CONVENTIONS section 3): never -0.00, never through a float.
def m(d)
  d = BigDecimal(d.to_s).round(2, BigDecimal::ROUND_HALF_UP)
  return "0.00" if d.zero?
  s = d.to_s("F")
  int, frac = s.split(".")
  "#{int}.#{(frac || "").ljust(2, "0")}"
end

def tsv(t)
  t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

def stor(t) = ActiveRecord::Base.connection.quoted_date(t.utc)

# No process clock (CONVENTIONS): every automatic timestamp is exactly NOW.
module FixedNow
  def current_time_from_proper_timezone = NOW
end
ActiveRecord::Base.singleton_class.prepend(FixedNow)
ActiveRecord::Base.prepend(Module.new { private def current_time_from_proper_timezone = NOW })

STEPS = {}

STEPS["01"] = lambda do
  scope = Product.where(status: "active")
  items = scope.order(Arel.sql("published_at IS NULL, published_at DESC, id DESC")).limit(24).includes(:variants).map do |p|
    { handle: p.handle, title: p.title, price: m(p.price),
      variants: p.variants.map { |v| { sku: v.sku, price: m(v.price_override || p.price) } } }
  end
  { total: scope.count, items: items }
end

STEPS["02"] = lambda do
  rows = Variant.joins(:product).where(products: { handle: "classic-tee" })
    .joins("LEFT JOIN inventory_levels l ON l.variant_id = variants.id AND l.warehouse_id IN (SELECT id FROM warehouses WHERE active = TRUE)")
    .group("variants.id", "variants.sku").order("variants.position", "variants.id")
    .pluck("variants.sku", Arel.sql("COALESCE(SUM(l.on_hand - l.reserved), 0)"))
  rows.map { |sku, a| { sku: sku, available: a } }
end

STEPS["03"] = lambda do
  handles = Product.where(status: "active").where("compare_at_price_cents > price * 100").order(:id).pluck(:handle)
  { count: handles.size, handles: handles.first(10) }
end

STEPS["04"] = lambda do
  Order.where(customer_id: 1).includes(:line_items, :payments)
    .order(Arel.sql("placed_at IS NULL, placed_at DESC, id DESC")).map do |o|
    { number: o.number, status: o.status, placed_at: tsv(o.placed_at), total: m(o.total),
      refunded_total: m(o.refunded_total),
      lines: o.line_items.map { |l| { sku: l.sku, quantity: l.quantity, unit_price: m(l.unit_price), line_total: m(l.line_total), tax_amount: m(l.tax_amount) } },
      payments: o.payments.map { |p| { kind: p.kind, status: p.status, amount: m(p.amount) } } }
  end
end

STEPS["05"] = lambda do
  ["#1001", "#1001 ", "IMP-000042", "#9999999", "imp-000042"].map do |n|
    o = Order.find_by(number: n)
    o ? { number: o.number, status: o.status } : { error: "not_found" }
  end
end

STEPS["06"] = lambda do
  Order.where(status: CAPTURED).where("placed_at >= ? AND placed_at < ?", stor(NOW - 14 * 86400), stor(NOW))
    .group("date(placed_at)").order("date(placed_at)")
    .pluck(Arel.sql("date(placed_at)"), Arel.sql("COUNT(*)"), Arel.sql("CAST(SUM(total) AS TEXT)"), Arel.sql("CAST(SUM(refunded_total) AS TEXT)"))
    .map do |day, n, g, r|
    g = BigDecimal(g || "0"); r = BigDecimal(r || "0")
    { day: day, orders: n, gross: m(g), refunds: m(r), net: m(g - r) }
  end
end

STEPS["07"] = lambda do
  LineItem.joins("JOIN orders o ON o.id = line_items.order_id JOIN variants v ON v.id = line_items.variant_id JOIN products p ON p.id = v.product_id")
    .where("o.status IN (?)", CAPTURED).where("o.placed_at >= ? AND o.placed_at < ?", stor(NOW - 30 * 86400), stor(NOW))
    .group("p.id", "p.handle").order(Arel.sql("SUM(line_items.quantity) DESC"), "p.id").limit(10)
    .pluck("p.id", "p.handle", Arel.sql("SUM(line_items.quantity)"), Arel.sql("CAST(SUM(line_items.line_total) AS TEXT)"))
    .map { |id, h, u, r| { product_id: id, handle: h, units: u, revenue: m(BigDecimal(r || "0")) } }
end

STEPS["08"] = lambda do
  rows = Customer.where("orders_count > 0").order(Arel.sql("rnk"), "id").limit(20)
    .pluck("id", "total_spent", Arel.sql("RANK() OVER (ORDER BY total_spent DESC) AS rnk"))
  rows.map { |id, s, r| { customer_id: id, total_spent: m(s), rank: r } }
end

STEPS["09"] = lambda do
  r = Order.where(status: CAPTURED).where("placed_at >= ? AND placed_at < ?", stor(NOW - 30 * 86400), stor(NOW))
    .pluck(Arel.sql("COUNT(*)"), Arel.sql("CAST(SUM(total) AS TEXT)")).first
  n = r[0]; sum = BigDecimal(r[1] || "0")
  { orders: n, sum: m(sum), aov: n.zero? ? nil : m(sum / n) }
end

STEPS["10"] = lambda do
  InventoryLevel.joins(:variant, :warehouse).where(warehouses: { active: true })
    .where("inventory_levels.on_hand - inventory_levels.reserved < ?", 5)
    .order(Arel.sql("inventory_levels.on_hand - inventory_levels.reserved"), "inventory_levels.variant_id", "inventory_levels.warehouse_id")
    .pluck("variants.sku", "warehouses.code", Arel.sql("inventory_levels.on_hand - inventory_levels.reserved"))
    .map { |sku, wh, a| { sku: sku, warehouse: wh, available: a } }
end

STEPS["11"] = lambda do
  ["blackfriday", "BLACKFRIDAY", "ONCE", "summer24", "future", "MAXED", "nope"].map do |input|
    d = DiscountCode.find_by("lower(code) = lower(?)", input)
    next { error: "not_found" } unless d
    reason =
      if d.starts_at > NOW then "not_started"
      elsif d.ends_at && d.ends_at <= NOW then "expired"
      elsif d.usage_limit && d.times_used >= d.usage_limit then "exhausted"
      end
    { code: d.code, valid: reason.nil?, reason: reason }
  end
end

STEPS["12"] = lambda do
  Order.where(status: "pending").where("placed_at < ?", stor(NOW - 3600))
    .where("EXISTS (SELECT 1 FROM payments p WHERE p.order_id = orders.id AND p.kind = 'authorization' AND p.status = 'succeeded')")
    .where("NOT EXISTS (SELECT 1 FROM payments p WHERE p.order_id = orders.id AND p.kind = 'capture')")
    .order(:id).pluck(:number)
end

STEPS["13"] = lambda do
  { guest: Order.where(customer_id: nil).count, registered: Order.where.not(customer_id: nil).count }
end

STEPS["14"] = lambda do
  huge = (0...40_000).map { |i| format("BULK-%06d", i) }
  { empty: Variant.where(sku: []).count, one: Variant.where(sku: ["TEE-S"]).count, huge: Variant.where(sku: huge).count }
end

STEPS["15"] = lambda do
  by = {}
  Payment.joins("JOIN orders o ON o.id = payments.order_id").where(status: "succeeded")
    .group("o.status", "payments.kind").pluck("o.status", "payments.kind", Arel.sql("CAST(SUM(payments.amount) AS TEXT)"))
    .each { |s, k, a| by[[s, k]] = BigDecimal(a || "0") }
  out = {}
  %w[pending paid fulfilled cancelled refunded partially_refunded].each do |s|
    out[s] = { capture: m(by[[s, "capture"]] || 0), refund: m(by[[s, "refund"]] || 0) }
  end
  out
end

STEPS["16"] = lambda do
  pages = rows = id_sum = 0
  first_ids = []
  after = nil
  loop do
    q = Order.where(status: %w[paid fulfilled]).where.not(placed_at: nil)
    q = q.where("placed_at < ? OR (placed_at = ? AND id < ?)", after[0], after[0], after[1]) if after
    page = q.order(placed_at: :desc, id: :desc).limit(100).to_a
    break if page.empty?
    pages += 1; rows += page.size; id_sum += page.sum(&:id)
    first_ids << page.first.id if first_ids.size < 5
    after = [stor(page.last.placed_at), page.last.id]
    break if page.size < 100
  end
  { pages: pages, rows: rows, id_sum: id_sum, first_ids: first_ids }
end


# ------------------------------------------------------------------ writes 17-45

class Fail < StandardError
  attr_reader :label
  def initialize(label) = (@label = label; super(label))
end
OUT_OF_STOCK = "out_of_stock"; VALIDATION = "validation"

def label_of(e)
  case e
  when Fail then e.label
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::NotNullViolation then "not_null_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::CheckViolation then "check_violation"
  when ActiveRecord::RangeError then "out_of_range"
  when ActiveRecord::Deadlocked then "deadlock"
  when ActiveRecord::SerializationFailure then "serialization_failure"
  when ActiveRecord::StatementTimeout, ActiveRecord::LockWaitTimeout then "busy"
  when ActiveRecord::StaleObjectError then "stale"
  when ActiveRecord::RecordNotFound then "not_found"
  else
    return "busy" if e.is_a?(SQLite3::BusyException)
    raise e
  end
end

# Whole-transaction retry, at most 3 times, on busy / deadlock / serialization failure.
def tx
  tries = 0
  begin
    ActiveRecord::Base.transaction { yield }
  rescue StandardError => e
    raise unless %w[busy deadlock serialization_failure].include?((label_of(e) rescue nil))
    tries += 1
    retry if tries <= 3
    raise
  end
end

def err(e) = { error: label_of(e) }
def safe
  yield
rescue StandardError => e
  err(e)
end

def dec(s) = BigDecimal(s)
def r2(d) = d.round(2, BigDecimal::ROUND_HALF_UP)

# Pricing rules 3-5, independently: lines are [qty, unit, rate]; disc is [:percent, p] / [:fixed, a] / nil.
def price_lines(lines, disc)
  gross = lines.map { |q, u, _| q * u }
  sub = gross.sum(BigDecimal("0"))
  discs = Array.new(lines.size, BigDecimal("0"))
  if disc&.first == :percent
    gross.each_with_index { |g, i| discs[i] = r2(g * disc[1] / 100) }
  elsif disc&.first == :fixed && !sub.zero?
    a = [disc[1], sub].min
    acc = BigDecimal("0")
    lines.each_index do |i|
      if i == lines.size - 1
        discs[i] = a - acc
      else
        discs[i] = r2(a * gross[i] / sub)
        acc += discs[i]
      end
    end
  end
  lines.each_with_index.map do |(_, _, rate), i|
    total = gross[i] - discs[i]
    { gross: gross[i], discount: discs[i], total: total, tax: r2(total * rate) }
  end
end

def allocate!(order_id, variant_id, qty)
  remaining = qty
  levels = InventoryLevel.joins(:warehouse).where(variant_id: variant_id, warehouses: { active: true })
                         .order("warehouses.priority, inventory_levels.warehouse_id").to_a
  levels.each do |lv|
    break if remaining.zero?
    taken = 0
    2.times do
      lv.reload
      take = [remaining, lv.on_hand - lv.reserved].min
      break if take <= 0
      n = InventoryLevel.where(id: lv.id).where("on_hand - reserved >= ?", take)
                        .update_all(["reserved = reserved + ?, updated_at = ?", take, stor(NOW)])
      if n > 0 then taken = take; break end
    end
    next if taken.zero?
    StockMovement.create!(inventory_level_id: lv.id, delta: taken, reason: "reserve", order_id: order_id, note: nil)
    remaining -= taken
  end
  raise Fail.new(OUT_OF_STOCK) if remaining > 0
end

def place_tx(p)
  if (o = Order.find_by(idempotency_key: p[:key])) then return o.id end
  code = nil
  if p[:code]
    code = DiscountCode.where("lower(code) = lower(?) AND starts_at <= ? AND (ends_at IS NULL OR ends_at > ?)", p[:code], stor(NOW), stor(NOW)).first
    raise Fail.new(VALIDATION) unless code
  end
  email = p[:customer] ? Customer.find(p[:customer]).email : (p[:email] or raise Fail.new(VALIDATION))
  merged = Hash.new(0)
  p[:lines].each { |sku, q| merged[sku] += q }
  lines = merged.sort_by { |sku, _| sku.b }.map do |sku, q|
    v = Variant.find_by(sku: sku) or raise ActiveRecord::RecordNotFound
    pr = v.product
    { variant: v, sku: sku, title: pr.title, qty: q, unit: v.price_override || pr.price }
  end
  subtotal = lines.sum(BigDecimal("0")) { |l| l[:qty] * l[:unit] }
  disc = nil
  if code
    raise Fail.new(VALIDATION) if code.minimum_subtotal && subtotal < code.minimum_subtotal
    disc = code.kind == "percent" ? [:percent, code.percent_off || 0] : [:fixed, code.amount_off || 0]
  end
  priced = price_lines(lines.map { |l| [l[:qty], l[:unit], p[:rate]] }, disc)
  o = Order.create!(number: "TMP-#{p[:key]}", customer_id: p[:customer], email: email, status: "pending", currency: "USD",
                    subtotal: 0, discount_total: 0, shipping_total: 0, tax_total: 0, total: 0, refunded_total: 0,
                    idempotency_key: p[:key], shipping_address_id: p[:address], note: nil, placed_at: NOW,
                    cancelled_at: nil, lock_version: 0)
  lines.zip(priced).each do |l, pr|
    LineItem.create!(order_id: o.id, variant_id: l[:variant].id, sku: l[:sku], title: l[:title], quantity: l[:qty],
                     unit_price: l[:unit], discount_amount: pr[:discount], tax_rate: p[:rate],
                     line_total: pr[:total], tax_amount: pr[:tax])
  end
  lines.each { |l| allocate!(o.id, l[:variant].id, l[:qty]) }
  discount_total = priced.sum(BigDecimal("0")) { |x| x[:discount] }
  tax_total = priced.sum(BigDecimal("0")) { |x| x[:tax] }
  if code
    n = DiscountCode.where(id: code.id).where("usage_limit IS NULL OR times_used < usage_limit").update_all(["times_used = times_used + 1, updated_at = ?", stor(NOW)])
    raise Fail.new(VALIDATION) if n.zero?
    OrderDiscount.create!(order_id: o.id, discount_code_id: code.id, amount: discount_total)
  end
  total = subtotal - discount_total + p[:shipping] + tax_total
  Order.where(id: o.id).update_all(["number = ?, subtotal = ?, discount_total = ?, shipping_total = ?, tax_total = ?, total = ?, updated_at = ?",
                                    "##{1000 + o.id}", subtotal, discount_total, p[:shipping], tax_total, total, stor(NOW)])
  Customer.where(id: p[:customer]).update_all(["orders_count = orders_count + 1, updated_at = ?", stor(NOW)]) if p[:customer]
  o.id
end

def load_placed(id)
  o = Order.find(id)
  allocs = StockMovement.joins(inventory_level: [:variant, :warehouse])
                        .where(order_id: id, reason: "reserve")
                        .group("variants.sku", "warehouses.code", "warehouses.priority")
                        .order("variants.sku", "warehouses.priority")
                        .pluck("variants.sku", "warehouses.code", Arel.sql("CAST(SUM(stock_movements.delta) AS INTEGER)"))
  { number: o.number, status: o.status, subtotal: m(o.subtotal), discount_total: m(o.discount_total),
    shipping_total: m(o.shipping_total), tax_total: m(o.tax_total), total: m(o.total),
    lines: o.line_items.sort_by { |l| l.sku.b }.map { |l|
      { sku: l.sku, quantity: l.quantity, unit_price: m(l.unit_price), discount_amount: m(l.discount_amount),
        line_total: m(l.line_total), tax_amount: m(l.tax_amount) } },
    allocations: allocs.map { |sku, w, q| { sku: sku, warehouse: w, quantity: q } } }
end

# Raises Fail / AR errors; returns the order hash.
def place!(p)
  id = begin
    tx { place_tx(p) }
  rescue ActiveRecord::RecordNotUnique
    Order.find_by!(idempotency_key: p[:key]).id
  end
  load_placed(id)
end

def place(p) = safe { place!(p) }

def guest(key, email, lines) = { customer: nil, email: email, key: key, lines: lines, code: nil, shipping: dec("0"), rate: dec("0"), address: nil }

STEPS["17"] = lambda do
  create = lambda do |raw|
    email = raw.strip.downcase
    c = Customer.create!(email: email, first_name: "Jane", last_name: nil, phone: nil, accepts_marketing: false,
                         default_address_id: nil, orders_count: 0, total_spent: 0)
    { id: c.id, email: email }
  rescue StandardError => e
    err(e)
  end
  { first: create.("  Jane.Doe@Example.COM "), second: create.("jane.doe@example.com") }
end

S18 = { customer: 2, email: nil, key: "chk-0001", lines: [["MUG-1", 1], ["TEE-M", 2], ["TEE-S", 12]], code: "TENOFF",
        shipping: dec("5.00"), rate: dec("0.088750"), address: 2 }
STEPS["18"] = -> { place(S18) }
STEPS["19"] = lambda do
  a = place!(S18); b = place!(S18)
  { first_number: a[:number], second_number: b[:number], orders_with_key: Order.where(idempotency_key: S18[:key]).count }
end
STEPS["20"] = lambda do
  r = place(guest("chk-oos", "x", [["MUG-1", 1], ["TEE-S", 100]]).merge(customer: 1, email: nil))
  { result: r, reserved_after: { L1: InventoryLevel.find(1).reserved, L2: InventoryLevel.find(2).reserved, L5: InventoryLevel.find(5).reserved } }
end

def race(places)
  barrier = Queue.new
  ready = Queue.new
  threads = places.map do |p|
    Thread.new do
      ActiveRecord::Base.connection_pool.with_connection do
        ready << 1
        barrier.pop
        begin
          [:ok, place!(p)]
        rescue StandardError => e
          [:err, label_of(e)]
        end
      end
    end
  end
  places.size.times { ready.pop }
  places.size.times { barrier << 1 }
  threads.map(&:value)
end

STEPS["21"] = lambda do
  rs = race((0...32).map { |k| guest("race-#{k}", "race-#{k}@example.test", [["TEE-S", 1]]) })
  { succeeded: rs.count { |k, _| k == :ok }, out_of_stock: rs.count { |k, v| k == :err && v == "out_of_stock" },
    reserved_l1: InventoryLevel.find(1).reserved, reserved_l2: InventoryLevel.find(2).reserved }
end
STEPS["22"] = lambda do
  rs = race((0...8).map { guest("dup-key", "dup@example.test", [["SOCKS-1", 1]]) })
  { distinct_numbers_returned: rs.select { |k, _| k == :ok }.map { |_, v| v[:number] }.uniq.size,
    orders_with_key: Order.where(idempotency_key: "dup-key").count }
end
STEPS["23"] = lambda do
  rs = %w[once-a once-b].map { |k| guest(k, "#{k}@example.test", [["SOCKS-1", 1]]).merge(code: "ONCE") }
  rs = race(rs)
  errors = rs.select { |k, _| k == :err }.map { |_, v| v }.sort
  { succeeded: rs.count { |k, _| k == :ok }, rejected: errors.size, rejected_errors: errors }
end

def payment_of(order_id, kind)
  Payment.where(order_id: order_id, kind: kind, status: "succeeded").order(:id).first
end
def add_payment(order_id, kind, amount, gateway, ref, parent)
  Payment.create!(order_id: order_id, kind: kind, status: "succeeded", amount: amount, gateway: gateway,
                  gateway_ref: ref, error_code: nil, parent_payment_id: parent)
end

def capture!(order_id, loaded, ref)
  tx do
    o = Order.find(order_id)
    auth = payment_of(order_id, "authorization") or raise ActiveRecord::RecordNotFound
    add_payment(order_id, "capture", o.total, auth.gateway, ref, auth.id)
    n = Order.where(id: order_id, lock_version: loaded).update_all(["status = 'paid', lock_version = lock_version + 1, updated_at = ?", stor(NOW)])
    raise Fail.new("stale") if n.zero?
    Customer.where(id: o.customer_id).update_all(["total_spent = total_spent + ?, updated_at = ?", o.total, stor(NOW)]) if o.customer_id
  end
  o = Order.find(order_id)
  c = o.customer_id && Customer.find(o.customer_id)
  { status: o.status, lock_version: o.lock_version, customer_total_spent: c ? m(c.total_spent) : nil }
end
STEPS["24"] = -> { safe { capture!(1, Order.find(1).lock_version, "ch_cap_1001") } }
STEPS["25"] = lambda do
  lv = Order.find(1).lock_version
  { first: safe { capture!(1, lv, "ch_cap_1001") }, second: safe { capture!(1, lv, "ch_cap_1001_b") } }
end

def refund!(order_id, amount)
  tx do
    o = Order.find(order_id)
    captured = Payment.where(order_id: order_id, kind: "capture", status: "succeeded").sum(:amount)
    raise Fail.new(VALIDATION) if o.refunded_total + amount > captured
    cap = payment_of(order_id, "capture") or raise ActiveRecord::RecordNotFound
    add_payment(order_id, "refund", amount, cap.gateway, nil, cap.id)
    nr = o.refunded_total + amount
    status = nr == o.total && o.total > 0 ? "refunded" : "partially_refunded"
    Order.where(id: order_id).update_all(["refunded_total = ?, status = ?, lock_version = lock_version + 1, updated_at = ?", nr, status, stor(NOW)])
    Customer.where(id: o.customer_id).update_all(["total_spent = total_spent - ?, updated_at = ?", amount, stor(NOW)]) if o.customer_id
    { status: status, refunded_total: m(nr) }
  end
end
def refundable(order_id)
  Payment.where(order_id: order_id, kind: "capture", status: "succeeded").sum(:amount) - Order.find(order_id).refunded_total
end
STEPS["26"] = lambda do
  first = safe { refund!(2, dec("5.00")) }
  { first: first, second: safe { refund!(2, refundable(2) + dec("0.01")) } }
end

def movement(level_id, delta, reason, order_id)
  StockMovement.create!(inventory_level_id: level_id, delta: delta, reason: reason, order_id: order_id, note: nil)
end

STEPS["27"] = lambda do
  rest = refundable(4)
  safe do
    tx do
      r = refund!(4, rest)
      restocked = LineItem.where(order_id: 4).where.not(variant_id: nil).order(:id).filter_map do |li|
        lv = InventoryLevel.joins(:warehouse).where(variant_id: li.variant_id, warehouses: { active: true })
                           .order("warehouses.priority, inventory_levels.warehouse_id").first
        next unless lv
        movement(lv.id, li.quantity, "return", 4)
        InventoryLevel.where(id: lv.id).update_all(["on_hand = on_hand + ?, updated_at = ?", li.quantity, stor(NOW)])
        { sku: li.sku, warehouse: lv.warehouse.code, quantity: li.quantity }
      end
      r.merge(restocked: restocked)
    end
  end
end

def outstanding(order_id)
  StockMovement.joins(inventory_level: [:variant, :warehouse]).where(order_id: order_id)
               .group("inventory_levels.id", "variants.sku", "warehouses.code")
               .having("SUM(CASE WHEN stock_movements.reason IN ('reserve','release') THEN stock_movements.delta ELSE 0 END) > 0")
               .order("inventory_levels.id")
               .pluck("inventory_levels.id", "variants.sku", "warehouses.code",
                      Arel.sql("CAST(SUM(CASE WHEN stock_movements.reason IN ('reserve','release') THEN stock_movements.delta ELSE 0 END) AS INTEGER)"))
end

def cancel!(order_id)
  o = Order.find(order_id)
  raise Fail.new(VALIDATION) unless o.status == "pending"
  Order.where(id: order_id).update_all(["status = 'cancelled', cancelled_at = ?, lock_version = lock_version + 1, updated_at = ?", stor(NOW), stor(NOW)])
  released = outstanding(order_id).map do |lid, sku, wh, q|
    movement(lid, -q, "release", order_id)
    InventoryLevel.where(id: lid).update_all(["reserved = reserved - ?, updated_at = ?", q, stor(NOW)])
    { sku: sku, warehouse: wh, quantity: q }
  end
  if (auth = payment_of(order_id, "authorization"))
    add_payment(order_id, "void", o.total, auth.gateway, nil, auth.id)
  end
  Customer.where(id: o.customer_id).update_all(["orders_count = orders_count - 1, updated_at = ?", stor(NOW)]) if o.customer_id
  released
end
STEPS["28"] = lambda do
  safe { rel = tx { cancel!(1) }; { status: Order.find(1).status, released: rel } }
end
STEPS["29"] = -> { safe { tx { cancel!(2) }; { status: "cancelled" } } }
STEPS["30"] = lambda do
  safe do
    n = tx do
      c = 0
      outstanding(2).each do |lid, _s, _w, q|
        movement(lid, -q, "ship", 2); movement(lid, -q, "release", 2); c += 2
        InventoryLevel.where(id: lid).update_all(["on_hand = on_hand - ?, reserved = reserved - ?, updated_at = ?", q, q, stor(NOW)])
      end
      Order.where(id: 2).update_all(["status = 'fulfilled', lock_version = lock_version + 1, updated_at = ?", stor(NOW)])
      c
    end
    { status: "fulfilled", movements: n }
  end
end

STEPS["32"] = lambda do
  safe do
    tx do
      lv = InventoryLevel.find(1)
      raise Fail.new(VALIDATION) if 7 < lv.reserved
      delta = 7 - lv.on_hand
      if delta != 0
        movement(1, delta, "adjust", nil)
        InventoryLevel.where(id: 1).update_all(["on_hand = 7, updated_at = ?", stor(NOW)])
      end
      { on_hand: 7, delta: delta }
    end
  end
end

STEPS["34"] = lambda do
  scope = Product.where(status: "active", vendor: "Acme Apparel")
  n = scope.update_all(["price = ROUND(price * 1.075, 2), lock_version = lock_version + 1, updated_at = ?", stor(NOW)])
  { updated: n, price_sum: m(scope.sum(:price)) }
end

STEPS["35"] = lambda do
  skus = (0...50).map { |n| format("SKU-UP-%02d", n) }
  existing = Variant.where(sku: skus).count
  rows = skus.each_with_index.map do |sku, n|
    { product_id: 8, sku: sku, title: "Imported #{n}", price_override: BigDecimal(n) + dec("0.99"), position: 100 + n,
      weight_grams: nil, barcode: nil, discontinued_at: nil, created_at: NOW, updated_at: NOW }
  end
  Variant.upsert_all(rows, unique_by: :sku, update_only: %i[title price_override updated_at], record_timestamps: false)
  { inserted: 50 - existing, updated: existing }
end

COUNT_DEF = "(SELECT COUNT(*) FROM orders o WHERE o.customer_id = c.id AND o.status <> 'cancelled')"
SPENT_DEF = "(SELECT ROUND(COALESCE(SUM(o.total - o.refunded_total), 0), 2) FROM orders o WHERE o.customer_id = c.id AND o.status IN ('paid','fulfilled','partially_refunded','refunded'))"

STEPS["36"] = lambda do
  safe do
    tx do
      Order.where(customer_id: 4).update_all(customer_id: 3)
      Address.where(customer_id: 4).update_all(customer_id: 3)
      ActiveRecord::Base.connection.exec_update("UPDATE customers AS c SET orders_count = #{COUNT_DEF}, total_spent = #{SPENT_DEF}, updated_at = '#{stor(NOW)}' WHERE c.id = 3")
      Customer.where(id: 4).delete_all
    end
    c = Customer.find(3)
    { orders_count: c.orders_count, total_spent: m(c.total_spent), addresses: Address.where(customer_id: 3).count }
  end
end

STEPS["37"] = lambda do
  safe do
    tx do
      raise Fail.new(VALIDATION) if InventoryLevel.where(variant_id: 10).where("on_hand > 0").exists?
      lines = LineItem.where(variant_id: 10).count
      levels = InventoryLevel.where(variant_id: 10).count
      mv = StockMovement.where(inventory_level_id: InventoryLevel.where(variant_id: 10).select(:id)).count
      Variant.where(id: 10).delete_all
      { lines_detached: lines, levels_deleted: levels, movements_deleted: mv }
    end
  end
end

STEPS["38"] = lambda do
  rows = [["TEE-M", "EWR", 10], ["NOPE", "EWR", 5], ["MUG-1", "LAX", 0], ["MUG-1", "LAX", 3], ["SOCKS-1", "ZZZ", 1]]
  safe do
    tx do
      applied = 0; errors = []
      rows.each_with_index do |(sku, wh, qty), i|
        ActiveRecord::Base.transaction(requires_new: true) do
          lv = InventoryLevel.joins(:variant, :warehouse).where(variants: { sku: sku }, warehouses: { code: wh }).first
          raise ActiveRecord::RecordNotFound unless lv
          movement(lv.id, qty, "receive", nil)
          InventoryLevel.where(id: lv.id).update_all(["on_hand = on_hand + ?, updated_at = ?", qty, stor(NOW)])
        end
        applied += 1
      rescue StandardError => e
        errors << { index: i, error: label_of(e) }
      end
      { applied: applied, errors: errors }
    end
  end
end

STEPS["39"] = -> { place(guest("free-1", "x", [["STICKER-1", 3]]).merge(customer: 5, email: nil)) }
# SQLite keeps a value past its column's range, where Loco refuses it as PostgreSQL does: undone, so
# that the rows after the step compare.
def undone_on_sqlite
  return yield unless DIALECT == :sqlite
  out = nil
  ActiveRecord::Base.transaction do
    out = yield
    raise ActiveRecord::Rollback
  end
  out
end

STEPS["40"] = lambda do
  first = place(guest("yacht-1", "yacht-1@example.test", [["YACHT-1", 1]]))
  [first, undone_on_sqlite { place(guest("yacht-2", "yacht-2@example.test", [["YACHT-1", 2]])) }]
end
STEPS["41"] = lambda do
  v = place(guest("candy-1", "candy@example.test", [["CANDY-1", 1]]).merge(rate: dec("0.500000")))
  { tax_amount: v[:lines][0][:tax_amount] }
end

STEPS["42"] = lambda do
  rows = ActiveRecord::Base.connection.select_rows(<<~SQL)
    SELECT id, reason, delta,
           CAST(SUM(CASE WHEN reason IN ('receive','ship','adjust','return') THEN delta ELSE 0 END) OVER (ORDER BY created_at, id) AS INTEGER),
           CAST(SUM(CASE WHEN reason IN ('reserve','release') THEN delta ELSE 0 END) OVER (ORDER BY created_at, id) AS INTEGER)
    FROM stock_movements WHERE inventory_level_id = 5 ORDER BY created_at, id
  SQL
  rows.map { |id, r, d, oh, rs| { id: id, reason: r, delta: d, on_hand_after: oh, reserved_after: rs } }
end

STEPS["43"] = lambda do
  cutoff = (NOW - 7 * 86_400)
  batches = 0; cancelled = 0
  loop do
    ids = Order.where(status: "pending").where("placed_at < ?", stor(cutoff))
               .where("NOT EXISTS (SELECT 1 FROM payments p WHERE p.order_id = orders.id AND p.status = 'succeeded')")
               .order(:id).limit(200).pluck(:id)
    break if ids.empty?
    batches += 1
    tx { ids.each { |id| cancel!(id) } }
    cancelled += ids.size
  end
  { batches: batches, cancelled: cancelled }
end

STEPS["44"] = lambda do
  rows = 0; last = 0; d = Digest::SHA256.new
  loop do
    page = Customer.where("id > ?", last).order(:id).limit(1000).to_a
    break if page.empty?
    last = page.last.id
    page.each { |c| d << "#{c.id},#{c.email},#{m(c.total_spent)}\n" }
    rows += page.size
  end
  { rows: rows, sha256: d.hexdigest }
end

STEPS["45"] = lambda do
  mismatched = "SELECT COUNT(*) FROM customers c WHERE c.orders_count <> #{COUNT_DEF} OR ABS(c.total_spent - #{SPENT_DEF}) > 0.005"
  conn = ActiveRecord::Base.connection
  before = conn.select_value(mismatched)
  conn.exec_update("UPDATE customers AS c SET orders_count = #{COUNT_DEF}, total_spent = #{SPENT_DEF}")
  { mismatched_before: before, updated: Customer.count, mismatched_after: conn.select_value(mismatched) }
end

# 31 / 33 (PostgreSQL only): deadlock victim retry, and FOR UPDATE NOWAIT.
STEPS["31"] = lambda do
  barrier = Queue.new
  ready = Queue.new
  attempts = Queue.new
  results = [[3, 5], [5, 3]].map do |first, second|
    Thread.new do
      ActiveRecord::Base.connection_pool.with_connection do
        n = 0
        begin
          tx do
            attempts << 1
            first_try = n.zero?
            n += 1
            [first, second].each_with_index do |level, k|
              InventoryLevel.where(id: level).update_all("on_hand = on_hand + 1")
              if k.zero? && first_try
                ready << 1
                barrier.pop
              end
            end
          end
          :ok
        rescue StandardError
          :err
        end
      end
    end
  end.then { |ts| 2.times { ready.pop }; 2.times { barrier << 1 }; ts.map(&:value) }
  [3, 3, 5, 5].each { |level| movement(level, 1, "adjust", nil) }
  { committed: results.count(:ok), deadlocks_observed: attempts.size - 2 }
end

STEPS["33"] = lambda do
  ready = Queue.new
  done = Queue.new
  holder = Thread.new do
    ActiveRecord::Base.connection_pool.with_connection do
      ActiveRecord::Base.transaction do
        InventoryLevel.lock.find(1)
        ready << 1
        done.pop
      end
    end
  end
  ready.pop
  t2 = begin
    ActiveRecord::Base.transaction { InventoryLevel.lock("FOR UPDATE NOWAIT").find(1) }
    { t2: "locked" }
  rescue ActiveRecord::LockWaitTimeout
    { t2: { error: "lock_timeout" } }
  end
  done << 1
  holder.join
  t2
end

STEPS.sort.each do |id, f|
  next if DIALECT == :sqlite && %w[31 33].include?(id)
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
