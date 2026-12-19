# Views (D1880), ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Author < ActiveRecord::Base
  has_many :books
  has_many :published_books, foreign_key: :author_id
end
class Book < ActiveRecord::Base
  belongs_to :author
  has_many :sales
end
class Sale < ActiveRecord::Base
  belongs_to :book
end

# models over views: keyed, read only
class PublishedBook < ActiveRecord::Base
  self.table_name = "published_books"
  self.primary_key = :id
  belongs_to :author
  def readonly? = true
end
class AuthorStat < ActiveRecord::Base
  self.table_name = "author_stats"
  self.primary_key = :author_id
  def readonly? = true
end
class BookSale < ActiveRecord::Base
  self.table_name = "book_sales"
  self.primary_key = :book_id
  belongs_to :book
  def readonly? = true
end

def label(e)
  case e
  when ActiveRecord::RecordNotFound then "not_found"
  else "#{e.class}:#{e.message}"
  end
end

def err
  yield
  nil
rescue => e
  label(e)
end

STEPS = {}

STEPS["V01"] = lambda do
  PublishedBook.order(:id).map { |b| [b.id, b.title, b.price_cents] }
end

STEPS["V02"] = lambda do
  AuthorStat.order(:author_id).map { |s| [s.author_id, s.author_name, s.books, s.copies] }
end

STEPS["V03"] = lambda do
  hit = BookSale.find(4)
  { hit: [hit.book_id, hit.title, hit.copies], miss: err { BookSale.find(999) }, unpublished: err { PublishedBook.find(3) } }
end

STEPS["V04"] = lambda do
  top = BookSale.where("copies > 0").order(copies: :desc, book_id: :asc).limit(3).map { |b| [b.book_id, b.copies] }
  all = BookSale.order(:book_id)
  total = all.count
  { top: top, page: { page: 2, total_pages: (total + 1) / 2, total_items: total, ids: all.offset(2).limit(2).map(&:book_id) } }
end

STEPS["V05"] = lambda do
  before = [PublishedBook.count, AuthorStat.find(3).books]
  book = Book.create!(author_id: 3, title: "Eta", price_cents: 900, published: true)
  Sale.create!(book_id: book.id, qty: 5, sold_on: Date.new(2026, 3, 1))
  during = [PublishedBook.count, AuthorStat.find(3).books, BookSale.find(book.id).copies]
  book.update!(published: false)
  { before: before, during: during, after: PublishedBook.count }
end

STEPS["V06"] = lambda do
  { total: BookSale.sum(:copies), per_copies: BookSale.group(:copies).order(:copies).count.map { |c, n| [c, n] },
    max: AuthorStat.maximum(:copies) }
end

STEPS["V07"] = lambda do
  authors = Author.includes(:published_books).order(:id).map { |a| [a.id, a.published_books.map(&:id).sort] }
  sales = BookSale.includes(:book).order(:book_id).limit(3).map { |s| [s.book_id, s.book.title] }
  published = PublishedBook.includes(:author).order(:id).map { |p| [p.id, p.author.name] }
  { authors: authors, sales: sales, published: published }
end

STEPS["V08"] = lambda do
  expensive = Author.where(id: PublishedBook.where("price_cents >= 2000").select(:author_id)).order(:id).ids
  none = Author.where.missing(:published_books).order(:id).ids
  joined = Author.joins(:published_books).group("authors.name").order("authors.name").count.map { |n, c| [n, c] }
  { expensive: expensive, none: none, joined: joined }
end

STEPS["V09"] = lambda do
  sources = ActiveRecord::Base.connection.data_sources.reject { |n| n.start_with?("schema_", "ar_", "sqlite_") }.sort
  { sources: sources }
end

STEPS["V10"] = lambda do
  rel = PublishedBook.where("price_cents > 100000")
  { none: rel.to_a.size, first: rel.first&.title }
end

STEPS["V11"] = lambda do
  return { refresh: "unsupported" } if DIALECT == :sqlite

  class BookRevenue < ActiveRecord::Base
    self.table_name = "book_revenue"
    self.primary_key = :book_id
    def readonly? = true
  end
  before = BookRevenue.sum(:revenue)
  Sale.create!(book_id: 4, qty: 1, sold_on: Date.new(2026, 3, 2))
  stale = BookRevenue.sum(:revenue)
  ActiveRecord::Base.connection.execute('REFRESH MATERIALIZED VIEW "book_revenue"')
  fresh = BookRevenue.sum(:revenue)
  top = BookRevenue.order(revenue: :desc, book_id: :asc).first
  { before: before, stale: stale, fresh: fresh, top: top && [top.book_id, top.revenue] }
end

STEPS["V12"] = lambda do
  names = ActiveRecord::Base.connection.views.sort
  { views: names, written: names.size }
end

travel_to(NOW) do
  (wanted.empty? ? STEPS.keys : wanted).each do |id|
    puts({ step: id, value: STEPS.fetch(id).call }.to_json)
  end
end
