# Autosave, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [A01 ..]` prints one {"step","value"} line per step.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Captain < ActiveRecord::Base
  has_one :ship, autosave: true, inverse_of: false
  has_one :plain_ship, class_name: "Ship", foreign_key: :captain_id
  has_one :manual_ship, class_name: "Ship", foreign_key: :captain_id, autosave: false
  has_many :birds, autosave: true, index_errors: false
  has_many :indexed_birds, class_name: "Bird", foreign_key: :captain_id, autosave: true, index_errors: true
  has_many :plain_birds, class_name: "Bird", foreign_key: :captain_id
  has_many :unchecked_birds, class_name: "Bird", foreign_key: :captain_id, autosave: true, validate: false
  validates :name, presence: true
end

class Ship < ActiveRecord::Base
  belongs_to :captain, autosave: true, optional: true
  validates :name, presence: true
end

class Bird < ActiveRecord::Base
  validates :name, presence: true
end

def errs(r)
  { ok: false, details: r.errors.map { |e| [e.attribute.to_s, e.type.is_a?(Symbol) ? e.type.to_s : "custom"] },
    full: r.errors.full_messages }
end

def outcome(r, ok) = ok ? { ok: true } : errs(r)
def counts = [Captain.count, Ship.count, Bird.count]
def hook = Captain.find_by!(name: "hook")
def birds = Bird.order(:id).pluck(:name).map(&:to_s)

STEPS = {}

STEPS["A01"] = lambda do
  c = Captain.new(name: "Smee")
  c.build_ship(name: "Revenge")
  c.birds.build(name: "Sam", color: "red")
  ok = c.save
  { result: outcome(c, ok),
    same_owner: [c.id == Ship.find_by(name: "Revenge")&.captain_id, c.id == Bird.find_by!(name: "Sam").captain_id], counts: counts }
end

STEPS["A02"] = lambda do
  c = Captain.new(name: "Bad")
  c.build_ship(name: "")
  c.birds.build(name: "", color: "red")
  ok = c.save
  { result: outcome(c, ok), counts: counts }
end

STEPS["A03"] = lambda do
  c = Captain.new(name: "Idx")
  c.indexed_birds.build(name: "ok", color: "red")
  c.indexed_birds.build(name: "", color: "red")
  ok = c.save
  { result: outcome(c, ok), counts: counts }
end

STEPS["A04"] = lambda do
  c = hook
  polly = c.birds.detect { |b| b.name == "polly" }
  polly.name = "polly 2"
  ok = c.save
  { result: outcome(c, ok), birds: birds }
end

STEPS["A05"] = lambda do
  c = hook
  kiwi = c.plain_birds.detect { |b| b.name == "kiwi" }
  kiwi.name = "kiwi 2"
  c.plain_birds.build(name: "newbie", color: "blue")
  ok = c.save
  { result: outcome(c, ok), birds: birds }
end

STEPS["A06"] = lambda do
  c = hook
  c.birds.detect { |b| b.name == "newbie" }.mark_for_destruction
  ok = c.save
  { result: outcome(c, ok), birds: birds }
end

STEPS["A07"] = lambda do
  c = Captain.new(name: "Flint")
  c.build_manual_ship(name: "Walrus")
  ok = c.save
  { result: outcome(c, ok), counts: counts }
end

STEPS["A08"] = lambda do
  c = Captain.new(name: "Lax")
  c.unchecked_birds.build(name: "", color: "red")
  ok = c.save
  { result: outcome(c, ok), counts: counts }
end

STEPS["A09"] = lambda do
  s = Ship.new(name: "Pearl")
  s.build_captain(name: "Jack")
  ok = s.save
  { result: outcome(s, ok), captain: ok ? Captain.find(s.captain_id).name : nil, counts: counts }
end

STEPS["A10"] = lambda do
  c = hook
  kiwi = c.birds.detect { |b| b.name == "kiwi" }
  kiwi.name = ""
  ok = c.save
  { result: outcome(c, ok), birds: birds }
end

(wanted.empty? ? STEPS.keys.sort : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
