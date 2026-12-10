# persistx, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [Q01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "active_support/testing/time_helpers"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.run_after_transaction_callbacks_in_order_defined = true # Rails 8.1 new-app default; loco-orm's pool default (D2108)
ActiveRecord.default_timezone = :utc
include ActiveSupport::Testing::TimeHelpers
NOW = Time.utc(2026, 3, 1, 12, 0, 0)
travel_to NOW

$history = []

class Post < ActiveRecord::Base
  validates :title, presence: true, length: { minimum: 3, maximum: 40 }
  before_validation { $history << "before_validation" }
  after_validation { $history << "after_validation" }
  before_save { $history << "before_save" }
  before_create { $history << "before_create" }
  after_create { $history << "after_create" }
  before_update { $history << "before_update" }
  after_update { $history << "after_update" }
  after_save { $history << "after_save" }
  after_commit { $history << "after_commit" }
end

$statements = 0
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
  next if payload[:name] == "SCHEMA" || payload[:name] == "TRANSACTION"
  $statements += 1 if payload[:sql].lstrip =~ /\A(select|insert|update|delete)\b/i
end

def na(why) = { "n_a" => why }
def take_history = $history.dup.tap { $history.clear }
def iso(t) = t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
def view(p)
  { "id" => p.id, "title" => p.title, "published" => p.published, "views" => p.views, "score" => p.score,
    "created" => iso(p.created_at), "updated" => iso(p.updated_at) }
end
def row(id) = view(Post.find(id))
def external(sql) = Post.connection.execute(sql)
def counted
  before = $statements
  yield
  $statements - before
end

STEPS = {}

# Q01 save: validation on, `save!` raising, `save(validate: false)`.
STEPS["Q01"] = lambda do
  p = Post.find(1)
  p.title = "x"
  ok = p.save
  invalid = { "saved" => ok, "errors" => p.errors.full_messages, "history" => take_history }
  q = Post.find(1)
  q.title = "x"
  bang = begin
    q.save!
    "ok"
  rescue ActiveRecord::RecordInvalid
    "validation"
  end
  bang = { "result" => bang, "history" => take_history }
  r = Post.find(1)
  r.title = "x"
  skipped = { "saved" => r.save(validate: false), "history" => take_history, "row" => row(1) }
  { "invalid" => invalid, "bang" => bang, "skipped" => skipped }
end

# Q02 update vs update!.
STEPS["Q02"] = lambda do
  p = Post.find(1)
  good = { "saved" => p.update(title: "ok title"), "history" => take_history, "row" => row(1) }
  blank = { "saved" => p.update(title: ""), "errors" => p.errors.full_messages, "history" => take_history,
            "row" => row(1) }
  bang = begin
    Post.find(1).update!(title: "")
    "ok"
  rescue ActiveRecord::RecordInvalid => e
    { "error" => "validation", "message" => e.message }
  end
  fine = Post.find(1).update!(title: "fine title")
  { "good" => good, "blank" => blank, "bang" => bang, "history" => take_history, "fine" => fine, "row" => row(1) }
end

# Q03 update_attribute: validation skipped, callbacks run, every dirty attribute written, updated_at set.
STEPS["Q03"] = lambda do
  external("update posts set title = 'x' where id = 2")
  p = Post.find(2)
  one = { "saved" => p.update_attribute(:published, false), "history" => take_history, "row" => row(2) }
  q = Post.find(2)
  q.title = "yy"
  two = { "saved" => q.update_attribute(:score, 11), "history" => take_history, "row" => row(2) }
  { "one" => one, "two" => two }
end

# Q04 toggle!: update_attribute under the hood.
STEPS["Q04"] = lambda do
  p = Post.find(3)
  p.toggle!(:published)
  a = { "published" => p.published, "history" => take_history, "row" => row(3) }
  p.toggle!(:published)
  b = { "published" => p.published, "history" => take_history }
  invalid = Post.find(2)
  invalid.toggle!(:published) # the stored title is invalid: validation is skipped
  { "on" => a, "off" => b, "invalid_row" => { "published" => invalid.published, "history" => take_history, "row" => row(2) } }
end

# Q05 increment!/decrement! without touch: update_counters, no callbacks, updated_at untouched.
STEPS["Q05"] = lambda do
  p = Post.find(1)
  steps = []
  step = lambda do |label, &blk|
    blk.call
    memory = p.views
    steps << { "label" => label, "history" => take_history, "row" => row(1) }
    raise "memory differs from the database" unless memory == Post.find(1).views
  end
  step.call("inc") { p.increment!(:views) }
  step.call("inc5") { p.increment!(:views, 5) }
  step.call("dec2") { p.decrement!(:views, 2) }
  q = Post.find(1)
  q.increment!(:score, 3)
  steps << { "label" => "score", "history" => take_history, "row" => row(1) }
  { "steps" => steps, "memory" => na("a record is a value: increment! is update_counters, then the record is read again (Rails' memory equals the stored value)") }
end

# Q06 increment!/decrement! with touch.
STEPS["Q06"] = lambda do
  a = Post.find(3)
  a.increment!(:views, 1, touch: true)
  one = { "history" => take_history, "row" => row(3) }
  b = Post.find(1)
  b.decrement!(:score, 1, touch: :created_at)
  two = { "history" => take_history, "row" => row(1) }
  { "touch_true" => one, "touch_column" => two }
end

# Q07 reload.
STEPS["Q07"] = lambda do
  p = Post.find(1)
  external("update posts set title = 'external', score = 77 where id = 1")
  stale = p.title
  p.title = "dirty"
  p.reload
  dirty = p.changed?
  raise "reload kept the change" if dirty
  tmp = Post.create!(title: "temp row")
  take_history
  external("delete from posts where id = #{tmp.id}")
  gone = begin
    tmp.reload
    "ok"
  rescue ActiveRecord::RecordNotFound
    "not_found"
  end
  { "stale" => stale, "reloaded" => view(p), "dirty_after_reload" => na("pending changes live in a changeset; reload answers a fresh record"),
    "deleted" => gone }
end

# Q08 save of an unchanged record sends no statement.
STEPS["Q08"] = lambda do
  p = Post.find(1)
  take_history
  n = counted { p.save }
  a = { "statements" => n, "history" => take_history, "updated" => iso(p.updated_at) }
  m = counted { p.update(title: p.title) }
  b = { "statements" => m, "history" => take_history }
  k = counted { p.update_attribute(:title, p.title) }
  c = { "statements" => k, "history" => take_history }
  { "save" => a, "same_value" => b, "update_attribute" => c }
end

# Q09 changed and changed back, touch on an unchanged record.
STEPS["Q09"] = lambda do
  p = Post.find(1)
  orig = p.title
  p.title = "temporary"
  p.title = orig
  changed = p.changed?
  n = counted { p.save }
  a = { "changed" => changed, "statements" => n, "history" => take_history }
  t = Post.find(3)
  m = counted { t.touch }
  b = { "statements" => m, "history" => take_history, "row" => row(3) }
  { "reverted" => a, "touch" => b }
end

# Q10 destroyed? / persisted? / previously_new_record? are types in Rust.
STEPS["Q10"] = lambda do
  Post.transaction do
    p = Post.new(title: "states")
    raise "new" unless p.new_record? && !p.persisted? && !p.destroyed? && !p.previously_new_record?
    p.save!
    raise "created" unless p.persisted? && !p.new_record? && p.previously_new_record?
    p.reload
    raise "reloaded" if p.previously_new_record?
    p.destroy
    raise "destroyed" unless p.destroyed? && !p.persisted? && p.frozen?
    raise ActiveRecord::Rollback
  end
  na("new, persisted and destroyed records are different types: a create shape has no id, a record is persisted, destroy consumes the record")
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  value = begin
    f.call
  rescue => e
    { "error" => "#{e.class}:#{e.message[0, 100]}" }
  end
  puts JSON.generate({ "step" => id, "value" => value })
end
