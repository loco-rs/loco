# Cpkx2 (XJ, D2904), ActiveRecord side. `ruby run.rb <db> [L01 ..]` prints one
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
  has_many :reviews, through: :books
end
class Book < ActiveRecord::Base
  self.primary_key = [:author_id, :id]
  belongs_to :order, foreign_key: [:shop_id, :order_id]
  has_many :reviews, foreign_key: [:author_id, :book_id]
end
class Ticket < ActiveRecord::Base
  self.primary_key = [:region_id, :shop_id, :id]
end
class Review < ActiveRecord::Base
  belongs_to :book, foreign_key: [:author_id, :book_id]
end

def okey(o) = [o.shop_id, o.id[1]]
STEPS = {}

STEPS["D01"] = lambda do
  rel = -> { Order.where([:shop_id, :id] => [[1, 2], [2, 1], [3, 1], [9, 9]]) }
  { hit: rel.call.order(:shop_id, :id).map { |o| okey(o) }, not: Order.where.not([:shop_id, :id] => [[1, 2], [2, 1], [3, 1], [9, 9]]).count,
    yes: Order.exists?(shop_id: 1, id: 2), no: Order.exists?(shop_id: 9, id: 9) }
end

STEPS["D02"] = lambda do
  seen = []
  Order.find_each(batch_size: 4) { |o| seen << okey(o) }
  sizes = []
  Order.in_batches(of: 4) { |b| sizes << b.size }
  { seen: seen, sizes: sizes }
end

STEPS["D03"] = lambda do
  o = Order.find([3, 1])
  made = o.books.create!(id: [20, 1], title: "N")
  again = Book.find([20, 1])
  { made: [made.shop_id, made.order_id], stored: [again.shop_id, again.order_id], books: o.books.count }
end

STEPS["D04"] = lambda do
  t = Ticket.find([1, 1, 2])
  t.update!(status: "done", qty: 9)
  after = Ticket.find([1, 1, 2])
  ids = Ticket.order(:region_id, :shop_id, :id).ids
  Ticket.find([2, 2, 5]).destroy
  { after: [after.status, after.qty], ids: ids.size, left: Ticket.order(:region_id, :shop_id, :id).map { |x| [x.region_id, x.shop_id, x.id[2]] } }
end

STEPS["D05"] = lambda do
  o = Order.find([1, 1])
  b = Book.find([10, 1])
  { stars: o.reviews.order(:id).pluck(:stars), count: o.reviews.count,
    books_per_order: Order.includes(:books).order(:shop_id, :id).map { |x| x.books.size }, reviews_of_10_1: b.reviews.count }
end

STEPS["D06"] = lambda do
  n = Order.where([:shop_id, :id] => [[2, 1], [2, 2]]).delete_all
  { deleted: n, left: Order.order(:shop_id, :id).map { |o| okey(o) } }
end

STEPS["D07"] = lambda do
  o = Order.find([1, 3])
  Order.where([:shop_id, :id] => [[1, 3]]).update_all(total: 77)
  { stale: o.total, fresh: Order.find([1, 3]).total }
end

STEPS["D08"] = lambda do
  found = Order.find_or_create_by(id: [1, 1]) { |o| o.status = "x"; o.total = 0 }
  made_found = found.previously_new_record?
  created = Order.find_or_create_by(id: [7, 7]) { |o| o.status = "fresh"; o.total = 7 }
  { found: [okey(found), made_found], created: [okey(created), created.status, created.previously_new_record?] }
end

STEPS["D09"] = lambda do
  { rows: Order.order(shop_id: :desc, id: :desc).pluck(:shop_id, :id), max: Order.maximum(:id),
    by_shop: Order.group(:shop_id).order(:shop_id).count.to_a, tickets: Ticket.group(:region_id).order(:region_id).count.to_a }
end

STEPS["D10"] = lambda do
  book = Book.find([10, 1])
  book.order = Order.find([3, 1])
  book.save!
  moved = Book.find([10, 1])
  missing = begin
    Order.find([9, 9])
    nil
  rescue ActiveRecord::RecordNotFound
    "not_found"
  end
  { moved: [moved.shop_id, moved.order_id], missing: missing, of_3_1: Book.where(shop_id: 3, order_id: 1).count }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
