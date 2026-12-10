# Findersx2, ActiveRecord side (D2006). `ruby run.rb <db> [F01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require_relative "../../stats"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

class Item < ActiveRecord::Base; end

def msg
  yield
  nil
rescue ActiveRecord::RecordNotFound => e
  e.message
end

def ids(rel) = rel.map(&:id)

STEPS = {}

STEPS["F01"] = lambda do
  miss = begin
    Item.find_by!(name: "zzz")
    nil
  rescue ActiveRecord::RecordNotFound => e
    ["not_found", e.message]
  end
  { hit: Item.find_by!(name: "bee").id, miss: miss }
end
STEPS["F02"] = lambda do
  { hit: Item.find_by(grp: 2, qty: 31..)&.id, miss: Item.find_by(grp: 2, qty: 100..)&.id }
end
STEPS["F03"] = lambda do
  { ordered: ids(Item.find([3, 1, 2])), dup: ids(Item.find([1, 1])), one: ids(Item.find([2])) }
end
STEPS["F04"] = lambda do
  m = msg { Item.find(99) }
  { label: m && "not_found", message: m }
end
STEPS["F05"] = lambda { { one_missing: msg { Item.find([1, 99]) }, two_missing: msg { Item.find([98, 99, 1]) } } }
STEPS["F06"] = -> { ids(Item.find([])) }
STEPS["F07"] = lambda do
  found = Item.find_or_initialize_by(name: "ant") { |i| i.grp = 9; i.qty = 9 }
  built = Item.find_or_initialize_by(name: "gnu") { |i| i.grp = 7; i.qty = 77 }
  describe = ->(i) { i.persisted? ? ["found", i.id, i.name, i.grp, i.qty] : ["new", i.name, i.grp, i.qty] }
  { found: describe.(found), built: describe.(built), rows: Item.count }
end
STEPS["F08"] = lambda do
  made = Item.find_or_create_by(name: "hen") { |i| i.grp = 4; i.qty = 70 }
  again = Item.find_or_create_by(name: "hen") { |i| i.grp = 5; i.qty = 71 }
  { first: [made.id, made.grp, true], again: [again.id, again.grp, false] }
end
STEPS["F09"] = lambda do
  made = Item.create_or_find_by(name: "ibis") { |i| i.grp = 4; i.qty = 80 }
  existing = Item.create_or_find_by(name: "ibis") { |i| i.grp = 6; i.qty = 81 }
  { made: [made.id, made.qty, true], existing: [existing.id, existing.qty, false], count: Item.count }
end
STEPS["F10"] = lambda do
  none = Item.where(grp: 99)
  {
    first: Item.first!.id, last: Item.last!.id, take_in_group: Item.where(grp: 3).take!.grp,
    first_miss: msg { none.first! }, last_miss: msg { none.last! }, take_miss: msg { none.take! }
  }
end
STEPS["F11"] = lambda do
  {
    second: Item.second&.id, third: Item.third&.id, fourth: Item.fourth&.id, fifth: Item.fifth&.id,
    forty_two: Item.forty_two&.id, second_to_last: Item.second_to_last&.id, third_to_last: Item.third_to_last&.id
  }
end
STEPS["F12"] = lambda do
  q = -> { Item.where("grp >= 2").order(qty: :desc) }
  { first: q.().first&.id, second: q.().second&.id, last: q.().last&.id, fifth_miss: q.().fifth&.id }
end
STEPS["F13"] = -> { { first3: ids(Item.first(3)), last2: ids(Item.last(2)) } }
STEPS["F14"] = lambda do
  { miss: msg { Item.where(grp: 1).find(5) }, hit: Item.where(grp: 1).find(2).id }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
