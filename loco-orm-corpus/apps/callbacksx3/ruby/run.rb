# Callbacks, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [X01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

NOW = Time.utc(2026, 3, 1, 12, 0, 0)
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers
ActiveRecord.default_timezone = :utc
travel_to NOW

LOG = []
def log(e) = LOG << e

class Publisher < ActiveRecord::Base
  after_touch { log("publisher:after_touch:#{name}") }
end

class Author < ActiveRecord::Base
  belongs_to :publisher, optional: true, touch: true
  before_destroy do
    log("author:before_destroy:#{name}")
    throw(:abort) if name.start_with?("guard")
  end
  has_many :books, dependent: :destroy
  after_destroy { log("author:after_destroy:#{name}") }
  after_touch { log("author:after_touch:#{name}") }
end

class Book < ActiveRecord::Base
  belongs_to :author, touch: true
  after_touch { log("book:after_touch:#{title}") }
  before_destroy { log("book:before_destroy:#{title}") }
  after_destroy { log("book:after_destroy:#{title}") }
end

class Owner < ActiveRecord::Base
  has_many :parcels, dependent: :destroy
  before_destroy do
    log("owner:before_destroy:#{name}")
    throw(:abort) if name.start_with?("guard")
  end
end

class Parcel < ActiveRecord::Base
  belongs_to :owner
  before_destroy { log("parcel:before_destroy:#{label}") }
  after_destroy { log("parcel:after_destroy:#{label}") }
end

class Task < ActiveRecord::Base
  def halts?(stage) = title == "halt:#{stage}"

  before_save { log("before_save_1") }
  around_save do |_, blk|
    log("around_save_1:before")
    blk.call unless halts?("around_save_1")
    log("around_save_1:after")
  end
  around_save do |_, blk|
    log("around_save_2:before")
    blk.call unless halts?("around_save_2")
    log("around_save_2:after")
  end
  before_save { log("before_save_2") }
  around_create do |_, blk|
    log("around_create:before")
    blk.call unless halts?("around_create")
    log("around_create:after")
  end
  around_update do |_, blk|
    log("around_update:before")
    blk.call unless halts?("around_update")
    log("around_update:after")
  end
  after_save { log("after_save") }
  around_destroy do |_, blk|
    log("around_destroy:before")
    blk.call unless halts?("around_destroy")
    log("around_destroy:after")
  end
  before_destroy { log("before_destroy") }
  after_destroy { log("after_destroy") }
end

def take
  out = LOG.dup
  LOG.clear
  out
end

def task_titles = Task.order(:id).pluck(:title)

def make_task(title)
  t = Task.create!(title: title)
  LOG.clear
  t
end

def failure
  yield
  nil
rescue ActiveRecord::RecordNotSaved => e
  { "kind" => "not_saved", "message" => e.message }
rescue ActiveRecord::RecordNotDestroyed => e
  { "kind" => "not_destroyed", "message" => e.message }
rescue ActiveRecord::RecordInvalid => e
  { "kind" => "invalid", "message" => e.message }
end

def ts(t) = t&.utc&.strftime("%Y-%m-%d %H:%M:%S UTC")

STEPS = {}

STEPS["X01"] = lambda do
  LOG.clear
  err = failure { Task.create!(title: "halt:around_save_1") }
  { "log" => take, "error" => err, "stored" => task_titles }
end

STEPS["X02"] = lambda do
  LOG.clear
  err = failure { Task.create!(title: "halt:around_save_2") }
  { "log" => take, "error" => err, "stored" => task_titles }
end

STEPS["X03"] = lambda do
  LOG.clear
  err = failure { Task.create!(title: "halt:around_create") }
  { "log" => take, "error" => err, "stored" => task_titles }
end

STEPS["X04"] = lambda do
  t = make_task("four")
  err = failure { t.update!(title: "halt:around_update") }
  { "log" => take, "error" => err, "stored" => task_titles }
end

STEPS["X05"] = lambda do
  t = make_task("halt:around_destroy")
  err = failure { t.destroy! }
  { "log" => take, "error" => err, "stored" => task_titles }
end

def stamps
  {
    "publisher" => ts(Publisher.find(1).updated_at),
    "authors" => Author.order(:id).map { |a| ts(a.updated_at) },
    "books" => Book.order(:id).map { |b| [b.title, ts(b.updated_at), ts(b.seen_at)] }
  }
end

STEPS["X06"] = lambda do
  book = Book.find(1)
  LOG.clear
  book.touch
  { "log" => take, "stamps" => stamps }
end

STEPS["X07"] = lambda do
  LOG.clear
  book = Book.create!(author_id: 1, title: "second")
  created = take
  book.update!(title: "second b")
  updated = take
  book.update!(title: "second b")
  unchanged = take
  book.destroy!
  destroyed = take
  { "created" => created, "updated" => updated, "unchanged" => unchanged, "destroyed" => destroyed, "stamps" => stamps }
end

STEPS["X08"] = lambda do
  book = Book.find(1)
  LOG.clear
  book.touch(:seen_at, time: NOW + 3600)
  { "log" => take, "stamps" => stamps }
end

def counts
  { "authors" => Author.count, "books" => Book.count, "owners" => Owner.count, "parcels" => Parcel.count }
end

STEPS["X09"] = lambda do
  guard = Author.create!(name: "guard")
  Book.create!(author: guard, title: "g1")
  LOG.clear
  err = failure { guard.destroy! }
  halted = take
  plain = Author.create!(name: "plain")
  Book.create!(author: plain, title: "p1")
  Book.create!(author: plain, title: "p2")
  LOG.clear
  err2 = failure { plain.destroy! }
  { "halted" => halted, "error" => err, "ok" => take, "error_ok" => err2, "counts" => counts }
end

STEPS["X10"] = lambda do
  guard = Owner.create!(name: "guard")
  Parcel.create!(owner: guard, label: "a")
  Parcel.create!(owner: guard, label: "b")
  LOG.clear
  err = failure { guard.destroy! }
  { "log" => take, "error" => err, "counts" => counts }
end

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
