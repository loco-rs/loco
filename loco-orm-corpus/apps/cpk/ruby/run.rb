# Cpk, ActiveRecord side (D1866). `ruby run.rb <db> [L01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "bigdecimal"
require_relative "../../stats"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end


class Order < ActiveRecord::Base
  self.primary_key = [:shop_id, :id]
  has_many :books, foreign_key: [:shop_id, :order_id], dependent: :delete_all
end

class Book < ActiveRecord::Base
  self.primary_key = [:author_id, :id]
  belongs_to :order, foreign_key: [:shop_id, :order_id]
end

class Item < ActiveRecord::Base
  query_constraints :shop_id, :id
end

def okeys(rel) = rel.order(:shop_id, :id).map(&:id)
def bkeys(rel) = rel.order(:author_id, :id).map(&:id)

STEPS = {}

# C01 find by a composite key.
STEPS["C01"] = lambda do
  o = Order.find([1, 2])
  { id: o.id, status: o.status, total: o.total }
end

# C02 find with an array of keys: request order; a missing one raises.
STEPS["C02"] = lambda do
  rows = Order.find([[1, 1], [2, 2], [1, 3]]).map(&:id)
  missing = begin
    Order.find([[1, 1], [9, 9]])
    nil
  rescue ActiveRecord::RecordNotFound
    "not_found"
  end
  { rows: rows, missing: missing }
end

# C03 where on the tuple.
STEPS["C03"] = lambda do
  { in: okeys(Order.where([:shop_id, :id] => [[1, 1], [2, 2]])), not: Order.where.not([:shop_id, :id] => [[1, 1]]).count }
end

# C04 id, to_param and to_key of a composite-key record; ids.
STEPS["C04"] = lambda do
  o = Order.find([2, 1])
  { id: o.id, param: o.to_param, key: o.to_key, ids: Order.order(:shop_id, :id).ids }
end

# C05 first and last order by every key column.
STEPS["C05"] = lambda { { first: Order.first.id, last: Order.last.id, first2: Order.first(2).map(&:id) } }

# C06 has_many over a composite foreign key.
STEPS["C06"] = lambda do
  o = Order.find([1, 1])
  { books: bkeys(o.books), count: o.books.count, other: bkeys(Order.find([2, 2]).books) }
end

# C07 belongs_to over a composite foreign key.
STEPS["C07"] = lambda do
  b = Book.find([11, 1])
  { order: b.order.id, status: b.order.status, last: Book.find([13, 1]).order.id }
end

# C08 preloading over a composite foreign key.
STEPS["C08"] = lambda do
  Order.includes(:books).order(:shop_id, :id).map { |o| [o.id, o.books.map(&:id).sort] }
end

# C09 joins over a composite foreign key.
STEPS["C09"] = lambda do
  { orders: okeys(Order.joins(:books).where(books: { title: "C" })),
    books: bkeys(Book.joins(:order).where(orders: { status: "paid" })) }
end

# C10 update by key.
STEPS["C10"] = lambda do
  o = Order.find([1, 3])
  o.update!(status: "paid", total: 45)
  { now: Order.find([1, 3]).attributes.slice("status", "total"), paid: Order.where(status: "paid").count }
end

# C11 update_all by tuple; reload.
STEPS["C11"] = lambda do
  n = Order.where([:shop_id, :id] => [[2, 1]]).update_all(total: 80)
  o = Order.find([2, 1])
  { updated: n, total: o.reload.total }
end

# C12 reload after an outside change.
STEPS["C12"] = lambda do
  o = Order.find([3, 1])
  Order.where(shop_id: 3, id: 1).update_all(status: "shipped")
  stale = o.status
  { stale: stale, fresh: o.reload.status }
end

# C13 destroy by key.
STEPS["C13"] = lambda do
  Book.find([13, 1]).destroy
  { exists: Book.exists?(author_id: 13, id: 1), count: Book.count }
end

# C14 dependent delete follows the composite foreign key.
STEPS["C14"] = lambda do
  Order.find([1, 1]).destroy
  { order: Order.exists?(shop_id: 1, id: 1), books: Book.where(shop_id: 1, order_id: 1).count, others: Book.count }
end

# C15 insert_all: duplicates are skipped.
STEPS["C15"] = lambda do
  Order.insert_all([{ shop_id: 4, id: 1, status: "new", total: 1 }, { shop_id: 4, id: 2, status: "new", total: 2 },
                    { shop_id: 1, id: 2, status: "dup", total: 0 }])
  { orders: Order.order(:shop_id, :id).pluck(:shop_id, :id, :status) }
end

# C16 upsert_all by the composite key.
STEPS["C16"] = lambda do
  Order.upsert_all([{ shop_id: 1, id: 2, status: "refunded", total: 0 }, { shop_id: 5, id: 1, status: "new", total: 5 }],
                   unique_by: [:shop_id, :id])
  { rows: Order.where(shop_id: [1, 5]).order(:shop_id, :id).pluck(:shop_id, :id, :status, :total) }
end

# C17 query_constraints: the row is addressed by (shop_id, id).
STEPS["C17"] = lambda do
  item = Item.find(1)
  Item.where(id: 1).update_all(shop_id: 9)
  item.update!(name: "changed")
  { name: Item.find(1).name, shop: Item.find(1).shop_id, found: Item.where(shop_id: 1, id: 1).exists? }
end

# C18 exists?, count, grouped count.
STEPS["C18"] = lambda do
  { yes: Order.exists?(shop_id: 1, id: 2), no: Order.exists?(shop_id: 9, id: 9), shop1: Order.where(shop_id: 1).count,
    by_shop: Order.group(:shop_id).count.sort.to_h }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
