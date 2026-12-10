# Callback halting, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [H01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.run_after_transaction_callbacks_in_order_defined = true # Rails 8.1 new-app default; loco-orm's pool default (D2108)

NOW = Time.utc(2026, 3, 1, 12, 0, 0)
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers
ActiveRecord.default_timezone = :utc
travel_to NOW

LOG = []

class Note < ActiveRecord::Base
  def log(e) = LOG << e
  def halt?(stage) = title == "halt:#{stage}"

  before_validation { log("before_validation"); throw(:abort) if halt?("before_validation") }
  validate { log("validate") }
  after_validation { log("after_validation") }
  before_save { log("before_save_1"); throw(:abort) if halt?("before_save_1") }
  before_save { log("before_save_2"); throw(:abort) if halt?("before_save_2") }
  before_save { log("before_save_3") }
  around_save do |_, blk|
    log("around_save_1:before")
    blk.call
    log("around_save_1:after")
  end
  around_save do |_, blk|
    log("around_save_2:before")
    blk.call
    log("around_save_2:after")
  end
  before_create { log("before_create"); throw(:abort) if halt?("before_create") }
  after_create { log("after_create") }
  before_update { log("before_update"); throw(:abort) if halt?("before_update") }
  after_update { log("after_update") }
  after_save do
    log("after_save_1")
    raise "raise in after_save" if title == "raise"
  end
  after_save { log("after_save_2") }
  before_destroy { log("before_destroy_1"); throw(:abort) if halt?("before_destroy_1") }
  before_destroy { log("before_destroy_2"); throw(:abort) if halt?("before_destroy_2") }
  around_destroy do |_, blk|
    log("around_destroy:before")
    blk.call
    log("around_destroy:after")
  end
  after_destroy { log("after_destroy") }
  after_commit { log("after_commit") }
  after_rollback { log("after_rollback") }
  # written last, run first
  before_validation(prepend: true) { log("before_validation_prepended") }
  before_save(prepend: true) { log("before_save_prepended") }
  around_save(prepend: true) do |_, blk|
    log("around_save_prepended:before")
    blk.call
    log("around_save_prepended:after")
  end
  before_destroy(prepend: true) { log("before_destroy_prepended") }
  # Rails forces prepend on every after_* callback: this keeps the definition order
  after_save(prepend: true) { log("after_save_prepend_ignored") }
end

def take
  out = LOG.dup
  LOG.clear
  out
end

def titles = Note.order(:id).pluck(:title)

def make(title)
  n = Note.create!(title: title, hits: 0)
  LOG.clear
  n
end

# What a failed write raised, in the names the Loco side maps to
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

STEPS = {}

STEPS["H01"] = lambda do
  LOG.clear
  r = Note.create(title: "halt:before_save_2", hits: 0)
  { "log" => take, "failed" => !r.persisted?, "stored" => titles.any? { |t| t.start_with?("halt:") } }
end

STEPS["H02"] = lambda do
  LOG.clear
  err = failure { Note.create!(title: "halt:before_create", hits: 0) }
  { "log" => take, "error" => err }
end

STEPS["H03"] = lambda do
  n = make("three")
  plain = n.update(title: "halt:before_update")
  first = take
  err = failure { n.update!(title: "halt:before_update") }
  { "log" => [first, take], "failed" => !plain, "error" => err, "title" => Note.find_by(title: "three")&.title }
end

STEPS["H04"] = lambda do
  n = make("halt:before_destroy_2")
  id = n.id
  err = failure { n.destroy! }
  { "log" => take, "error" => err, "id" => id, "stored" => titles.count("halt:before_destroy_2") }
end

STEPS["H05"] = lambda do
  LOG.clear
  err = failure { Note.create!(title: "halt:before_validation", hits: 0) }
  { "log" => take, "error" => err }
end

STEPS["H06"] = lambda do
  LOG.clear
  a = Note.create(title: "halt:before_save_1", hits: 0)
  first = take
  b = Note.create(title: "halt:before_create", hits: 0)
  { "before_save_1" => first, "before_create" => take, "failed" => [!a.persisted?, !b.persisted?] }
end

STEPS["H07"] = lambda do
  LOG.clear
  r = Note.create(title: "seven", hits: 0)
  { "log" => take, "ok" => r.persisted? }
end

STEPS["H08"] = lambda do
  n = make("eight")
  n.update!(title: "eight b")
  u = take
  n.destroy!
  { "update" => u, "destroy" => take }
end

STEPS["H09"] = lambda do
  LOG.clear
  n = Note.find_by(title: "alpha")
  n.update_columns(hits: 5, title: "alpha b")
  after = Note.find_by(title: "alpha b")
  { "log" => take, "count" => 1, "hits" => after.hits, "updated_at" => after.updated_at.strftime("%Y-%m-%d") }
end

STEPS["H10"] = lambda do
  n = Note.find_by(title: "beta")
  n.update_column(:title, "halt:before_save_1")
  { "log" => take, "title" => Note.find_by(title: "halt:before_save_1").title }
end

STEPS["H11"] = lambda do
  LOG.clear
  failed = begin
    Note.create(title: "raise", hits: 0)
    false
  rescue RuntimeError
    true
  end
  { "log" => take, "failed" => failed, "stored" => titles.include?("raise") }
end

STEPS["H12"] = lambda do
  LOG.clear
  a = b = c = nil
  Note.transaction do
    a = Note.create(title: "twelve-a", hits: 0)
    b = Note.create(title: "halt:before_save_1", hits: 0)
    c = Note.create(title: "twelve-c", hits: 0)
  end
  { "log" => take, "ok" => [a.persisted?, b.persisted?, c.persisted?],
    "stored" => titles.count { |t| t.start_with?("twelve") } }
end

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
