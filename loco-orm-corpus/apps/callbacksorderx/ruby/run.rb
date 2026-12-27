# Callbacksorderx (XJ, D2908), ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [C01 ..]` prints one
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
  after_initialize { log("after_initialize") }
  after_find { log("after_find") }
  before_validation { log("before_validation"); self.title = title.to_s.strip.upcase }
  validate do
    log("validate")
    errors.add(:title, "can't be blank") if title.to_s.empty?
    errors.add(:title, "is invalid") if title == "BAD"
  end
  after_validation { log("after_validation") }
  before_save { log("before_save") }
  before_create { log("before_create") }
  before_update { log("before_update") }
  after_create { log("after_create") }
  after_update { log("after_update") }
  after_save { log("after_save") }
  before_destroy { log("before_destroy") }
  after_destroy { log("after_destroy") }
  after_commit { log("after_commit") }
  after_rollback { log("after_rollback") }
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

STEPS["O01"] = lambda do
  LOG.clear
  p = Post.create(title: "one", hits: 0)
  { "log" => take, "ok" => p.persisted?, "title" => p.title }
end

STEPS["O02"] = lambda do
  LOG.clear
  p = Post.create(title: "  spaced out ", hits: 0)
  log = take
  { "log" => log, "ok" => p.persisted?, "stored" => Post.find(p.id).title }
end

STEPS["O03"] = lambda do
  LOG.clear
  p = Post.create(title: "bad", hits: 0)
  { "log" => take, "ok" => p.persisted?, "errors" => p.errors.full_messages, "count" => Post.count }
end

STEPS["O04"] = lambda do
  p = make("four")
  r = p.update(title: "bad")
  { "log" => take, "ok" => r, "errors" => p.errors.full_messages, "stored" => Post.find(p.id).title }
end

STEPS["O05"] = lambda do
  p = Post.new(title: " check ", hits: 0)
  LOG.clear
  ok = p.valid?
  { "log" => take, "ok" => ok }
end

STEPS["O06"] = lambda do
  LOG.clear
  Post.order(:id).limit(2).to_a
  all = take
  Post.find(1)
  one = take
  { "all" => all, "one" => one }
end

STEPS["O07"] = lambda do
  p = make("seven")
  p.title = "  changed "
  r = p.save
  { "log" => take, "ok" => r, "title" => p.title, "stored" => Post.find(p.id).title }
end

STEPS["O08"] = lambda do
  p = make("eight")
  LOG.clear
  r = p.destroy
  { "log" => take, "ok" => !!r }
end

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
