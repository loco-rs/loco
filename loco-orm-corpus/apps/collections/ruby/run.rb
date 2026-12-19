# Collections corpus app, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

module Titled
  def titled(title) = where(title: title)
end

class Shelf < ActiveRecord::Base
  has_many :books, extend: Titled do
    def cheap = where("pages < 100")
  end
end

class Book < ActiveRecord::Base
  belongs_to :shelf, optional: true
  has_many :loans
  has_many :readers, through: :loans
end

class Reader < ActiveRecord::Base
  has_many :loans
end

class Loan < ActiveRecord::Base
  belongs_to :book
  belongs_to :reader
end

def label(e)
  case e
  when ActiveRecord::CheckViolation then "check_violation"
  when ActiveRecord::NotNullViolation then "not_null_violation"
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::RecordNotFound then "not_found"
  else "#{e.class}:#{e.message}"
  end
end

# The statements a block sends, by kind (transaction control and schema reads are not counted).
def measure
  kinds = Hash.new(0)
  sub = ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
    next if payload[:name] == "SCHEMA" || payload[:cached]
    sql = payload[:sql].lstrip.upcase
    k = if sql.start_with?("SELECT COUNT") then "count"
        elsif sql.start_with?("SELECT") then "select"
        elsif sql.start_with?("INSERT") then "insert"
        elsif sql.start_with?("UPDATE") then "update"
        elsif sql.start_with?("DELETE") then "delete"
        end
    kinds[k] += 1 if k
  end
  value = yield
  [value, kinds]
ensure
  ActiveSupport::Notifications.unsubscribe(sub)
end

def m(&blk) = measure(&blk).then { |v, k| [v, k] }

STEPS = {}

STEPS["C01"] = lambda do
  built = Shelf.find(1).books.build(title: "new", pages: 1)
  s1 = Shelf.find(1)
  created = s1.books.create(title: "made", pages: 5)
  count = s1.books.count
  bad = begin
    Shelf.find(1).books.create!(title: "bad", pages: -1)
    "ok"
  rescue ActiveRecord::ActiveRecordError => e
    { error: label(e) }
  end
  s2 = Shelf.find(2)
  s2.books << Book.find(5)
  moved = Book.find(5)
  { build: { persisted: built.persisted?, shelf_id: built.shelf_id, title: built.title },
    create: { persisted: created.persisted?, shelf_id: created.shelf_id, count: count },
    create_bang: bad,
    push: { shelf_id: moved.shelf_id, count: s2.books.count } }
end

STEPS["C02"] = lambda do
  fresh = -> { Shelf.find(1) }
  s = fresh.call
  size_unloaded = m { s.books.size }
  s = fresh.call
  length_unloaded = m { s.books.length }
  s = fresh.call
  count_unloaded = m { s.books.count }
  s = fresh.call
  s.books.load
  size_loaded = m { s.books.size }
  length_loaded = m { s.books.length }
  count_loaded = m { s.books.count }
  { size_unloaded: size_unloaded, length_unloaded: length_unloaded, count_unloaded: count_unloaded,
    size_loaded: size_loaded, length_loaded: length_loaded, count_loaded: count_loaded }
end

STEPS["C03"] = lambda do
  { "full" => 1, "empty" => 3 }.to_h do |name, id|
    s = Shelf.find(id)
    r = { empty_unloaded: m { s.books.empty? }, any_unloaded: m { s.books.any? },
          many_unloaded: m { s.books.many? } }
    s = Shelf.find(id)
    s.books.load
    r.merge!(empty_loaded: m { s.books.empty? }, any_loaded: m { s.books.any? },
             many_loaded: m { s.books.many? })
    [name, r]
  end
end

STEPS["C04"] = lambda do
  { "full" => 1, "empty" => 3 }.to_h do |name, id|
    s = Shelf.find(id)
    r = { first_unloaded: m { s.books.first&.id }, last_unloaded: m { s.books.last&.id },
          first2_unloaded: m { s.books.first(2).map(&:id) } }
    s = Shelf.find(id)
    s.books.load
    r.merge!(first_loaded: m { s.books.first&.id }, last_loaded: m { s.books.last&.id })
    [name, r]
  end
end

def tables
  { loans: Loan.count, readers: Reader.count, book1_readers: Book.find(1).readers.order(:id).pluck(:id) }
end

STEPS["C05"] = lambda do
  book = Book.find(1)
  r1 = Reader.find(1)
  r2 = Reader.find(2)
  before = tables
  book.readers.delete(r1)
  after_delete = tables
  book.readers.destroy(r2)
  { before: before, after_delete: after_delete, after_destroy: tables }
end

STEPS["C06"] = lambda do
  s = Shelf.find(2)
  b4 = Book.find(4)
  b5 = Book.find(5)
  s.books.replace([b5, b4])
  first = Shelf.find(2).books.pluck(:id).sort
  s.books.replace([b5])
  second = Shelf.find(2).books.pluck(:id).sort
  b4_after = Book.find(4)
  fresh = Shelf.find(2)
  loaded_new = fresh.books.loaded?
  fresh.books.load
  loaded_after_load = fresh.books.loaded?
  len = fresh.books.length
  fresh.books.reset
  loaded_after_reset = fresh.books.loaded?
  fresh.books.reload
  { after_first: first, after_second: second, book4_shelf: b4_after.shelf_id,
    loaded: [loaded_new, loaded_after_load, loaded_after_reset, fresh.books.loaded?],
    len: [len, fresh.books.length] }
end

STEPS["C07"] = lambda do
  s = Shelf.find(1)
  { cheap: s.books.cheap.order(:id).map(&:id), titled: s.books.titled("beta").map(&:id),
    chained_count: s.books.cheap.titled("alpha").count }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
