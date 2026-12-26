# Groupx, ActiveRecord side (XF, D2510). `ruby run.rb <sqlite-path|pg-url> [GX01 ..]` prints one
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
  has_many :sales
end

class Sale < ActiveRecord::Base
  belongs_to :book
end

def dec(v) = v.nil? ? nil : format("%.2f", v)
def flt(v) = v.nil? ? nil : format("%.4f", v)

STEPS = {}

STEPS["GX01"] = lambda do
  {
    pages: Author.joins(:books).group("authors.name").having("SUM(books.pages) > 400").order("authors.name").sum("books.pages").to_a,
    sold: Author.joins(books: :sales).group("authors.name").order("authors.name").sum("sales.qty").to_a
  }
end

STEPS["GX02"] = lambda do
  {
    all: Book.group(:genre).order(:genre).count(:all).to_a,
    col: Book.group(:genre).order(:genre).count(:year).to_a,
    joined: Author.left_joins(:books).group("authors.name").order("authors.name").count("books.id").to_a
  }
end

STEPS["GX03"] = lambda do
  g = -> { Book.group(:genre, :year).order(:genre, :year) }
  sum = g.call.sum(:pages)
  avg = g.call.average(:pages)
  lo = g.call.minimum(:price)
  hi = g.call.maximum(:price)
  sum.keys.map { |k| [k[0], k[1], sum[k], flt(avg[k]), dec(lo[k]), dec(hi[k])] }
end

STEPS["GX04"] = lambda do
  rows = Book.group(:genre).having("SUM(pages) > ? AND COUNT(*) >= ?", 300, 2).order(:genre).count(:all).to_a
  priced = Book.group(:author_id).having("NOT (MIN(price) < ?) AND MAX(price) >= ?", 5, 12).order(:author_id).sum(:price)
  { rows: rows, priced: priced.map { |a, s| [a, dec(s)] } }
end

STEPS["GX05"] = lambda do
  dec_expr = Arel.sql("year / 10")
  {
    decade: Book.group(dec_expr).order(dec_expr).count(:all).to_a.map { |k, v| [k, v] },
    genre: begin
      l = Arel.sql("lower(genre)")
      cnt = Book.group(l).order(l).count(:all)
      pg = Book.group(l).order(l).sum(:pages)
      cnt.keys.map { |k| [k, cnt[k], pg[k]] }
    end
  }
end

STEPS["GX06"] = lambda do
  {
    rows: Book.group(:genre).order(:genre).pluck(:genre, Arel.sql("COUNT(*)"), Arel.sql("MAX(pages)")),
    firsts: Book.group(:author_id).order(:author_id).pluck(:author_id, Arel.sql("MIN(year)"))
  }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
