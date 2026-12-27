# Ordersx, ActiveRecord side (XF, D2509). `ruby run.rb <sqlite-path|pg-url> [OR01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Author < ActiveRecord::Base
  has_many :books
end

class Book < ActiveRecord::Base
  belongs_to :author
end

class Log < ActiveRecord::Base
end

BT = Book.arel_table
AT = Author.arel_table

def ids(rel) = rel.pluck("books.id")

STEPS = {}

STEPS["OR01"] = lambda do
  {
    year_first: ids(Book.order(BT[:year].asc.nulls_first).order(:id)),
    year_last: ids(Book.order(BT[:year].asc.nulls_last).order(:id)),
    desc_first: ids(Book.order(BT[:year].desc.nulls_first).order(:id)),
    desc_last: ids(Book.order(BT[:year].desc.nulls_last).order(:id)),
    label_last: ids(Book.order(BT[:label].asc.nulls_last).order(id: :desc))
  }
end

STEPS["OR02"] = lambda do
  {
    year_desc_title: ids(Book.order(BT[:year].desc.nulls_last).order(title: :asc).order(:id)),
    mixed: ids(Book.order(BT[:label].asc.nulls_first, title: :desc).order(:id)),
    reordered: ids(Book.order(:year).reorder(title: :desc, id: :asc))
  }
end

STEPS["OR03"] = lambda do
  {
    author_desc: ids(Book.joins(:author).order(AT[:name].desc).order(:id)),
    author_asc: ids(Book.joins(:author).order(AT[:name].asc).order(id: :desc)),
    author_then_year: ids(Book.joins(:author).order(AT[:id].desc).order(BT[:year].asc.nulls_last).order(:id))
  }
end

STEPS["OR04"] = lambda do
  {
    filtered: ids(Book.in_order_of(:label, ["old", nil, "new"]).order(:id)),
    unfiltered: ids(Book.in_order_of(:label, ["old", nil, "new"], filter: false).order(:id)),
    no_nil: ids(Book.in_order_of(:label, %w[rare new]).order(:id)),
    unfiltered_one: ids(Book.in_order_of(:label, ["rare"], filter: false).order(:id)),
    years: ids(Book.in_order_of(:year, [2000, 1980]).order(:id))
  }
end

STEPS["OR05"] = lambda do
  keyless = begin
    Log.all.reverse_order.pluck(:name)
  rescue ActiveRecord::IrreversibleOrderError
    { irreversible: true }
  end
  {
    terms: ids(Book.order(:year).order(title: :desc).reverse_order),
    nulls: ids(Book.order(BT[:year].asc.nulls_first).order(:id).reverse_order),
    no_order: ids(Book.all.reverse_order),
    twice: ids(Book.order(year: :desc).order(:id).reverse_order.reverse_order),
    keyless: keyless,
    keyless_ordered: Log.order(:name).reverse_order.pluck(:name)
  }
end

STEPS["OR06"] = lambda do
  lower = Arel::Nodes::NamedFunction.new("lower", [BT[:title]])
  length = Arel::Nodes::NamedFunction.new("length", [BT[:title]])
  {
    lower: ids(Book.order(lower.asc).order(:id)),
    plain: ids(Book.order(:title).order(:id)),
    length_desc: ids(Book.order(length.desc).order(:id)),
    lower_desc_reversed: ids(Book.order(lower.desc).reverse_order)
  }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
