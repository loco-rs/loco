# nplusonex, ActiveRecord side (D2111). Loco's migrations own the schema.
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
  has_many :strict_books, class_name: "Book", foreign_key: :author_id, strict_loading: true
end
class Book < ActiveRecord::Base
  belongs_to :author
  has_many :reviews, inverse_of: false
end
class Review < ActiveRecord::Base
  belongs_to :book
end
class Tag < ActiveRecord::Base
  self.strict_loading_by_default = true
end
class Mentor < ActiveRecord::Base
  self.table_name = "authors"
  has_many :books, foreign_key: :author_id
  self.strict_loading_by_default = true
  self.strict_loading_mode = :n_plus_one_only
end

def message
  yield
  nil
rescue ActiveRecord::StrictLoadingViolationError => e
  e.message
end

def outcome
  yield
  "ok"
rescue ActiveRecord::StrictLoadingViolationError
  "violation"
end

def na(why) = { "n_a" => why }

STEPS = {}

# N01 the exact text of the violation, for each kind of lazy read.
STEPS["N01"] = lambda do
  book = Book.strict_loading.first
  author = Author.strict_loading.first
  { belongs_to: message { book.author }, has_many: message { book.reviews.to_a }, has_many_on_author: message { author.books.to_a },
    association_option: message { Author.find(1).strict_books.to_a } }
end

# N02 reload keeps the mark; so does a record found through a strict relation.
STEPS["N02"] = lambda do
  book = Book.strict_loading.first
  reloaded = book.reload
  { before: book.strict_loading?, after_reload: reloaded.strict_loading?, lazy_after_reload: outcome { reloaded.author },
    plain_then_marked: begin
      b = Book.first
      [b.strict_loading?, b.strict_loading!, b.strict_loading?]
    end }
end

# N03 every finder of a strict relation marks its rows.
STEPS["N03"] = lambda do
  rel = Book.strict_loading
  { first: rel.first.strict_loading?, last: rel.last.strict_loading?, take: rel.take.strict_loading?, find: rel.find(1).strict_loading?,
    find_by: rel.find_by(id: 2).strict_loading?, pluck_ok: rel.pluck(:title).size, where: rel.where(id: 1).first.strict_loading?,
    order_then: rel.order(:id).limit(2).map(&:strict_loading?), merged: Book.where(id: 1).merge(rel).first.strict_loading?,
    chained_before: Book.strict_loading.where(id: 1).first.strict_loading?, none: Book.first.strict_loading? }
end

# N04 a model that is strict by default: every row, however it is read.
STEPS["N04"] = lambda do
  { tags: Tag.all.map(&:strict_loading?), first: Tag.first.strict_loading?, find: Tag.find(1).strict_loading?,
    new_record: na("a create shape is not a record: there is nothing to read lazily from it"), by_default_new: Tag.new.strict_loading? }
end

# N05 a strict record reads what was preloaded, and what a preload loaded is itself strict only when marked.
STEPS["N05"] = lambda do
  authors = Author.strict_loading.preload(:books).order(:id).to_a
  { author_strict: authors.map(&:strict_loading?), books_strict: authors.first.books.map(&:strict_loading?),
    books: authors.first.books.map(&:title).sort, lazy_reviews: outcome { authors.first.books.first.reviews.to_a } }
end

# N06 strict_loading!(false) on a record, strict_loading(false) on a relation, and the class-level mode.
STEPS["N06"] = lambda do
  tag = Tag.first
  tag_before = tag.strict_loading?
  tag.strict_loading!(false)
  book = Book.strict_loading.first
  book_before = book.strict_loading?
  book.strict_loading!(false)
  rel = Book.strict_loading(false).first
  both = Book.strict_loading.strict_loading(false).first
  mentor = Mentor.find(1)
  books = mentor.books.to_a
  { tag_off: [tag_before, tag.strict_loading?],
    book_off: [book_before, book.strict_loading?, outcome { book.author }],
    relation_off: [rel.strict_loading?, outcome { rel.author }],
    marked_then_off: [both.strict_loading?, outcome { both.reviews.to_a }],
    rails_claims: [tag.strict_loading?, book.strict_loading?, rel.strict_loading?] == [false, false, false],
    mode_class: { strict: mentor.strict_loading?, books: books.size, rows_strict: books.map(&:strict_loading?),
                  nested: outcome { books.first.reviews.to_a } } }
end

travel_to(NOW) do
  (wanted.empty? ? STEPS.keys : wanted).each do |id|
    puts({ step: id, value: STEPS.fetch(id).call }.to_json)
  end
end
