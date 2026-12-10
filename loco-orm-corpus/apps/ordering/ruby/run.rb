# Ordering, ActiveRecord side (D1892). `ruby run.rb <db> [O01 ..]` prints one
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

class Loose < ActiveRecord::Base
  self.table_name = "books"
  self.primary_key = nil
end

def b = Book.arel_table
def a = Author.arel_table
def ids(rel) = rel.pluck(:id)

STEPS = {}

STEPS["O01"] = -> { ids(Book.in_order_of(:status, %w[published draft]).order(:id)) }
STEPS["O02"] = -> { ids(Book.in_order_of(:format, ["ebook", nil, "paperback"]).order(:id)) }
STEPS["O03"] = -> { ids(Book.in_order_of(:status, %w[draft archived], filter: false).order(:id)) }
STEPS["O04"] = -> { ids(Book.in_order_of(:status, []).order(:id)) }
STEPS["O05"] = -> { ids(Book.in_order_of(:id, [8, 99, 3, 6])) }
STEPS["O06"] = -> { ids(Book.order(b[:rating].asc.nulls_first, :id)) }
STEPS["O07"] = lambda do
  {
    asc_last: ids(Book.order(b[:rating].asc.nulls_last, :id)),
    desc_first: ids(Book.order(b[:rating].desc.nulls_first, :id)),
    desc_last: ids(Book.order(b[:rating].desc.nulls_last, :id))
  }
end
STEPS["O08"] = -> { { asc: ids(Book.order(:rating, :id)), desc: ids(Book.order(b[:rating].desc, :id)) } }
STEPS["O09"] = lambda do
  {
    asc: ids(Book.joins(:author).order(a[:name], :id)),
    desc: ids(Book.joins(:author).order(a[:name].desc, b[:id].desc))
  }
end
STEPS["O10"] = lambda do
  q = -> { Book.joins(:author).where.not(authors: { id: 2 }).order(a[:name].desc, b[:id]) }
  { joined: ids(q.call), reordered: ids(q.call.reorder(:title)) }
end
STEPS["O11"] = lambda do
  {
    plain: ids(Book.order(:title).reverse_order),
    mixed: ids(Book.order(status: :asc, id: :desc).reverse_order),
    nulls: ids(Book.order(b[:rating].asc.nulls_first, :id).reverse_order)
  }
end
def lower(col) = Arel::Nodes::NamedFunction.new("LOWER", [col])
STEPS["O12"] = lambda do
  {
    lower: ids(Book.order(lower(b[:title])).reverse_order),
    lower_desc: ids(Book.order(lower(b[:title]).desc).reverse_order)
  }
end
STEPS["O13"] = -> { { model: ids(Book.all.reverse_order), select: Book.select(:title).reverse_order.map(&:title) } }
STEPS["O14"] = lambda do
  Loose.all.reverse_order.to_a
  nil
rescue ActiveRecord::IrreversibleOrderError => e
  ["irreversible_order", e.message]
end
STEPS["O15"] = lambda do
  {
    first: Book.first&.id,
    last: Book.last&.id,
    first3: Book.first(3).map(&:id),
    last3: Book.last(3).map(&:id),
    explicit_first: Book.order(:title).first&.id,
    explicit_last: Book.order(:title).last&.id
  }
end
STEPS["O16"] = -> { { lower: ids(Book.order(lower(b[:title]), :id)), plain: ids(Book.order(:title, :id)) } }
STEPS["O17"] = lambda do
  {
    formats: Book.select(:format).distinct.order(:format).map(&:format),
    statuses: Book.select(:status).distinct.order(status: :desc).map(&:status)
  }
end
STEPS["O18"] = lambda do
  {
    added: ids(Book.order(:status).order(id: :desc)),
    reordered: ids(Book.order(:status).reorder(:position)),
    reordered_reversed: ids(Book.order(:status).reorder(:position).reverse_order)
  }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
