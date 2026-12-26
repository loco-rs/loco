# calcx3, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [C01 ..]` prints one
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

STEPS["E01"] = lambda do
  three = Order.find(3)
  four = Order.find(4)
  { "count" => three.line_items.count, "sum" => out(three.line_items.sum(:qty)), "max" => out(three.line_items.maximum(:qty)),
    "avg" => out(three.line_items.average(:qty)&.to_f), "ids" => three.line_items.order(:id).ids,
    "empty_count" => four.line_items.count, "empty_sum" => out(four.line_items.sum(:qty)),
    "empty_max" => out(four.line_items.maximum(:qty)) }
end

STEPS["E02"] = lambda do
  joined = -> { Order.joins(:line_items).where("line_items.qty <= 5") }
  { "count" => joined.call.count, "count_all" => joined.call.count(:all), "distinct_orders" => joined.call.distinct.count(:id),
    "region" => joined.call.count(:region), "distinct_customer" => joined.call.distinct.count(:customer),
    "sum" => out(joined.call.sum("line_items.qty")), "max" => out(joined.call.maximum("line_items.qty")),
    "min_customer" => out(joined.call.minimum(:customer)) }
end

STEPS["E03"] = lambda do
  eager = -> { Order.eager_load(:line_items) }
  { "count" => eager.call.count, "count_where" => eager.call.where(line_items: { qty: 10 }).count,
    "sum" => out(eager.call.sum("line_items.qty")), "limit" => eager.call.limit(2).count,
    "ids" => eager.call.order(:id).ids }
end

STEPS["E04"] = lambda do
  { "having_order_limit" => Product.group(:category).having("COUNT(*) > 1").order(Arel.sql("SUM(qty) DESC")).limit(2)
                                   .pluck(:category, Arel.sql("SUM(qty)")).map { |c, n| [c, out(n || 0)] },
    "by_count" => Product.group(:category).order(Arel.sql("COUNT(*) DESC"), :category).pluck(:category, Arel.sql("COUNT(*)")),
    "offset" => Product.group(:category).order(:category).limit(1).offset(1).pluck(:category, Arel.sql("COUNT(qty)")) }
end

STEPS["E05"] = lambda do
  none = -> { Product.where("1 = 0") }
  { "group_count" => none.call.group(:category).count.size, "pluck" => none.call.pluck(:name).size, "ids" => none.call.ids.size,
    "avg" => out(none.call.average(:qty)), "min" => out(none.call.minimum(:price)), "max" => out(none.call.maximum(:shipped_on)),
    "sum_int" => out(none.call.sum(:qty)), "sum_dec" => out(none.call.sum(:price)), "sum_float" => out(none.call.sum(:weight)),
    "count" => none.call.count, "exists" => none.call.exists? }
end

STEPS["E06"] = lambda do
  left = -> { Order.left_joins(:line_items) }
  { "count" => left.call.count, "all" => left.call.count(:all), "item_id" => left.call.count("line_items.id"),
    "distinct_item" => left.call.distinct.count("line_items.product_id"), "distinct_order" => left.call.distinct.count(:id),
    "sum" => out(left.call.sum("line_items.qty")), "min" => out(left.call.minimum("line_items.qty")) }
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
