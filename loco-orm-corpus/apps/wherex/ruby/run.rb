# Wherex, ActiveRecord side (XF, D2508). `ruby run.rb <sqlite-path|pg-url> [WH01 ..]` prints one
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
  has_many :reviews
  has_many :loans
  enum :status, { draft: "draft", published: "published", archived: "archived" }
end

class Review < ActiveRecord::Base
  belongs_to :book
end

class Loan < ActiveRecord::Base
  belongs_to :book
end

def ids(rel) = rel.order("books.id").distinct.pluck("books.id")

STEPS = {}

STEPS["WH01"] = lambda do
  {
    from: ids(Book.where(year: 1995..)), to_incl: ids(Book.where(year: ..1990)), to_excl: ids(Book.where(year: ...1990)),
    half_open: ids(Book.where(year: 1990...2000)), closed: ids(Book.where(year: 1990..2000)),
    not_from: ids(Book.where.not(year: 1995..))
  }
end

STEPS["WH02"] = lambda do
  {
    with_nil: ids(Book.where(label: ["new", nil])), only_nil: ids(Book.where(label: [nil])),
    not_with_nil: ids(Book.where.not(label: ["new", nil])), plain: ids(Book.where(label: %w[new old])),
    not_plain: ids(Book.where.not(label: %w[new old])), one_nil: ids(Book.where(label: ["rare", nil]))
  }
end

STEPS["WH03"] = lambda do
  {
    both: ids(Book.joins(:author).where(authors: { name: "bob" }, books: { status: :published })),
    either: ids(Book.joins(:author).where(authors: { name: "ann" }).or(Book.joins(:author).where(books: { year: nil }))),
    count: Book.joins(:author).where(authors: { name: "ann" }).count
  }
end

STEPS["WH04"] = lambda do
  {
    nand: ids(Book.where.not(status: :draft, year: 1990)),
    nand_null: ids(Book.where.not(status: :published, year: 1990)),
    nand_three: ids(Book.where.not(status: :published, year: 1990.., label: "old")),
    single: ids(Book.where.not(year: 1990))
  }
end

STEPS["WH05"] = lambda do
  {
    one: ids(Book.where(status: :published)), several: ids(Book.where(status: %i[draft archived])),
    not_one: ids(Book.where.not(status: :draft)), not_several: ids(Book.where.not(status: %i[draft archived]))
  }
end

STEPS["WH06"] = lambda do
  {
    missing_both: ids(Book.where.missing(:reviews, :loans)),
    associated_both: ids(Book.where.associated(:reviews, :loans)),
    missing_reviews_loaned: ids(Book.where.missing(:reviews).where.associated(:loans)),
    reviewed_or_loaned: ids(Book.where(id: Review.select(:book_id)).or(Book.where(id: Loan.select(:book_id))))
  }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
