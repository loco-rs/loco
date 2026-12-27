# Selectx, ActiveRecord side (XF, D2507). `ruby run.rb <sqlite-path|pg-url> [SX01 ..]` prints one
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

def dec(v) = format("%.2f", v)
def comments(sql) = sql.scan(%r{/\*.*?\*/})

STEPS = {}

STEPS["SX01"] = lambda do
  rows = Book.select("title, price * pages AS total, upper(title) AS shout").order(:id)
  grouped = Book.group(:author_id).select("author_id, COUNT(*) AS n, SUM(pages) AS pages_sum").order(:author_id)
  {
    rows: rows.map { |b| [b.title, dec(b.total), b.shout] },
    grouped: grouped.map { |b| [b.author_id, b.n, b.pages_sum] }
  }
end

STEPS["SX02"] = lambda do
  rows = Book.joins(:author).select("books.title, authors.name AS name, authors.born AS born").order("books.id")
  old = Book.joins(:author).where("authors.born < 1986").select("books.title, authors.name AS name").order("books.id")
  { rows: rows.map { |b| [b.title, b.name, b.born] }, old: old.map { |b| [b.title, b.name] } }
end

STEPS["SX03"] = lambda do
  inner = -> { Book.where("pages > 60").order(:price).limit(4) }
  titles = Book.from(inner.call, :books).order(:id).select(:id, :title)
  {
    titles: titles.map { |b| [b.id, b.title] },
    count: Book.from(inner.call, :books).count,
    pages: Book.from(inner.call, :books).sum(:pages)
  }
end

STEPS["SX04"] = lambda do
  next({ unsupported: true }) unless DIALECT == :postgres
  Book.select("DISTINCT ON (author_id) id, author_id, title").order(:author_id, price: :desc, id: :asc).map { |b| [b.id, b.author_id, b.title] }
end

STEPS["SX05"] = lambda do
  q = Book.annotate("report: books").annotate("again").annotate("report: books")
          .optimizer_hints("MAX_EXECUTION_TIME(1000)").where("pages > 60").order(:id)
  sql = q.to_sql
  { comments: comments(sql), hint_after_select: sql.include?("SELECT /*+ MAX_EXECUTION_TIME(1000) */"), rows: q.count }
end

STEPS["SX06"] = lambda do
  {
    size: Book.select(:id, :title).size, limited: Book.select(:title).limit(3).count,
    label: Book.select(:label).count,
    rows: Book.select(:label).count(:all),
    distinct_author: Book.distinct.select(:author_id).count,
    distinct_label: Book.distinct.select(:label).count
  }
end

STEPS["SX07"] = lambda do
  row = Book.order(:id).select(:title, :price).first
  title_only = Book.order(:id).select(:title).first
  missing = begin
    row.pages
    nil
  rescue ActiveModel::MissingAttributeError => e
    e.message
  end
  price_missing = begin
    title_only.price
    nil
  rescue ActiveModel::MissingAttributeError => e
    e.message
  end
  {
    names: row.attributes.keys, has_pages: row.has_attribute?(:pages), has_price: row.has_attribute?(:price),
    title: row.title, missing: missing ? { Err: missing } : { Ok: nil }, read_missing: row.read_attribute(:pages),
    id_is_nil: title_only.id.nil?, title_only_names: title_only.attributes.keys,
    price_missing: price_missing ? { Err: price_missing } : { Ok: nil }
  }
end

STEPS["SX08"] = lambda do
  {
    ids: Book.order(:id).select(:title).reselect(:id).map(&:id),
    pairs: Book.order(:id).select(:title).reselect(:id, :title).map { |b| [b.id, b.title] }
  }
end

STEPS["SX09"] = lambda do
  { rows: begin
    { Ok: Book.distinct.order(:price).select(:label).to_a.size }
  rescue ActiveRecord::StatementInvalid
    { Err: "error" }
  end }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
