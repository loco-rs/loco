# groupcalc, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
ar_connect(path)

class Rep < ActiveRecord::Base
  has_many :customers
  has_many :orders, through: :customers
end

class Customer < ActiveRecord::Base
  belongs_to :rep
  has_many :orders
end

class Order < ActiveRecord::Base
  belongs_to :customer
  has_many :items
end

class Item < ActiveRecord::Base
  belongs_to :order
end

STEPS = {}

STEPS["W01"] = lambda do
  Order.group(:status, :channel).order(:status, :channel).count.map { |(s, c), n| [s, c, n] }
end

STEPS["W02"] = lambda do
  Order.group(:customer_id).having("sum(amount_cents) > 20000 AND count(*) > 1").order(:customer_id)
       .pluck(:customer_id, Arel.sql("count(*)"), Arel.sql("sum(amount_cents)")).map { |c, n, s| [c, n, s.to_i] }
end

STEPS["W03"] = lambda do
  { customers: Order.distinct.count(:customer_id), statuses: Order.distinct.count(:status),
    paid_customers: Order.where(status: "paid").distinct.count(:customer_id), orders: Order.count }
end

STEPS["W04"] = lambda do
  { plain: Order.sum(:amount_cents), joined: Order.joins(:items).sum(:amount_cents),
    join_rows: Order.joins(:items).count, distinct_rows: Order.joins(:items).distinct.count }
end

STEPS["W05"] = lambda do
  Order.group(:customer_id).order(Arel.sql("sum(amount_cents) DESC"), :customer_id).limit(4)
       .pluck(:customer_id, Arel.sql("sum(amount_cents)")).map { |c, s| [c, s.to_i] }
end

STEPS["W06"] = lambda do
  ann = Rep.find(1)
  { ann_total: ann.orders.sum(:amount_cents), ann_orders: ann.orders.count,
    ann_paid: ann.orders.where(status: "paid").count,
    per_rep: Rep.joins(:orders).group("reps.name").order("reps.name")
                .pluck(Arel.sql("reps.name"), Arel.sql("count(*)"), Arel.sql("sum(orders.amount_cents)"))
                .map { |n, c, s| [n, c, s.to_i] } }
end

STEPS["W07"] = lambda do
  Order.group(:status).order(:status)
       .pluck(:status, Arel.sql("count(*)"), Arel.sql("max(amount_cents)"), Arel.sql("min(amount_cents)"))
end

STEPS["W08"] = lambda do
  Order.joins(:customer).where(customers: { tier: "gold" }).group(:channel).order(:channel)
       .pluck(:channel, Arel.sql("count(*)"), Arel.sql("max(qty)"))
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
