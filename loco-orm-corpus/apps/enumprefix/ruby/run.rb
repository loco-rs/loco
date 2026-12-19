# Enumprefix, ActiveRecord side (D2801). `ruby run.rb <db> [P01 ..]` prints one {"step","value"} line per step.
# Loco's migrations own the schema; this file only declares the model.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc

class Gadget < ActiveRecord::Base
  enum :level, { low: 0, high: 1 }, prefix: true
  enum :lane, { low: 0, high: 1 }, prefix: true
  enum :tier, { free: 0, paid: 1 }, suffix: true
  enum :stage, { early: 0, late: 1 }, prefix: :phase
  enum :grade, { gold: 0, silver: 1 }, suffix: :medal
  enum :tag, { red: "r", blue: "b" }, suffix: true
  enum :sw, [:off, :on], default: :off
  enum :opt, { a: 0, b: 1 }, validate: { allow_nil: true }
  enum :vis, { pub: 0, priv: 1 }, scopes: false, instance_methods: false
  enum :strictv, { x: 0, y: 1, z: 2 }, validate: true, default: :x
end

def names(rel) = rel.order(:id).pluck(:name)
def rows(sql) = Gadget.connection.select_rows(sql)
def err = { "error" => "invalid_enum" }
def raises
  yield
  nil
rescue ArgumentError
  err
end

STEPS = {}

# P01 prefix: true: scopes, their not_ forms, predicates.
STEPS["P01"] = lambda do
  g = Gadget.find(2)
  { high: names(Gadget.level_high), low: names(Gadget.level_low), not_high: names(Gadget.not_level_high), not_low: names(Gadget.not_level_low),
    preds: [g.level_high?, g.level_low?], eps: [Gadget.find(5).level_high?, Gadget.find(5).level_low?],
    chain: names(Gadget.level_high.lane_low), count: Gadget.level_high.count }
end

# P02 suffix: true.
STEPS["P02"] = lambda do
  g = Gadget.find(2)
  { paid: names(Gadget.paid_tier), free: names(Gadget.free_tier), not_paid: names(Gadget.not_paid_tier), preds: [g.paid_tier?, g.free_tier?],
    chain: names(Gadget.paid_tier.level_high) }
end

# P03 a named prefix and a named suffix.
STEPS["P03"] = lambda do
  g = Gadget.find(4)
  { late: names(Gadget.phase_late), early: names(Gadget.phase_early), not_late: names(Gadget.not_phase_late),
    silver: names(Gadget.silver_medal), gold: names(Gadget.gold_medal), not_gold: names(Gadget.not_gold_medal),
    preds: [g.phase_late?, g.phase_early?, g.silver_medal?, g.gold_medal?] }
end

# P04 bang setters write and save; the generated names read from both prefixes and suffixes.
STEPS["P04"] = lambda do
  g = Gadget.find(1)
  r = [g.level_high!, g.paid_tier!, g.phase_late!, g.silver_medal!, g.blue_tag!]
  g.reload
  { returns: r, now: [g.level, g.tier, g.stage, g.grade, g.tag], raw: rows("SELECT level, tier, stage, grade, tag FROM gadgets WHERE id = 1") }
end

# P05 the same labels on two columns: the prefix tells them apart, and each moves alone.
STEPS["P05"] = lambda do
  g = Gadget.find(3)
  before = [g.level, g.lane]
  g.lane_low!
  g.reload
  { before: before, after: [g.level, g.lane], low_levels: names(Gadget.level_low), low_lanes: names(Gadget.lane_low),
    both: names(Gadget.level_low.lane_low), either: names(Gadget.level_low.or(Gadget.lane_low)) }
end

# P06 a label that is not its stored text: where, the mapping, the raw value, bulk writes.
STEPS["P06"] = lambda do
  out = { red: names(Gadget.red_tag), blue: names(Gadget.blue_tag), not_red: names(Gadget.not_red_tag), where: names(Gadget.where(tag: :red)),
          where_text: names(Gadget.where(tag: "red")), raw_text: names(Gadget.where(tag: "r")), map: Gadget.tags, raw: rows("SELECT name, tag FROM gadgets ORDER BY id") }
  Gadget.where(tag: :red).update_all(tag: :blue)
  out.merge(after: rows("SELECT name, tag FROM gadgets ORDER BY id"))
end

# P07 the array form: indexes, the mapping, the default.
STEPS["P07"] = lambda do
  n = Gadget.create!(name: "p07")
  { map: Gadget.sws, default: n.sw, raw: rows("SELECT sw FROM gadgets WHERE name = 'p07'"), on: names(Gadget.on), off: names(Gadget.off),
    new: [Gadget.new.sw, Gadget.new(sw: :on).sw, Gadget.new(sw: 1).sw] }
end

# P08 default: and explicit nil; the other columns have no default.
STEPS["P08"] = lambda do
  a = Gadget.create!(name: "p08a")
  b = Gadget.create!(name: "p08b", strictv: :y, level: :high)
  { a: [a.strictv, a.sw, a.level, a.opt], b: [b.strictv, b.level], raw: rows("SELECT name, level, strictv, sw FROM gadgets WHERE name LIKE 'p08%' ORDER BY id") }
end

# P09 validate: true: an unknown label is an error on the attribute, an integer too, and nothing is saved.
STEPS["P09"] = lambda do
  a = Gadget.new(name: "p09a", strictv: "bogus")
  b = Gadget.new(name: "p09b", strictv: 7)
  c = Gadget.new(name: "p09c", strictv: :z)
  { a: [a.valid?, a.errors.full_messages, a.errors.details[:strictv].map { |d| d[:error] }, a.save], b: [b.valid?, b.errors.full_messages],
    c: [c.valid?, c.strictv], saved: Gadget.where("name LIKE 'p09%'").count }
end

# P10 validate: { allow_nil: true }: nil is fine, an unknown label is not.
STEPS["P10"] = lambda do
  nil_ok = Gadget.new(name: "p10a", opt: nil)
  bad = Gadget.new(name: "p10b", opt: "zzz")
  good = Gadget.new(name: "p10c", opt: :b)
  { nil: [nil_ok.valid?, nil_ok.errors.full_messages], bad: [bad.valid?, bad.errors.full_messages], good: [good.valid?, good.opt] }
end

# P11 without validate: an unknown label raises on assignment; scopes: false still allows where.
STEPS["P11"] = lambda do
  { raised: [raises { Gadget.new(level: :bogus) }, raises { Gadget.new(level: 9) }, raises { Gadget.new(tag: "nope") }, raises { Gadget.new(sw: :maybe) }],
    vis_where: names(Gadget.where(vis: :priv)), vis_not: names(Gadget.where.not(vis: :priv)), vis_set: Gadget.new(vis: :priv).vis,
    map: Gadget.defined_enums["vis"] }
end

# P12 chains across prefixes and suffixes, counts and groups.
STEPS["P12"] = lambda do
  { chain: names(Gadget.level_high.paid_tier.phase_late), none: names(Gadget.level_low.paid_tier.phase_late.silver_medal),
    group: Gadget.group(:level).count.transform_keys(&:to_s).sort.to_h, group_two: Gadget.group(:level, :tier).count.map { |k, v| [k.map(&:to_s), v] }.sort_by(&:to_s),
    not_chain: names(Gadget.not_level_low.not_lane_low), pluck: Gadget.order(:id).pluck(:level, :stage), exists: [Gadget.level_high.exists?, Gadget.level_high.lane_low.exists?] }
end

# P13 where with symbols, strings, arrays, integers, nil and not, on prefixed columns.
STEPS["P13"] = lambda do
  { sym: names(Gadget.where(level: :high)), str: names(Gadget.where(level: "high")), int: names(Gadget.where(level: 1)), arr: names(Gadget.where(level: [:low, :high])),
    arr_nil: names(Gadget.where(level: [:low, nil])), nil: names(Gadget.where(level: nil)), not: names(Gadget.where.not(level: :high)), not_nil: names(Gadget.where.not(level: nil)),
    two: names(Gadget.where(level: :high, lane: :low)), rev: names(Gadget.where.not(tag: [:red])) }
end

# P14 in-memory state: predicates and bang setters see the unsaved value; reload drops it.
STEPS["P14"] = lambda do
  g = Gadget.find(1)
  g.level = :high
  g.level = :high
  mem = [g.level_high?, g.level_low?, g.level_changed?, g.level_was, g.level_change]
  g.stage = "late"
  mem2 = [g.phase_late?, g.phase_early?, g.changed.sort]
  g.reload
  { mem: mem, mem2: mem2, reloaded: [g.level, g.stage, g.changed] }
end

# P15 building through a prefixed scope and through create.
STEPS["P15"] = lambda do
  a = Gadget.level_high.new(name: "p15a")
  b = Gadget.level_high.paid_tier.create!(name: "p15b")
  c = Gadget.not_level_high.new(name: "p15c")
  { a: [a.level, a.new_record?], b: [b.level, b.tier, b.persisted?], c: c.level, raw: rows("SELECT name, level, tier FROM gadgets WHERE name LIKE 'p15%' ORDER BY id") }
end

# P16 update with each spelling: label, string, integer; an assignment that names the current value saves nothing.
STEPS["P16"] = lambda do
  g = Gadget.find(2)
  out = {}
  g.update!(level: :low); out[:sym] = g.level
  g.update!(level: "high"); out[:str] = g.level
  g.update!(level: 0); out[:int] = g.level
  g.level = :low
  out[:noop] = [g.changed?, g.will_save_change_to_level?]
  out[:raw] = rows("SELECT level FROM gadgets WHERE id = 2")
  out
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
