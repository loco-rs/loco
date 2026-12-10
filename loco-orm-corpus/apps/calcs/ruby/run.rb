# calcs, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [C01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "bigdecimal"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc

class Product < ActiveRecord::Base
  has_many :line_items
end

class Order < ActiveRecord::Base
  has_many :line_items
end

class LineItem < ActiveRecord::Base
  belongs_to :order
  belongs_to :product
end

# A result as [Rails class, value]: decimals and averages to 4 places, floats to 6.
def out(v)
  case v
  when nil then ["NilClass", nil]
  when Integer then ["Integer", v]
  when BigDecimal then ["BigDecimal", d4(v)]
  when Float then ["Float", v.round(6)]
  when Date then ["Date", v.to_s]
  when Time then ["Time", v.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")]
  when String then ["String", v]
  else [v.class.name, v.to_s]
  end
end

# Grouped results: sorted rows of [key parts..., result].
def grouped(h)
  h.map { |k, v| [Array(k).map { |p| p.nil? ? nil : (p.is_a?(Date) ? p.to_s : p) }, out(v)] }
   .sort_by { |k, _| k.map { |p| p.to_s } }
end

def d4(v)
  int, frac = v.round(4).to_s("F").split(".")
  "#{int}.#{(frac || "").ljust(4, "0")}"
end

def n4(v) = v.nil? ? nil : d4(v.to_d)
EMPTY = -> { Product.where("1 = 0") }

STEPS = {}

STEPS["C01"] = lambda do
  { "count" => Product.count, "all" => Product.count(:all), "qty" => Product.count(:qty),
    "price" => Product.count(:price), "distinct_category" => Product.distinct.count(:category),
    "category" => Product.count(:category), "active_qty" => Product.where(active: true).count(:qty),
    "limit" => Product.limit(3).count, "select_qty" => Product.select(:qty).count,
    "select_distinct" => Product.select(:category).distinct.count, "none" => EMPTY.call.count,
    "distinct_active" => Product.distinct.count(:active) }
end

STEPS["C02"] = lambda do
  { "qty" => out(Product.sum(:qty)), "price" => out(Product.sum(:price)), "weight" => out(Product.sum(:weight)),
    "big" => out(Product.sum(:big)), "expr" => out(Product.sum("qty * 2")),
    "where" => out(Product.where(category: "office").sum(:price)) }
end

STEPS["C03"] = lambda do
  { "qty" => out(Product.average(:qty)), "price" => out(Product.average(:price)),
    "weight" => out(Product.average(:weight)), "big" => out(Product.average(:big)),
    "office_qty" => out(Product.where(category: "office").average(:qty)) }
end

STEPS["C04"] = lambda do
  r = {}
  %i[qty price weight big shipped_on seen_at name].each do |c|
    r["min_#{c}"] = out(Product.minimum(c))
    r["max_#{c}"] = out(Product.maximum(c))
  end
  r
end

STEPS["C05"] = lambda do
  { "count" => grouped(Product.group(:category).count), "count_all" => grouped(Product.group(:category).count(:all)),
    "count_qty" => grouped(Product.group(:category).count(:qty)),
    "distinct_name" => grouped(Product.group(:category).distinct.count(:name)),
    "sum_qty" => grouped(Product.group(:category).sum(:qty)),
    "avg_price" => grouped(Product.group(:category).average(:price)),
    "min_shipped" => grouped(Product.group(:category).minimum(:shipped_on)),
    "max_weight" => grouped(Product.group(:category).maximum(:weight)) }
end

STEPS["C06"] = lambda do
  { "count" => grouped(Product.group(:category, :active).count),
    "sum" => grouped(Product.group(:category, :active).sum(:qty)),
    "avg" => grouped(Product.group(:category, :active).average(:weight)),
    "date_key" => grouped(Product.group(:shipped_on, :active).count),
    "where" => grouped(Product.where.not(qty: nil).group(:active, :category).maximum(:qty)) }
end

STEPS["C07"] = lambda do
  { "sum_by_region" => grouped(Order.joins(:line_items).group(:region).sum("line_items.qty")),
    "count" => Order.joins(:line_items).count,
    "two_keys" => grouped(Order.joins(line_items: :product).group("orders.region", "products.category").sum("line_items.qty")),
    "avg_by_category" => grouped(LineItem.joins(:product).group("products.category").average("line_items.qty")),
    "left" => grouped(Order.left_joins(:line_items).group(:customer).count("line_items.id")),
    "distinct_products" => grouped(Order.joins(:line_items).group(:region).distinct.count("line_items.product_id")) }
end

STEPS["C08"] = lambda do
  { "count" => grouped(Product.group(:category).having("COUNT(*) > 1").count),
    "sum" => grouped(Product.group(:category).having("SUM(price) > 20").sum(:price)),
    "max" => grouped(Product.group(:category).having("MAX(qty) >= 10").maximum(:qty)),
    "two" => grouped(Product.group(:category, :active).having("COUNT(*) >= 1 AND SUM(qty) > 5").count) }
end

STEPS["C09"] = lambda do
  { "product" => Product.order(:id).pluck(Arel.sql("price * qty")).map { |v| n4(v) },
    "upper" => Product.order(:id).pluck(Arel.sql("UPPER(name)")),
    "coalesce" => Product.order(:id).pluck(Arel.sql("COALESCE(qty, 0) + 1")),
    "pair" => Product.order(:id).limit(3).pluck(:name, Arel.sql("LENGTH(name)")),
    "count" => Product.pluck(Arel.sql("COUNT(*)")),
    "distinct" => Product.distinct.pluck(:category).sort,
    "sum_expr" => Product.pluck(Arel.sql("SUM(qty)")) }
end

STEPS["C10"] = lambda do
  e = EMPTY.call
  { "count" => e.count, "sum_qty" => out(e.sum(:qty)), "sum_price" => out(e.sum(:price)),
    "sum_weight" => out(e.sum(:weight)), "sum_expr" => out(e.sum("qty * 2")),
    "avg" => out(e.average(:qty)), "min" => out(e.minimum(:qty)), "max" => out(e.maximum(:shipped_on)),
    "group" => grouped(e.group(:category).sum(:qty)), "group_count" => grouped(e.group(:category).count),
    "all_null_sum" => out(Product.where(name: "ink").sum(:qty)), "all_null_avg" => out(Product.where(name: "ink").average(:qty)) }
end

STEPS["C11"] = lambda do
  { "sum" => out(Product.distinct.sum(:qty)), "avg" => out(Product.distinct.average(:qty)),
    "count" => Product.distinct.count(:qty), "sum_all" => out(Product.sum(:qty)),
    "kitchen_sum" => out(Product.where(category: "kitchen").distinct.sum(:weight)) }
end

STEPS["C12"] = lambda do
  Product.create!(name: "huge", category: "office", big: 9_000_000_000_000, qty: 2_000_000_000, active: true)
  { "sum_big" => out(Product.sum(:big)), "sum_qty" => out(Product.sum(:qty)),
    "max_big" => out(Product.maximum(:big)), "avg_big" => out(Product.where(category: "office").average(:big)) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  value = begin
    f.call
  rescue => e
    { "error" => "#{e.class}:#{e.message[0, 80]}" }
  end
  puts JSON.generate({ "step" => id, "value" => value })
end
