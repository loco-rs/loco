# Inverses (D1913), ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Author < ActiveRecord::Base
  has_many :books # the inverse is found automatically (Loco writes `inverse_of = author`)
  has_many :plain_books, class_name: "Book", foreign_key: :author_id, inverse_of: false
  has_many :recent_books, -> { where("year >= 2000") }, class_name: "Book", foreign_key: :author_id
  has_many :scoped_inverse_books, -> { where("year >= 2000") }, class_name: "Book", foreign_key: :author_id, inverse_of: :author
  has_one :profile
  has_many :notes, as: :subject, inverse_of: :subject
end
class Book < ActiveRecord::Base
  belongs_to :author, inverse_of: :books # belongs_to finds no has_many inverse by itself; it is declared
end
class Profile < ActiveRecord::Base
  belongs_to :author
end
class Note < ActiveRecord::Base
  belongs_to :subject, polymorphic: true
end

$selects = 0
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
  $selects += 1 if payload[:name] != "SCHEMA" && payload[:sql].lstrip.upcase.start_with?("SELECT")
end

def selects = $selects

STEPS = {}

STEPS["V01"] = lambda do
  before = selects
  authors = Author.preload(:books).order(:id).to_a
  loaded = selects - before
  pairs = authors.flat_map { |a| a.books.map { |b| [b.title, b.author.name] } }
  { statements_to_load: loaded, statements_to_read_inverse: selects - before - loaded, pairs: pairs }
end

STEPS["V02"] = lambda do
  author = Author.find(1)
  before = selects
  books = author.plain_books.to_a
  names = books.map { |b| b.author.name }
  { books: books.size, parents: names, statements: selects - before, has_inverse: !!Author.reflect_on_association(:plain_books).inverse_of }
end

STEPS["V03"] = lambda do
  author = Author.find(2)
  before = selects
  books = author.books.order(:id).to_a
  { names: books.map { |b| b.author.name }, statements: selects - before }
end

STEPS["V04"] = lambda do
  books = Book.preload(:author).order(:id).to_a
  { author_of_first: books[0].author.name, has_inverse: !!Book.reflect_on_association(:author).inverse_of,
    has_many_loaded_from_belongs_to: books[0].author.association(:books).loaded? }
end

STEPS["V05"] = lambda do
  before = selects
  authors = Author.preload(:profile).order(:id).to_a
  loaded = selects - before
  back = authors.map { |a| a.profile&.author&.name }
  { statements_to_load: loaded, back: back, extra: selects - before - loaded }
end

STEPS["V06"] = lambda do
  author = Author.find(1)
  before = selects
  recent = author.recent_books.to_a
  lazily = recent.map { |b| b.author.name }
  without = selects - before
  before = selects
  with_inverse = author.scoped_inverse_books.to_a
  names = with_inverse.map { |b| b.author.name }
  { recent: recent.size, lazy_parents: lazily, statements_without_inverse: without, with_inverse: names,
    statements_with_inverse: selects - before,
    has_inverse: [!!Author.reflect_on_association(:recent_books).inverse_of, !!Author.reflect_on_association(:scoped_inverse_books).inverse_of] }
end

STEPS["V07"] = lambda do
  before = selects
  authors = Author.preload(:notes).order(:id).to_a
  loaded = selects - before
  subjects = authors.map { |a| a.notes.map { |n| "#{n.subject.class.name}:#{n.subject.name}" }.sort }
  lazy = Author.find(1).notes.order(:id).to_a
  lazy_subjects = lazy.map { |n| "#{n.subject.class.name}:#{n.subject.name}" }
  { statements_to_load: loaded, bodies: authors.map { |a| a.notes.map(&:body).sort }, subjects: subjects,
    lazy_subjects: lazy_subjects, extra_statements: selects - before - loaded - 1 }
end

STEPS["V08"] = lambda do
  r = ->(name) { !!Author.reflect_on_association(name).inverse_of }
  { books: r.(:books), plain_books: r.(:plain_books), recent_books: r.(:recent_books), scoped_inverse_books: r.(:scoped_inverse_books),
    profile: r.(:profile), book_author: !!Book.reflect_on_association(:author).inverse_of,
    books_inverse_is_belongs_to: Author.reflect_on_association(:books).inverse_of.macro == :belongs_to }
end

STEPS["V09"] = lambda do
  author = Author.find(2)
  before = selects
  author.books.build(title: "Built", year: 2024)
  { statements: selects - before }
end

travel_to(NOW) do
  (wanted.empty? ? STEPS.keys : wanted).each do |id|
    puts({ step: id, value: STEPS.fetch(id).call }.to_json)
  end
end
