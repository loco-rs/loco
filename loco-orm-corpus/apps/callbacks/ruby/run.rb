# Callbacks, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [C01 ..]` prints one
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

class Entry < ActiveRecord::Base; end

class Post < ActiveRecord::Base
  def log(e) = LOG << e
  def halt?(stage) = title == "halt:#{stage}"

  before_validation { log("before_validation"); throw(:abort) if halt?("before_validation") }
  before_validation(on: :create) { log("before_validation_on_create") }
  before_validation(on: :update) { log("before_validation_on_update") }
  validate { log("validate") }
  after_validation { log("after_validation") }
  before_save { log("before_save"); throw(:abort) if halt?("before_save") }
  before_save { log("before_save_if") if title == "cond" }
  before_save { log("before_save_unless") unless title == "cond" }
  around_save do |_, blk|
    log("around_save:before")
    blk.call
    log("around_save:after")
  end
  before_create { log("before_create"); throw(:abort) if halt?("before_create") }
  around_create do |_, blk|
    log("around_create:before")
    blk.call
    log("around_create:after")
  end
  after_create { log("after_create") }
  before_update { log("before_update"); throw(:abort) if halt?("before_update") }
  around_update do |_, blk|
    log("around_update:before")
    blk.call
    log("around_update:after")
  end
  after_update { log("after_update") }
  after_save do
    log("after_save")
    raise "raise in after_save" if title == "raise"
  end
  after_touch { log("after_touch") }
  before_destroy { log("before_destroy"); throw(:abort) if halt?("before_destroy") }
  around_destroy do |_, blk|
    log("around_destroy:before")
    blk.call
    log("around_destroy:after")
  end
  after_destroy { log("after_destroy") }
  before_commit { log("before_commit") }
  after_commit { log("after_commit") }
  after_commit(on: :create) { log("after_commit_on_create") }
  after_commit(on: :update) { log("after_commit_on_update") }
  after_commit(on: :destroy) { log("after_commit_on_destroy") }
  after_rollback { log("after_rollback") }
  # the log table: written on the write's transaction
  after_save { Entry.create!(msg: "#{new_record_before_save? ? 'Create' : 'Update'} #{title}") }

  def new_record_before_save? = saved_change_to_id?
end

def take
  out = LOG.dup
  LOG.clear
  out
end

def titles = Post.order(:id).pluck(:title)

def make(title)
  p = Post.create!(title: title, hits: 0)
  LOG.clear
  p
end

STEPS = {}

STEPS["C01"] = lambda do
  LOG.clear
  p = Post.create(title: "one", hits: 0)
  { "log" => take, "ok" => p.persisted? }
end

STEPS["C02"] = lambda do
  p = make("two")
  r = p.update(title: "two b")
  { "log" => take, "ok" => r }
end

STEPS["C03"] = lambda do
  p = make("three")
  r = p.update(title: "three")
  { "log" => take, "ok" => r }
end

STEPS["C04"] = lambda do
  p = make("four")
  r = p.destroy
  { "log" => take, "ok" => !!r, "left" => titles.include?("four") }
end

STEPS["C05"] = lambda do
  p = make("five")
  r = p.touch
  { "log" => take, "ok" => r }
end

def halted(stage)
  LOG.clear
  r = Post.create(title: "halt:#{stage}", hits: 0)
  log = take
  { "log" => log, "failed" => !r.persisted?, "stored" => titles.any? { |t| t.start_with?("halt:") } }
end

STEPS["C06"] = -> { halted("before_validation") }
STEPS["C07"] = -> { halted("before_save") }
STEPS["C08"] = -> { halted("before_create") }

STEPS["C09"] = lambda do
  p = make("nine")
  r = p.update(title: "halt:before_update")
  log = take
  { "log" => log, "failed" => !r, "title" => Post.find_by(title: "nine")&.title }
end

STEPS["C10"] = lambda do
  # a stray earlier row is destroyed first, as the Loco side does
  p0 = make("halt:before_destroy")
  p0.destroy
  log = take
  p = make("halt:before_destroy")
  r = p.destroy
  { "log" => [log, take], "failed" => !r, "stored" => titles.count("halt:before_destroy") }
end

STEPS["C11"] = lambda do
  make("eleven")
  n = Post.where(title: "eleven").update_all(hits: 9, updated_at: Time.utc(2026, 2, 1))
  d = Post.where(title: "eleven").delete_all
  { "log" => take, "updated" => n, "deleted" => d }
end

STEPS["C12"] = lambda do
  a = make("twelve-a")
  b = make("twelve-b")
  Post.transaction do
    Post.create!(title: "twelve-new", hits: 0)
    b.update!(title: "twelve-b2")
    a.destroy!
  end
  { "log" => take, "ok" => true }
end

STEPS["C13"] = lambda do
  a = make("thirteen-a")
  b = make("thirteen-b")
  failed = begin
    Post.transaction do
      Post.create!(title: "thirteen-new", hits: 0)
      b.update!(title: "thirteen-b2")
      a.destroy!
      raise "rollback"
    end
    false
  rescue RuntimeError
    true
  end
  { "log" => take, "failed" => failed, "titles" => titles.select { |t| t.start_with?("thirteen") } }
end

STEPS["C14"] = lambda do
  Post.transaction do
    Post.create!(title: "fourteen-outer", hits: 0)
    begin
      Post.transaction(requires_new: true) do
        Post.create!(title: "fourteen-inner", hits: 0)
        raise "inner"
      end
    rescue RuntimeError
      nil
    end
  end
  { "log" => take, "ok" => true, "titles" => titles.select { |t| t.start_with?("fourteen") } }
end

STEPS["C15"] = lambda do
  LOG.clear
  failed = begin
    Post.create(title: "raise", hits: 0)
    false
  rescue RuntimeError
    true
  end
  { "log" => take, "failed" => failed, "stored" => titles.include?("raise") }
end

STEPS["C16"] = lambda do
  LOG.clear
  Post.create!(title: "cond", hits: 0)
  a = take
  Post.create!(title: "plain", hits: 0)
  { "cond" => a, "plain" => take }
end

STEPS["C17"] = lambda do
  p = make("seventeen")
  p.update!(title: "seventeen b")
  u = take
  p.destroy!
  { "update" => u, "destroy" => take }
end

STEPS["C18"] = lambda do
  LOG.clear
  before = Entry.count
  begin
    Post.transaction do
      Post.create!(title: "eighteen-a", hits: 0)
      raise "rollback"
    end
  rescue RuntimeError
    nil
  end
  after_fail = Entry.count
  Post.create!(title: "eighteen-b", hits: 0)
  msgs = Entry.order(:id).pluck(:msg).select { |m| m.include?("eighteen") }
  LOG.clear
  { "rolled_back_added" => after_fail - before, "msgs" => msgs }
end

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
