# Reporting, ActiveRecord side (XF, D1837). `ruby run.rb <sqlite-path|pg-url> [RP01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Customer < ActiveRecord::Base
  has_many :orders
end
class Order < ActiveRecord::Base
  belongs_to :customer
  has_many :items, class_name: "Item"
  enum :status, { "open" => "open", "paid" => "paid", "shipped" => "shipped", "void" => "void" }
end
class Item < ActiveRecord::Base
  self.table_name = "order_items"
  belongs_to :order
end

def ids(rel) = rel.order(:id).pluck(:id)

STEPS = {}

STEPS["RP01"] = -> { ids(Customer.where(id: Order.where("total > 200").select(:customer_id))) }

STEPS["RP02"] = -> { ids(Customer.where.not(id: Order.select(:customer_id))) }

STEPS["RP03"] = lambda do
  shipped = ->(neg) { Customer.where("#{neg}EXISTS (SELECT 1 FROM orders WHERE orders.customer_id = customers.id AND orders.status = 'shipped')") }
  { with: ids(shipped.call("")), without: ids(shipped.call("NOT ")) }
end

STEPS["RP04"] = lambda do
  q = -> { Order.from(Order.where("total > 100"), :orders).where(status: "paid") }
  { ids: ids(q.call), count: q.call.count, sum: q.call.sum(:total) }
end

STEPS["RP05"] = lambda do
  { paid_or_300: ids(Order.where(status: "paid").or(Order.where("total >= 300"))),
    c1_or_early: ids(Order.where(customer_id: 1).or(Order.where("day < 4"))) }
end

STEPS["RP06"] = lambda do
  { not_void_and_big: ids(Order.where.not(status: "void", total: 101..)),
    not_void: ids(Order.where.not(status: "void")),
    not_void_open: ids(Order.where.not(status: %w[void open])) }
end

STEPS["RP07"] = lambda do
  { later_wins: ids(Order.where(status: "paid").merge(Order.where(status: "shipped"))),
    both: ids(Order.where(status: "paid").merge(Order.where("total > 150"))),
    rewhere: ids(Order.where(status: "paid").rewhere(status: "open")) }
end

STEPS["RP08"] = lambda do
  { paid_customers: Order.where(status: "paid").distinct.order(:customer_id).pluck(:customer_id),
    by_status: Order.group(:status).order(:status).pluck(:status, Arel.sql("count(*)"), Arel.sql("count(distinct customer_id)")) }
end

STEPS["RP09"] = lambda do
  Order.group(:customer_id).having("sum(total) > 400 AND count(*) >= 3")
       .order(Arel.sql("sum(total) DESC"), :customer_id).pluck(:customer_id, Arel.sql("count(*)"), Arel.sql("sum(total)"))
end

STEPS["RP10"] = lambda do
  { per_status: Order.group(:status).order(:status).pluck(:status, Arel.sql("min(total)"), Arel.sql("max(total)"), Arel.sql("sum(total)")),
    revenue: Order.joins(:items).group(:status).order(:status).pluck(:status, Arel.sql("sum(order_items.qty * order_items.price)")) }
end

STEPS["RP11"] = lambda do
  seen = []
  Order.where("total > 60").find_each(batch_size: 4) { |o| seen << o.id }
  sizes = []
  Order.find_in_batches(batch_size: 7) { |b| sizes << b.size }
  { each: seen, each_batches: seen.size, sizes: sizes, batches: sizes.size }
end

STEPS["RP12"] = lambda do
  asc = []
  Order.in_batches(of: 5, start: 3, finish: 18, load: true) { |b| asc << b.map(&:id) }
  desc = []
  Order.in_batches(of: 6, order: :desc, load: true) { |b| desc << b.map(&:id) }
  { asc_3_18: asc, desc: desc }
end

STEPS["RP13"] = lambda do
  Order.where("total >= 120").joins(:customer).order("customers.name", "orders.id").pluck("customers.name", "orders.id", "orders.total")
end

STEPS["RP14"] = lambda do
  Customer.joins(orders: :items).group("customers.region").having("sum(order_items.qty * order_items.price) > 500")
          .order("customers.region")
          .pluck("customers.region", Arel.sql("sum(order_items.qty * order_items.price)"), Arel.sql("count(distinct orders.id)"))
end

STEPS["RP15"] = lambda do
  busy = Order.group(:customer_id).having("count(*) >= 3").select(:customer_id)
  ids(Customer.where(id: busy).or(Customer.where(tier: 2)))
end

STEPS["RP16"] = lambda do
  { page: Order.order(total: :desc, id: :asc).limit(4).offset(4).pluck(:id),
    reverse: Order.order(:id).reverse_order.limit(3).pluck(:id),
    first: Order.order(:total, :id).first&.id, last: Order.order(:total, :id).last&.id,
    customers: Customer.count, orders: Order.count, items: Item.count }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
