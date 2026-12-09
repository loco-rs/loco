# Commerce, ActiveRecord side. `ruby run.rb <sqlite-path> [01 ..]` prints one {"step","value"} line per
# step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "bigdecimal"
require "json"
require "time"
require "digest"

path, *wanted = ARGV
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: path, timeout: 5000)
ActiveRecord::Base.connection.execute("PRAGMA foreign_keys = ON")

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
class StockMovement < ActiveRecord::Base; end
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

def stor(t)
  t.utc.strftime("%Y-%m-%d %H:%M:%S.%6N")
end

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
    .joins("LEFT JOIN inventory_levels l ON l.variant_id = variants.id AND l.warehouse_id IN (SELECT id FROM warehouses WHERE active = 1)")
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

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
