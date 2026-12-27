# Attrtypes2, ActiveRecord side (D2803). `ruby run.rb <db> [B01 ..]` prints one {"step","value"} line per step.
require "active_record"
require "bigdecimal"
require "json"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Thing < ActiveRecord::Base
  attribute :price, :decimal, precision: 5, scale: 2
  attribute :flag, :boolean
  attribute :born, :date
  attribute :cfg, :json
end

def fmt(v) = v.is_a?(BigDecimal) ? v.to_f : (v.respond_to?(:iso8601) ? v.iso8601 : v)
def thing(id) = Thing.find(id)
def raw(id) = Thing.connection.select_rows("SELECT price, flag, born, cfg FROM things WHERE id = #{id}").first.map { |v| (v.is_a?(String) && v =~ /\A-?\d+(\.\d+)?\z/) || v.is_a?(Numeric) && v != true ? v.to_f : v }.then { |r| [r[0], r[1].nil? ? nil : (r[1] == true || r[1] == 1), r[2].respond_to?(:iso8601) ? r[2].iso8601 : r[2], r[3]] }

STEPS = {}

# B01 :decimal, precision 5, scale 2: what each input becomes.
STEPS["B01"] = lambda do
  t = Thing.new
  out = {}
  { int: 7, str: "12.345", str_up: "12.355", neg: "-1.005", float: 1.005, float_long: 123.456789, exp: "1e2", text: "abc", blank: "", nil: nil,
    big: BigDecimal("1234.5678"), comma: "1,5", underscore: "1_000.5", int_big: 123456 }.each do |k, v|
    t.price = v
    out[k] = fmt(t.price)
  end
  out
end

# B02 a decimal attribute saved and read back; the stored text.
STEPS["B02"] = lambda do
  t = Thing.create!(price: "99.999")
  r = Thing.find(t.id)
  { saved: fmt(t.price), read: fmt(r.price), raw: raw(t.id)[0], changed: r.price_changed? }
end

# B03 where with a string and with a decimal.
STEPS["B03"] = lambda do
  { str: Thing.where(price: "12.34").order(:id).pluck(:id), dec: Thing.where(price: BigDecimal("0.5")).order(:id).pluck(:id), short: Thing.where(price: "12.340").order(:id).pluck(:id),
    rounded: Thing.where(price: "12.3400001").order(:id).pluck(:id), nil: Thing.where(price: nil).order(:id).pluck(:id) }
end

# B04 :boolean: every spelling.
STEPS["B04"] = lambda do
  t = Thing.new
  out = {}
  { t: true, f: false, one: 1, zero: 0, two: 2, onef: 1.0, zerof: 0.0, s1: "1", s0: "0", st: "t", sf: "f", strue: "true", sfalse: "false", off: "off", on: "on", no: "no", empty: "", space: " ", nil: nil }.each do |k, v|
    t.flag = v
    out[k] = t.flag
  end
  out
end

# B05 a boolean saved and read back; where with a text.
STEPS["B05"] = lambda do
  a = Thing.create!(flag: "f")
  b = Thing.create!(flag: "1")
  { a: [a.flag, raw(a.id)[1]], b: [b.flag, raw(b.id)[1]], where_f: Thing.where(flag: "f").order(:id).pluck(:id).last(1), where_true: Thing.where(flag: true).order(:id).pluck(:id).last(1), changed: thing(a.id).tap { |x| x.flag = 0 }.flag_changed? }
end

# B06 :date from text, time and nil.
STEPS["B06"] = lambda do
  t = Thing.new
  out = {}
  { iso: "2026-03-04", slash: "2026/03/04", us: "03/04/2026", text: "March 4, 2026", bad: "2026-13-45", blank: "", time: Time.utc(2026, 3, 4, 23, 59), date: Date.new(2026, 3, 4), nil: nil, ymd8: "20260304", short: "2026-3-4" }.each do |k, v|
    t.born = v
    out[k] = fmt(t.born)
  end
  out
end

# B07 a date saved and read back; dirty tracking.
STEPS["B07"] = lambda do
  t = thing(1)
  t.born = "2026-01-15"; a = t.born_changed?
  t.born = "2026-01-16"; b = [t.born_changed?, t.born_change.map { |v| fmt(v) }]
  t.save!
  { same: a, other: b, raw: raw(1)[2], read: fmt(thing(1).born) }
end

# B08 :json over text: what each input becomes, what the column stores.
STEPS["B08"] = lambda do
  t = Thing.new
  out = {}
  { hash: { "a" => 1, "b" => [1, 2] }, sym: { a: 1 }, str: '{"x":1}', plain: "plain", int: 7, float: 1.5, arr: [1, "two", nil], true: true, nil: nil, empty: {} }.each do |k, v|
    t.cfg = v
    out[k] = [t.cfg, Thing.type_for_attribute("cfg").serialize(t.cfg)]
  end
  out
end

# B09 json saved and read back; stored text that is not JSON reads as nil.
STEPS["B09"] = lambda do
  a = Thing.create!(cfg: { "k" => [1, { "z" => nil }] })
  { saved: a.cfg, raw: raw(a.id)[3], read: thing(a.id).cfg, bad: thing(2).cfg, stored_bad: raw(2)[3], existing: thing(1).cfg }
end

# B10 json dirty tracking: the same document in another key order is no change, a different one is.
STEPS["B10"] = lambda do
  t = thing(1)
  t.cfg = { "b" => [1, 2], "a" => 1 }; a = t.cfg_changed?
  t.cfg = { "a" => 1, "b" => [2, 1] }; b = [t.cfg_changed?, t.cfg_change]
  t.restore_cfg!
  t.cfg["c"] = 3
  c = t.cfg_changed?
  { reordered: a, other: b, in_place: c }
end

# B11 the defaults of an attribute go through its type.
STEPS["B11"] = lambda do
  k = Class.new(ActiveRecord::Base) do
    self.table_name = "things"
    attribute :price, :decimal, precision: 5, scale: 2, default: "1.239"
    attribute :flag, :boolean, default: "f"
    attribute :born, :date, default: "2026-05-06"
    attribute :cfg, :json, default: -> { { "n" => 1 } }
  end
  t = k.new
  { price: fmt(t.price), flag: t.flag, born: fmt(t.born), cfg: t.cfg, changed: t.changed.sort }
end

# B12 update with text: dirty and the stored values after one save.
STEPS["B12"] = lambda do
  t = thing(3)
  t.update!(price: "5.555", flag: "t", born: "2026-06-07", cfg: [1, 2])
  { saved: t.saved_changes.keys.sort, raw: raw(3), read: [fmt(thing(3).price), thing(3).flag, fmt(thing(3).born), thing(3).cfg] }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
