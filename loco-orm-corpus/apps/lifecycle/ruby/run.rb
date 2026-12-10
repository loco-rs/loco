# Lifecycle, ActiveRecord side (XF, D1885). `ruby run.rb <sqlite-path|pg-url> [LC01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.run_after_transaction_callbacks_in_order_defined = true # Rails 8.1 new-app default; loco-orm's pool default (D2108)

unless DIALECT == :postgres
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

NOW = Time.utc(2026, 12, 10, 12, 0, 0)
class << Time
  def now(**) = NOW.dup
end

$log = []
def log(e) = $log << e

class Note < ActiveRecord::Base; end

class Item < ActiveRecord::Base
  has_many :notes, dependent: :destroy
  validates :title, presence: true
  before_validation { log("before_validation") }
  after_validation { log("after_validation") }
  before_save { log("before_save") }
  before_create { log("before_create") }
  after_create { log("after_create") }
  before_update { log("before_update") }
  after_update { log("after_update") }
  after_save { log("after_save") }
  before_destroy { log("before_destroy") }
  after_destroy { log("after_destroy") }
  after_commit { log("after_commit") }
  after_rollback { log("after_rollback") }
end

$sql = []
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
  s = payload[:sql]
  $sql << s if s.start_with?("UPDATE ", "INSERT ", "DELETE ")
end

def columns(sql)
  if sql.start_with?("DELETE FROM ")
    { table: sql.delete_prefix("DELETE FROM ").split.first.delete('"'), delete: true }
  elsif sql.start_with?("INSERT INTO ")
    rest = sql.delete_prefix("INSERT INTO ")
    inner = rest[(rest.index("(") + 1)...(rest.index(") VALUES") || rest.length)]
    { table: rest.split.first.delete('"'), insert: inner.split(",").map { |c| c.strip.delete('"') } }
  else
    { table: sql[/\AUPDATE "(\w+)"/, 1], update: sql.scan(/(?:SET |, )"(\w+)" = /).flatten }
  end
end

def take
  all = $sql
  $sql = []
  all.map { |s| columns(s) }
end

def take_log
  l = $log
  $log = []
  l
end

def ts(t) = t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")

def row(i) = [i.id, i.title, i.views, i.flagged, i.score, ts(i.updated_at)]

def done(extra) = { sql: take, log: take_log, then: extra }

STEPS = {}

STEPS["LC01"] = lambda do
  i = Item.find(1)
  i.increment!(:views)
  one = done(row(Item.find(1)))
  i.increment!(:views, 3)
  i.decrement!(:views, 2)
  more = done(row(Item.find(1)))
  i.increment!(:score)
  { increment: one, more: more, null_column: done(row(Item.find(1))) }
end

STEPS["LC02"] = lambda do
  Item.find(3).increment!(:views, touch: true)
  done(row(Item.find(3)))
end

STEPS["LC03"] = lambda do
  Item.find(2).toggle!(:flagged)
  done(row(Item.find(2)))
end

STEPS["LC04"] = lambda do
  Item.find(3).update_attribute(:title, "")
  attribute = done(row(Item.find(3)))
  refused = !Item.find(3).update(title: "")
  { update_attribute: attribute, update_refused: refused, after: done(row(Item.find(3))) }
end

STEPS["LC05"] = lambda do
  Item.find(4).update_column(:views, 50)
  one = done(row(Item.find(4)))
  Item.find(4).update_columns(title: "", score: 3)
  { update_column: one, update_columns: done(row(Item.find(4))) }
end

STEPS["LC06"] = lambda do
  Item.find(1).destroy
  notes = Note.count
  done({ items: Item.count, notes: notes })
end

STEPS["LC07"] = lambda do
  Item.find(3).delete
  done({ items: Item.count, notes: Note.count })
end

STEPS["LC08"] = lambda do
  Item.destroy_by(title: "dup")
  destroyed = done({ items: Item.count, notes: Note.count })
  n = Item.delete_by(title: "gone")
  { destroy_by: destroyed, delete_by: done({ n: n, items: Item.count }) }
end

STEPS["LC09"] = lambda do
  failed = !Item.create(title: "").persisted?
  done({ failed: failed, items: Item.count })
end

STEPS["LC10"] = lambda do
  i = Item.find(2)
  Item.transaction do
    i.destroy
    raise ActiveRecord::Rollback
  end
  done({ still_there: Item.exists?(2) })
end

STEPS["LC11"] = lambda do
  during = nil
  Item.transaction do
    made = Item.create!(title: "ghost")
    during = made.id > 0
    raise ActiveRecord::Rollback
  end
  done({ during: during, rows: Item.where(title: "ghost").count })
end

STEPS["LC12"] = lambda do
  { items: Item.order(:id).map { |i| row(i) }, notes: Note.order(:id).map { |n| [n.id, n.item_id, n.body] } }
end

STEPS["LC13"] = lambda do
  i = Item.new(title: "state")
  born = { new_record: i.new_record?, persisted: i.persisted? }
  i.save!
  saved = { new_record: i.new_record?, persisted: i.persisted?, previously_new_record: i.previously_new_record? }
  i.destroy
  destroyed = { destroyed: i.destroyed?, frozen: i.frozen?, persisted: i.persisted?, previously_persisted: i.previously_persisted? }
  ghost = nil
  Item.transaction do
    ghost = Item.create!(title: "g2")
    raise ActiveRecord::Rollback
  end
  rolled_back = { new_record: ghost.new_record?, persisted: ghost.persisted?, id_nil: ghost.id.nil?, destroyed: ghost.destroyed? }
  take
  take_log
  { born: born, saved: saved, destroyed: destroyed, rolled_back: rolled_back }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
