# Whereassoc, ActiveRecord side (D1891). `ruby run.rb <db> [R01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "bigdecimal"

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

NOW = Time.utc(2025, 1, 1, 0, 30, 0)
class << Time
  def now(**) = NOW.dup
end

class Author < ActiveRecord::Base
  has_many :books
  has_many :reviews, through: :books
  has_one :profile
  has_many :comments, as: :commentable
end
class Publisher < ActiveRecord::Base
  has_many :books
end
class Book < ActiveRecord::Base
  belongs_to :author
  belongs_to :publisher, optional: true
  has_many :reviews
  has_many :comments, as: :commentable
end
class Review < ActiveRecord::Base
  belongs_to :book
end
class Profile < ActiveRecord::Base
  belongs_to :author
end
class Comment < ActiveRecord::Base
  belongs_to :commentable, polymorphic: true
end

# DISTINCT with ORDER BY needs the order column in the select list on PostgreSQL.
def titles(rel) = rel.order(:id).pluck(:id, :title).map(&:last)
def names(rel) = rel.order(:id).pluck(:id, :name).map(&:last)

STEPS = {}

STEPS["WA01"] = lambda do
  { associated: titles(Book.where.associated(:author)), missing_publisher: titles(Book.where.missing(:publisher)),
    associated_publisher: titles(Book.where.associated(:publisher)),
    count: [Book.where.associated(:publisher).count, Book.where.missing(:publisher).count],
    reviewed: titles(Book.where.associated(:reviews).distinct), unreviewed: titles(Book.where.missing(:reviews)) }
end

STEPS["WA02"] = lambda do
  { both: titles(Book.where.associated(:publisher, :reviews).distinct),
    neither: titles(Book.where.missing(:publisher, :reviews)),
    chained: titles(Book.where.associated(:publisher).where.missing(:reviews)),
    with_cond: titles(Book.where.associated(:publisher).where(year: 1990..)),
    ordered: Book.where.missing(:publisher).order(year: :desc).pluck(:year) }
end

STEPS["WA03"] = lambda do
  { authors_with_books: names(Author.where.associated(:books).distinct), authors_without: names(Author.where.missing(:books)),
    through_associated: names(Author.where.associated(:reviews).distinct), through_missing: names(Author.where.missing(:reviews)),
    profile_associated: names(Author.where.associated(:profile)), profile_missing: names(Author.where.missing(:profile)),
    publishers_without: names(Publisher.where.missing(:books)), reviews_all: Review.where.associated(:book).count }
end

STEPS["WA04"] = lambda do
  { nested_missing: names(Author.left_joins(books: :reviews).where(reviews: { id: nil }).distinct),
    nested_present: names(Author.joins(books: :reviews).distinct),
    nested_cond: names(Author.joins(books: :reviews).where(reviews: { stars: 5 }).distinct),
    three: names(Author.joins(books: [:reviews, :publisher]).where(publishers: { name: "North" }, reviews: { stars: 4..5 }).distinct),
    left_counts: Author.left_joins(:books).group("authors.name").order("authors.name").count("books.id").to_a }
end

STEPS["WA05"] = lambda do
  { us: titles(Book.joins(:author).where(authors: { country: "US" })), north: titles(Book.joins(:publisher).where(publishers: { name: "North" })),
    both: titles(Book.joins(:author, :publisher).where(authors: { country: "SE" }, publishers: { name: %w[North East] })),
    years: names(Author.joins(:books).where(books: { year: 2000.. }).distinct),
    not_us: titles(Book.joins(:author).where.not(authors: { country: "US" })),
    status: names(Author.joins(:books).where(books: { status: %w[draft out_of_print] }).distinct),
    sum: Author.joins(:books).where(authors: { country: "US" }).sum("books.year") }
end

STEPS["WA06"] = lambda do
  { author: titles(Book.joins(:author).merge(Author.where(country: "US"))),
    books: names(Author.joins(:books).merge(Book.where(year: ..1990)).distinct),
    ordered: titles(Book.joins(:author).merge(Author.order(:name)).order(:id)).first(4),
    chained: titles(Book.joins(:publisher).merge(Publisher.where(name: %w[North South])).merge(Book.where(status: "in_print"))),
    reviews: titles(Book.joins(:reviews).merge(Review.where(stars: 5)).distinct),
    two: names(Author.joins(:books).merge(Book.where(status: "in_print")).merge(Book.where(year: 1990..)).distinct) }
end

STEPS["WA07"] = lambda do
  ada = Author.find(1)
  bo = Author.find(2)
  { record: titles(Book.where(author: ada)), records: titles(Book.where(author: [ada, bo])),
    ids: titles(Book.where(author_id: [1, 3])), not: titles(Book.where.not(author: ada)),
    relation: titles(Book.where(author: Author.where(country: "US"))),
    not_relation: titles(Book.where.not(author: Author.where(country: "US"))),
    nil: titles(Book.where(publisher: nil)), publisher: titles(Book.where(publisher: Publisher.find(2))),
    publishers: titles(Book.where(publisher: Publisher.where(name: %w[North East]))),
    empty: Book.where(author: []).count, mixed_nil: titles(Book.where(publisher: [Publisher.find(1), nil])) }
end

STEPS["WA08"] = lambda do
  book = Book.find(1)
  ada = Author.find(1)
  { book: Comment.where(commentable: book).order(:id).pluck(:body), author: Comment.where(commentable: ada).order(:id).pluck(:body),
    mixed: Comment.where(commentable: [book, ada]).order(:id).pluck(:body),
    mixed3: Comment.where(commentable: [book, Author.find(3), Book.find(10)]).order(:id).pluck(:body),
    not: Comment.where.not(commentable: ada).order(:id).pluck(:body),
    type_id: Comment.where(commentable_type: "Book", commentable_id: [1, 4]).order(:id).pluck(:body),
    relation: Comment.where(commentable: Book.where(year: ..1990)).order(:id).pluck(:body),
    author_relation: Comment.where(commentable: Author.where(country: "US")).order(:id).pluck(:body),
    types: Comment.group(:commentable_type).order(:commentable_type).count.to_a }
end

STEPS["WA09"] = lambda do
  ada = Author.find(1)
  { author_books: ada.books.exists?(title: "Beta"), none: ada.books.exists?(title: "Nope"),
    through: ada.reviews.exists?, through_cond: [ada.reviews.exists?(stars: 5), ada.reviews.exists?(stars: 1)],
    bo_through: Author.find(2).reviews.exists?(stars: 2), ed: [Author.find(5).books.exists?, Author.find(5).reviews.exists?],
    polymorphic: [ada.comments.exists?, Author.find(2).comments.exists?, Book.find(1).comments.exists?(body: "second")],
    joined: Author.joins(:books).exists?(books: { year: 1999 }), joined_no: Author.joins(:books).exists?(books: { year: 1900 }),
    belongs: Book.exists?(author: ada), belongs_id: Book.exists?(author_id: 99), none_id: Book.exists?(id: 0),
    assoc: Book.where.associated(:publisher).exists?(year: 2015), missing: Book.where.missing(:publisher).exists?(title: "Zeta") }
end

STEPS["WA10"] = lambda do
  { with_profile: names(Author.joins(:profile).where(profiles: { bio: %w[writes edits] })),
    left: names(Author.left_joins(:profile).where(profiles: { id: nil })),
    profile_for: Profile.where(author: Author.where(country: "US")).order(:id).pluck(:bio),
    profile_author: Profile.joins(:author).where(authors: { country: "DE" }).pluck(:bio),
    ada_profile: Author.find(1).profile&.bio, ed_profile: Author.find(5).profile&.bio }
end

STEPS["WA11"] = lambda do
  { grouped: Book.where.associated(:reviews).group(:status).order(:status).distinct.count(:id).to_a,
    avg: Book.joins(:reviews).group(:title).order(:title).average(:stars).transform_values { |v| v.to_f.round(2) }.to_a,
    top: Author.joins(books: :reviews).group("authors.name").having("COUNT(reviews.id) > 2").order("authors.name").count("reviews.id").to_a,
    missing_by_country: Author.where.missing(:books).group(:country).count.to_a,
    pluck_assoc: Book.joins(:author, :publisher).order("books.id").pluck("authors.name", "publishers.name").first(5) }
end

STEPS["WA12"] = lambda do
  { or_missing: titles(Book.where.missing(:publisher).or(Book.where(status: "draft"))),
    not_missing: titles(Book.where.missing(:publisher).where.not(status: "draft")),
    both_ways: titles(Book.where.associated(:publisher).where.not(author: Author.find(1))),
    nested_where: titles(Book.where(author: Author.where(id: Author.where.associated(:profile).select(:id)))),
    in_subquery: titles(Book.where(id: Review.where(stars: 5).select(:book_id))),
    not_in_subquery: titles(Book.where.not(id: Review.select(:book_id))) }
end

STEPS["WA13"] = lambda do
  bo = Author.find(2)
  new_book = Book.create!(author: bo, title: "Lambda", year: 2020, status: "draft")
  extra = Book.create!(author_id: 5, publisher: Publisher.find(3), title: "Mu", year: 2021, status: "in_print")
  Comment.create!(commentable: new_book, body: "new")
  { bo: titles(Book.where(author: bo)), ed: titles(Book.where(author: Author.find(5))), pub3: titles(Book.where(publisher: Publisher.find(3))),
    missing: titles(Book.where.missing(:reviews).where(year: 2020..)), authors: names(Author.where.associated(:books).distinct),
    ed_missing: names(Author.where.missing(:books)), new_comment: Comment.where(commentable: new_book).pluck(:body), ids: [new_book.id, extra.id] }
end

STEPS["WA14"] = lambda do
  Review.where(book_id: 4).delete_all
  Book.where(id: 3).update_all(publisher_id: 1)
  { reviewed: titles(Book.where.associated(:reviews).distinct), unreviewed: titles(Book.where.missing(:reviews)),
    no_publisher: titles(Book.where.missing(:publisher)), authors_missing_reviews: names(Author.where.missing(:reviews)),
    delta: Book.find(4).reviews.exists?, gamma: Book.where(publisher: Publisher.find(1)).order(:id).pluck(:title) }
end

STEPS["WA15"] = lambda do
  authors = Author.where.associated(:books).includes(:books).distinct.order(:id).to_a
  { shapes: authors.map { |a| [a.name, a.books.map(&:title).sort] },
    preload: Author.where.missing(:profile).preload(:books).order(:id).map { |a| [a.name, a.books.size] },
    eager: Author.eager_load(:books).where(books: { status: "in_print" }).order(:id).map { |a| [a.name, a.books.map(&:title).sort] },
    book_authors: Book.where.associated(:publisher).includes(:author).order(:id).map { |b| [b.title, b.author.name] }.first(4),
    counts: Author.joins(:books).group("authors.id").order("authors.id").count.values }
end

STEPS["WA16"] = lambda do
  ada = Author.find(1)
  { destroyed: begin; Comment.where(commentable: ada).destroy_all.size; end,
    left: Comment.where(commentable: ada).count, total: Comment.count,
    books: Book.where(author: ada).count, assoc_exists: Author.where.associated(:comments).distinct.count, 
    missing_comments: names(Author.where.missing(:comments)),
    book_comments: titles(Book.where.associated(:comments).distinct) }
end

wanted = STEPS.keys if wanted.empty?
STEPS.sort_by { |k, _| k }.each do |id, f|
  next unless wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
