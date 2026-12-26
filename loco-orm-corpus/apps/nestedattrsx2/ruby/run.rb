# Nested attributes, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [Y01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Captain < ActiveRecord::Base
  has_many :birds, index_errors: true
  has_many :toys
  has_one :boat
  has_one :ship
  accepts_nested_attributes_for :birds, allow_destroy: true, limit: 3, reject_if: :all_blank
  accepts_nested_attributes_for :toys, allow_destroy: true, reject_if: ->(a) { a["name"] == "skip" || a[:name] == "skip" }
  accepts_nested_attributes_for :boat, allow_destroy: true
  accepts_nested_attributes_for :ship, update_only: true, allow_destroy: true
end

class Bird < ActiveRecord::Base
  belongs_to :captain, optional: true
  validates :name, presence: true
end

class Toy < ActiveRecord::Base
  belongs_to :captain, optional: true
  validates :name, presence: true
end

class Boat < ActiveRecord::Base
  belongs_to :captain, optional: true
end

class Ship < ActiveRecord::Base
  belongs_to :captain, optional: true
end

def hook = Captain.find_by!(name: "Hook")

def state
  {
    "captains" => Captain.order(:id).map { |c| c.name },
    "birds" => Bird.order(:id).map { |b| [b.name, b.color, b.captain_id] },
    "toys" => Toy.order(:id).map { |t| [t.name, t.captain_id] },
    "boats" => Boat.order(:id).map { |b| [b.name, b.captain_id] },
    "ships" => Ship.order(:id).map { |s| [s.name, s.captain_id] }
  }
end

def errors_of(record) = record.errors.map { |e| [e.attribute.to_s, e.message] }

STEPS = {}

STEPS["Y01"] = lambda do
  hook.update!(boat_attributes: { name: "Galleon" })
  { "state" => state }
end

STEPS["Y02"] = lambda do
  c = hook
  c.update!(boat_attributes: { id: c.boat.id, _destroy: "1" })
  c.update!(ship_attributes: { _destroy: "1" })
  { "state" => state }
end

STEPS["Y03"] = lambda do
  c = hook
  polly = c.birds.find_by!(name: "Polly")
  c.update!(birds_attributes: [
    { name: "Ghost", color: "grey", _destroy: "1" },
    { id: polly.id, _destroy: "1" },
    { name: "", color: "", _destroy: "0" }
  ])
  c.update!(toys_attributes: [{ name: "skip", _destroy: "1" }, { name: "ball" }])
  { "state" => state }
end

STEPS["Y04"] = lambda do
  c = hook
  ok = c.update(birds_attributes: [{ name: "", color: "x" }, { name: "Fine", color: "y" }, { name: "", color: "z" }])
  { "ok" => ok, "errors" => errors_of(c), "state" => state }
end

STEPS["Y05"] = lambda do
  c = hook
  # one stored bird is left after Y03; three more attributes (one a _destroy) is within the limit
  r = begin
    c.update!(birds_attributes: [{ name: "A", color: "1" }, { name: "B", color: "2" }, { name: "C", color: "3", _destroy: "1" }])
    "ok"
  rescue ActiveRecord::NestedAttributes::TooManyRecords => e
    "too_many_records"
  end
  r4 = begin
    c.update!(birds_attributes: [{ name: "D", color: "4" }] * 4)
    "ok"
  rescue ActiveRecord::NestedAttributes::TooManyRecords
    "too_many_records"
  end
  { "three" => r, "four" => r4, "state" => state }
end

STEPS["Y06"] = lambda do
  c = Captain.create!(name: "Smee")
  c.update!(ship_attributes: { name: "Skiff" })
  { "ships" => Ship.where(captain_id: c.id).count, "state" => state }
end

STEPS["Y07"] = lambda do
  err = begin
    ActiveRecord::Base.transaction do
      Captain.create!(name: "Nibs", toys_attributes: [{ name: "kite" }, { name: "kite" }])
    end
    nil
  rescue ActiveRecord::RecordNotUnique
    "unique"
  end
  { "error" => err, "state" => state }
end

STEPS["Y08"] = lambda do
  err = begin
    ActiveRecord::Base.transaction do
      Captain.create!(name: "Tootles", toys_attributes: [{ name: "drum" }])
      raise ActiveRecord::Rollback
    end
    nil
  end
  { "rolled_back" => Captain.where(name: "Tootles").count, "state" => state }
end

(wanted.empty? ? STEPS.keys.sort : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
