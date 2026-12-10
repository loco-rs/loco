# Querymethods, ActiveRecord side (D1931). `ruby run.rb <db> [Q01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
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

class Author < ActiveRecord::Base
  has_many :books
end

class Book < ActiveRecord::Base
  belongs_to :author
  self.implicit_order_column = "position"
end

def ids(rel) = rel.order(:id).pluck(:id)

STEPS = {}

STEPS["Q01"] = lambda do
  a = -> { Book.joins(:author) }
  ids(a.call.where(authors: { name: "Ann" }).or(a.call.where(status: "draft")))
end
STEPS["Q02"] = lambda do
  a = -> { Book.left_joins(:author) }
  ids(a.call.where(rating: nil).or(a.call.where(authors: { name: "bob" })))
end
STEPS["Q03"] = lambda do
  {
    same_column: ids(Book.where(status: "draft").rewhere(status: "published")),
    other_column: ids(Book.where(status: "draft").rewhere(author_id: 1)),
    both_kept: ids(Book.where(status: "draft", author_id: 1).rewhere(status: "archived"))
  }
end
STEPS["Q04"] = lambda do
  { reordered: Book.order(:title).reorder(id: :desc).pluck(:id), added: Book.order(:status).order(id: :desc).pluck(:id) }
end
STEPS["Q05"] = lambda do
  {
    reselect: Book.where(author_id: 2).order(:id).select(:title).reselect(:id, :rating).map { |b| [b.id, b.rating] },
    select: Book.where(author_id: 2).order(:id).select(:title).map(&:title)
  }
end
STEPS["Q06"] = lambda do
  q = -> { Book.where(status: "draft", author_id: 1).order(:title) }
  {
    where: ids(q.call.unscope(:where)),
    column: ids(q.call.unscope(where: :status)),
    order: q.call.unscope(:order).pluck(:id).size,
    limit: ids(Book.limit(2).unscope(:limit))
  }
end
STEPS["Q07"] = lambda do
  q = -> { Book.where(status: "draft").order(id: :desc).limit(2) }
  {
    only_where: ids(q.call.only(:where)),
    only_order_limit: q.call.only(:order, :limit).pluck(:id),
    except_order: q.call.except(:order).pluck(:id).sort,
    except_where_limit: ids(q.call.except(:where, :limit))
  }
end
module Bookshelf
  def drafts = where(status: "draft")
end
STEPS["Q08"] = -> { ids(Book.where(author_id: 1).extending(Bookshelf).drafts) }
STEPS["Q09"] = lambda do
  one = Book.find(1)
  two = Book.find(2)
  {
    one: ids(Book.excluding(one)),
    two: ids(Book.without(one, two)),
    narrowed: ids(Book.where(author_id: 1).excluding(one)),
    none: ids(Book.excluding([]))
  }
end
STEPS["Q10"] = lambda do
  {
    filtered: Book.where(author_id: 1).in_order_of(:status, %w[archived draft]).order(:id).pluck(:id),
    after_order: Book.order(author_id: :desc).in_order_of(:status, %w[published archived]).order(:id).pluck(:id)
  }
end
STEPS["Q11"] = lambda do
  {
    two: ids(Book.where(status: "draft", author_id: 1).invert_where),
    null: ids(Book.where(rating: nil).invert_where),
    twice: ids(Book.where(status: "draft").invert_where.invert_where)
  }
end
STEPS["Q12"] = -> { ids(Book.where(status: "draft").or(Book.where(author_id: 3)).invert_where) }
STEPS["Q13"] = lambda do
  {
    same: ids(Book.where(status: "draft").merge(Book.where(status: "published"))),
    other: ids(Book.where(status: "draft").merge(Book.where(author_id: 2)))
  }
end
STEPS["Q14"] = -> { ids(Book.where(status: "draft").and(Book.where(author_id: 1))) }
STEPS["Q15"] = lambda do
  {
    none_or: ids(Book.none.or(Book.where(status: "draft"))),
    or_none: ids(Book.where(status: "draft").or(Book.none)),
    none_count: Book.none.count
  }
end
STEPS["Q16"] = lambda do
  {
    not_then_rewhere: ids(Book.where.not(status: "draft").rewhere(status: "archived")),
    unscope_then_where: ids(Book.where(status: "draft").unscope(where: :status).where(author_id: 3))
  }
end
STEPS["Q17"] = lambda do
  {
    reversed: Book.order(:title).reorder(:position).reverse_order.pluck(:id),
    regrouped: Book.group(:status).regroup(:author_id).order(:author_id).count.map { |k, v| [k, v] }
  }
end
STEPS["Q18"] = lambda do
  Book.limit(1).or(Book.where(status: "draft")).pluck(:id)
  false
rescue ArgumentError
  true
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
