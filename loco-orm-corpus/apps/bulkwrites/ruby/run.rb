# Bulkwrites corpus app, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Account < ActiveRecord::Base
  has_many :orders
end

class Order < ActiveRecord::Base
  belongs_to :account
end

class Topic < ActiveRecord::Base; end

def stamp(t) = t.utc.strftime("%Y-%m-%d %H:%M:%S")
def accounts = Account.order(:id).map { |a| [a.id, a.kind, a.balance, stamp(a.updated_at), stamp(a.created_at)] }
def orders = Order.order(:id).map { |o| [o.id, o.account_id, o.total, o.status, stamp(o.updated_at)] }
def topics = Topic.order(:id).map { |t| [t.id, t.replies_count, t.views, stamp(t.updated_at)] }

STEPS = {}

STEPS["B01"] = lambda do
  hash = Account.where(kind: "std").update_all(kind: "standard")
  expr = Account.where(kind: "vip").update_all("balance = balance + 10")
  both = Account.where("id <= 2").update_all("balance = balance * 2, kind = 'both'")
  none = Account.where(kind: "missing").update_all(balance: 0)
  { hash: hash, expr: expr, both: both, none: none, rows: accounts }
end

STEPS["B02"] = lambda do
  n = Account.order(:balance).limit(2).update_all(kind: "poorest")
  m = Account.where("balance >= 0").order(balance: :desc, id: :asc).limit(1).offset(1).update_all(kind: "second richest")
  { limited: n, offset: m, rows: accounts }
end

STEPS["B03"] = lambda do
  n = Order.joins(:account).where(accounts: { kind: "vip" }).update_all(status: "vip order")
  m = Order.joins(:account).where(accounts: { kind: "vip" }).order(total: :desc).limit(1).update_all(total: 0)
  { joined: n, joined_limited: m, orders: orders }
end

STEPS["B04"] = lambda do
  filtered = Order.where(status: "paid").delete_all
  limited = Order.order(total: :desc).limit(2).delete_all
  joined = Order.joins(:account).where(accounts: { kind: "std" }).delete_all
  after = orders
  all = Order.delete_all
  { filtered: filtered, limited: limited, joined: joined, after: after, all: all, left: orders }
end

STEPS["B05"] = lambda do
  a = Topic.update_counters(1, replies_count: 2)
  b = Topic.update_counters(2, replies_count: -1, views: 5)
  c = Topic.update_counters(3, views: 1, touch: true)
  missing = Topic.update_counters(99, views: 1)
  { add: a, two: b, touch: c, missing: missing, rows: topics }
end

STEPS["B06"] = lambda do
  a = Account.where(kind: "vip").touch_all
  b = Account.where(id: 2).touch_all(time: Time.utc(2026, 2, 1, 8, 30, 0))
  c = Account.where(kind: "none").touch_all
  { vip: a, at: b, none: c, rows: accounts }
end

STEPS["B07"] = lambda do
  same = Account.where("id <= 3").update_all(kind: "same")
  again = Account.where("id <= 3").update_all(kind: "same")
  del = Order.where("id >= 1000").delete_all
  { first: same, again: again, delete_none: del }
end

STEPS["B08"] = lambda do
  n = Topic.where(id: 1).update_all(views: 7)
  { count: n, rows: topics }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
