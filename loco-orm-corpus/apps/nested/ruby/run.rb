# Nested, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [N01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "active_job"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Charm < ActiveRecord::Base; end
class Amulet < ActiveRecord::Base; end

class Captain < ActiveRecord::Base
  has_many :charms
  has_many :amulets
  accepts_nested_attributes_for :charms, limit: :charm_limit, reject_if: :reject_charm
  accepts_nested_attributes_for :amulets, limit: -> { 2 }

  def charm_limit = name.start_with?("Tight") ? 1 : 3
  def reject_charm(attrs) = (attrs["name"] || attrs[:name]) == name

  has_many :birds, index_errors: true
  has_many :toys
  has_one :ship
  accepts_nested_attributes_for :birds, allow_destroy: true, limit: 3, reject_if: :all_blank
  accepts_nested_attributes_for :toys, reject_if: ->(a) { a["name"] == "skip" || a[:name] == "skip" }
  accepts_nested_attributes_for :ship, update_only: true
end

class Part < ActiveRecord::Base
  belongs_to :bird, optional: true
  validates :name, presence: true
end

class Bird < ActiveRecord::Base
  belongs_to :captain, optional: true
  has_many :parts, index_errors: true
  accepts_nested_attributes_for :parts, allow_destroy: true
  validates :name, presence: true
end

class Toy < ActiveRecord::Base
  belongs_to :captain, optional: true
  validates :name, presence: true
end

class Ship < ActiveRecord::Base
  belongs_to :captain, optional: true
  accepts_nested_attributes_for :captain
end

ActiveJob::Base.queue_adapter = :inline
ActiveRecord::Base.destroy_association_async_job = ActiveRecord::DestroyAssociationAsyncJob
ActiveRecord.queues = { destroy: "default" }

class Yard < ActiveRecord::Base
  has_many :pegs, dependent: :destroy_async
  has_many :sheds, dependent: :destroy
  has_many :bins, dependent: :delete_all
  has_many :tags, dependent: :nullify
  has_many :locks, dependent: :restrict_with_error
  has_many :docks, dependent: :restrict_with_exception
end
%w[Shed Bin Tag Lock Dock Peg].each { |n| Object.const_set(n, Class.new(ActiveRecord::Base) { self.table_name = "#{n.downcase}s" }) }

def label(e)
  case e
  when ActiveRecord::NestedAttributes::TooManyRecords then "too_many_records"
  when ActiveRecord::RecordNotFound then "not_found"
  else "#{e.class}:#{e.message}"
  end
end

def birds(c) = Bird.where(captain_id: c).order(:id).map { |b| [b.name, b.color] }

STEPS = {}

STEPS["N01"] = lambda do
  c = Captain.create!(name: "Hook", birds_attributes: [{ name: "Polly", color: "green" }, { name: "Kea", color: "gray" }])
  { "birds" => birds(c.id) }
end

STEPS["N02"] = lambda do
  c = Captain.find_by(name: "Hook")
  all = Bird.where(captain_id: c.id).order(:id).to_a
  c.update!(birds_attributes: [{ id: all[0].id, name: "Polly II" }, { id: all[1].id, _destroy: "1" },
                               { name: "Zed", color: "blue" }])
  { "birds" => birds(c.id) }
end

STEPS["N03"] = lambda do
  c = Captain.find_by(name: "Hook")
  c.update!(birds_attributes: [{ name: "", color: "" }, { name: "Kiwi", color: "brown" }])
  { "birds" => birds(c.id) }
end

STEPS["N04"] = lambda do
  c = Captain.find_by(name: "Hook")
  before = Bird.count
  err = begin
    c.update!(birds_attributes: (0..3).map { |n| { name: "lim#{n}", color: "red" } })
    nil
  rescue StandardError => e
    label(e)
  end
  { "error" => err, "added" => Bird.count - before }
end

STEPS["N05"] = lambda do
  c = Captain.find_by(name: "Hook")
  other = Captain.create!(name: "Other")
  theirs = Bird.create!(name: "Theirs", color: "red", captain_id: other.id)
  err = begin
    c.update!(birds_attributes: [{ id: theirs.id, name: "Stolen" }])
    nil
  rescue StandardError => e
    label(e)
  end
  { "error" => err, "name" => Bird.find(theirs.id).name }
end

STEPS["N06"] = lambda do
  before = Bird.count
  c = Captain.new(name: "Bad", birds_attributes: [{ name: "ok", color: "red" }, { name: "", color: "red" }])
  ok = c.save
  errs = c.errors.map { |e| [e.attribute.to_s, e.message] }
  { "errors" => ok ? nil : errs, "added" => Bird.count - before, "captain" => Captain.exists?(name: "Bad") }
end

STEPS["N07"] = lambda do
  c = Captain.new(name: "BadToys", toys_attributes: [{ name: "fine" }, { name: "" }])
  ok = c.save
  { "errors" => ok ? nil : c.errors.map { |e| [e.attribute.to_s, e.message] } }
end

STEPS["N08"] = lambda do
  c = Captain.create!(name: "Skipper")
  c.update!(ship_attributes: { name: "Revenge" })
  first = Ship.where(captain_id: c.id).first
  c.reload.update!(ship_attributes: { id: 9999, name: "Renamed" })
  ships = Ship.where(captain_id: c.id).order(:id).to_a
  { "count" => ships.size, "name" => ships[0].name, "same_row" => ships[0].id == first.id }
end

STEPS["N09"] = lambda do
  c = Captain.create!(name: "Toyman")
  c.update!(toys_attributes: [{ name: "skip" }, { name: "keep" }])
  Toy.where(captain_id: c.id).map(&:name)
end

STEPS["N10"] = lambda do
  c = Captain.find_by(name: "Toyman")
  keep = Toy.where(captain_id: c.id).first
  c.update!(toys_attributes: [{ id: keep.id, name: "kept", _destroy: "1" }, { name: "new", _destroy: "1" }])
  Toy.where(captain_id: c.id).order(:id).map(&:name)
end

def counts
  { "sheds" => Shed.count, "bins" => Bin.count, "tags" => Tag.count, "tags_orphaned" => Tag.where(yard_id: nil).count }
end

def yard(n) = Yard.find_by(name: n)

STEPS["N11"] = lambda do
  before = counts
  yard("plain").destroy
  { "before" => before, "after" => counts, "yard" => Yard.exists?(name: "plain") }
end

STEPS["N12"] = lambda do
  y = yard("locked")
  ok = y.destroy
  { "destroyed" => !!ok, "errors" => y.errors.map { |e| "#{e.attribute}: #{e.message}" },
    "yard" => Yard.exists?(name: "locked"), "locks" => Lock.count }
end

STEPS["N13"] = lambda do
  message = nil
  refused = begin
    yard("docked").destroy
    false
  rescue ActiveRecord::DeleteRestrictionError => e
    message = e.message
    true
  end
  { "refused" => refused, "message" => message.to_s, "yard" => Yard.exists?(name: "docked"), "docks" => Dock.count }
end

STEPS["N14"] = lambda do
  r = yard("empty").destroy
  { "destroyed" => !!r, "yard" => Yard.exists?(name: "empty") }
end

STEPS["N15"] = lambda do
  Lock.delete_all
  r = yard("locked").destroy
  { "destroyed" => !!r }
end

STEPS["N16"] = lambda do
  ship = Ship.create!(name: "Adrift", captain_attributes: { name: "Auto" })
  { "captain" => Captain.find(ship.captain_id).name }
end

STEPS["N17"] = lambda do
  c = Captain.create!(name: "Limit")
  err = begin
    c.update!(birds_attributes: (0..2).map { |n| { name: "ok#{n}", color: "red" } })
    nil
  rescue StandardError => e
    label(e)
  end
  { "error" => err, "birds" => birds(c.id) }
end

STEPS["N18"] = lambda do
  c = Captain.find_by(name: "Limit")
  all = Bird.where(captain_id: c.id).order(:id).to_a
  c.update!(birds_attributes: [{ id: all[0].id, _destroy: "0", name: "kept0" },
                               { id: all[1].id, _destroy: "false", name: "kept1" },
                               { id: all[2].id, _destroy: "true" }])
  { "birds" => birds(c.id) }
end

def tree(cid)
  Bird.where(captain_id: cid).order(:id).map { |b| [b.name, Part.where(bird_id: b.id).order(:id).map(&:name)] }
end

STEPS["N19"] = lambda do
  c = Captain.create!(name: "Deep", birds_attributes: [
    { name: "Rio", color: "blue", parts_attributes: [{ name: "wing" }, { name: "beak" }] },
    { name: "Zazu", color: "red", parts_attributes: [{ name: "tail" }] }
  ])
  { "tree" => tree(c.id) }
end

STEPS["N20"] = lambda do
  c = Captain.find_by(name: "Deep")
  rio = Bird.find_by(name: "Rio")
  ps = Part.where(bird_id: rio.id).order(:id).to_a
  c.update!(birds_attributes: [{ id: rio.id, parts_attributes: [
    { id: ps[0].id, name: "wing II" }, { id: ps[1].id, _destroy: "1" }, { name: "claw" }
  ] }])
  { "tree" => tree(c.id) }
end

STEPS["N21"] = lambda do
  before = [Captain.count, Bird.count, Part.count]
  c = Captain.new(name: "DeepBad", birds_attributes: [{ name: "Ok", color: "red", parts_attributes: [{ name: "fine" }, { name: "" }] }])
  ok = c.save
  errs = c.errors.map { |e| [e.attribute.to_s, e.message] }
  { "errors" => ok ? nil : errs, "unchanged" => before == [Captain.count, Bird.count, Part.count] }
end

STEPS["N22"] = lambda do
  tight = Captain.create!(name: "Tight")
  roomy = Captain.create!(name: "Roomy")
  two = -> { [{ name: "a" }, { name: "b" }] }
  a = begin; tight.update!(charms_attributes: two.call); nil; rescue StandardError => e; label(e); end
  b = begin; roomy.update!(charms_attributes: two.call); nil; rescue StandardError => e; label(e); end
  { "tight" => a, "roomy" => b, "charms" => Charm.count }
end

STEPS["N23"] = lambda do
  roomy = Captain.find_by(name: "Roomy")
  roomy.update!(charms_attributes: [{ name: "Roomy" }, { name: "lucky" }])
  Charm.where(captain_id: roomy.id).order(:id).map(&:name)
end

STEPS["N24"] = lambda do
  c = Captain.create!(name: "Amulets")
  a = begin; c.update!(amulets_attributes: (0..2).map { |n| { name: "m#{n}" } }); nil; rescue StandardError => e; label(e); end
  b = begin; c.update!(amulets_attributes: (0..1).map { |n| { name: "k#{n}" } }); nil; rescue StandardError => e; label(e); end
  { "three" => a, "two" => b, "amulets" => Amulet.count }
end

STEPS["N25"] = lambda do
  y = Yard.create!(name: "async")
  Peg.create!(name: "a1", yard_id: y.id)
  Peg.create!(name: "a2", yard_id: y.id)
  before = Peg.where(yard_id: y.id).count
  y.destroy
  { "pegs_before" => before, "pegs_after" => Peg.where(yard_id: y.id).count, "yard" => Yard.exists?(name: "async") }
end

STEPS["N26"] = lambda do
  y = Yard.create!(name: "rolled")
  Peg.create!(name: "keep-1", yard_id: y.id)
  Peg.create!(name: "keep-2", yard_id: y.id)
  failed = begin
    Yard.transaction do
      y.destroy
      raise "rollback"
    end
    false
  rescue RuntimeError
    true
  end
  { "failed" => failed, "pegs" => Peg.where(yard_id: y.id).count, "yard" => Yard.exists?(name: "rolled") }
end

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  next unless STEPS.key?(id)
  puts JSON.generate({ "step" => id, "value" => STEPS[id].call })
end
