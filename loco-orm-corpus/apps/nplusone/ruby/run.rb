# N+1 guards (D1907), ActiveRecord side. Loco's migrations own the schema.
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
  has_many :reviews, inverse_of: false  # no automatic inverse: a lazily read review does not already hold its book
end
class Review < ActiveRecord::Base
  belongs_to :book
end
class Tag < ActiveRecord::Base
  self.strict_loading_by_default = true
end

# `ok`, or the violation as [owner, association]
def outcome
  yield
  "ok"
rescue ActiveRecord::StrictLoadingViolationError => e
  m = e.message.match(/`(\w+)` is marked.*named `:(\w+)`/)
  { violation: [m[1], m[2]] }
end

STEPS = {}

STEPS["S01"] = lambda do
  books = Book.strict_loading.order(:id).to_a
  lazy_author = outcome { books[0].author }
  lazy_reviews = outcome { books[0].reviews.to_a }
  pre = Book.strict_loading.preload(:author).order(:id).to_a
  { strict: books.all?(&:strict_loading?), lazy_author: lazy_author, lazy_reviews: lazy_reviews,
    preloaded_author: pre[0].author.name, preloaded_still_strict: pre[0].strict_loading?,
    preloaded_then_reviews: outcome { pre[0].reviews.to_a } }
end

STEPS["S02"] = lambda do
  book = Book.find(1)
  plain = outcome { book.author }
  book = Book.find(1)
  book.strict_loading!
  { plain: plain, marked: book.strict_loading?, lazy: outcome { book.author } }
end

STEPS["S03"] = lambda do
  author = Author.find(1)
  lazy_option = outcome { author.strict_books.to_a }
  lazy_plain = outcome { author.books.to_a }
  pre = Author.preload(:strict_books).order(:id).to_a
  { lazy_strict_books: lazy_option, lazy_books: lazy_plain, owner_strict: pre[0].strict_loading?,
    children_strict: pre[0].strict_books.map(&:strict_loading?) }
end

STEPS["S04"] = lambda do
  tags = Tag.order(:id).to_a
  { all_strict: tags.map(&:strict_loading?), found_strict: Tag.find(2).strict_loading?, book_strict: Book.find(1).strict_loading? }
end

STEPS["S05"] = lambda do
  authors = Author.strict_loading.preload(books: :reviews).order(:id).to_a
  books = authors[0].books
  { authors: authors.map(&:strict_loading?), books: books.map(&:strict_loading?), reviews: books[0].reviews.map(&:strict_loading?) }
end

STEPS["S06"] = lambda do
  events = []
  sub = ActiveSupport::Notifications.subscribe("strict_loading_violation.active_record") do |*args|
    payload = args.last
    events << [payload[:owner].name, payload[:reflection].name.to_s]
  end
  books = Book.strict_loading.order(:id).to_a
  raised = outcome { books[0].author }
  ActiveRecord.action_on_strict_loading_violation = :log
  logged = books[0].author&.name
  again = books[1].reviews.to_a.size
  ActiveRecord.action_on_strict_loading_violation = :raise
  raised_again = outcome { Book.strict_loading.order(:id).first.author }
  ActiveSupport::Notifications.unsubscribe(sub)
  { raised: raised, logged_read: logged, logged_collection: again, raised_again: raised_again, events: events }
end

STEPS["S07"] = lambda do
  books = Book.strict_loading.order(:id).to_a
  ActiveRecord::Associations::Preloader.new(records: books, associations: :author).call
  { author: books[0].author.name, still_strict: books[0].strict_loading?, reviews_lazy: outcome { books[0].reviews.to_a } }
end

STEPS["S08"] = lambda do
  book = Book.find(1)
  book.strict_loading!(mode: :n_plus_one_only)
  author = book.author&.name
  reviews = book.reviews.to_a
  child = outcome { reviews[0].book }
  { "strict?": book.strict_loading?, author: author, reviews: reviews.size,
    children_strict: reviews.map(&:strict_loading?), child_lazy: child }
end

travel_to(NOW) do
  (wanted.empty? ? STEPS.keys : wanted).each do |id|
    puts({ step: id, value: STEPS.fetch(id).call }.to_json)
  end
end
