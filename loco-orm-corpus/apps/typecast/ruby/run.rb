# typecast, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "bigdecimal"
require "bigdecimal/util"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Item < ActiveRecord::Base
  # Loco's migrations write `REAL` for `t.float` on SQLite, a type Rails does not know (Rails writes `float`);
  # the model declares the type a Rails-made schema would give it.
  attribute :ratio, :float
end

def dec(d)
  return nil if d.nil?

  d.to_s("F").sub(/\.0\z/, "")
end

def time_s(t)
  t&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6N")
end

STEPS = {}

STEPS["Y01"] = lambda do
  ["12abc", " 12 ", "1e3", "", "  ", "abc", "0", "-5", "1_000", "1__0", "+7", "99999999999", "2147483647", "2147483648", "0x1A", "007"].map do |s|
    reader = Item.new(qty: s).qty
    stored = begin
      Item.create!(qty: s).reload.qty
    rescue ActiveModel::RangeError
      "range_error"
    rescue ActiveRecord::CheckViolation => e
      # SQLite: Rails' integer column is 8 bytes; Loco's migrations add the 4-byte `loco_range_*` CHECK (D1861).
      raise unless e.message.include?("loco_range_")

      "range_error"
    end
    [s, reader, stored]
  end
end

STEPS["Y02"] = lambda do
  ["0", "f", "F", "false", "FALSE", "off", "OFF", "", "no", "n", "1", "t", "true", "TRUE", "on", " ", "x", "False"].map do |s|
    [s, Item.new(flag: s).flag, Item.create!(flag: s).reload.flag]
  end
end

STEPS["Y03"] = lambda do
  ["1.5", "1e3", "abc", "", "  ", ".5", "1_0.5", "-2.5e-1", "1.5abc", "3e", "+4.25", "Infinity", "-Infinity", "NaN"].map do |s|
    v = Item.new(ratio: s).ratio
    shown = v.nil? ? nil : (v.finite? ? v : (v.nan? ? "NaN" : (v.positive? ? "inf" : "-inf")))
    stored = if v.nil?
      Item.create!(ratio: s).reload.ratio
    elsif v.finite?
      Item.create!(ratio: s).reload.ratio
    else
      "not stored"
    end
    [s, shown, stored]
  end
end

STEPS["Y04"] = lambda do
  ["12.50", "12.345", "abc", "", "1,5", "1e2", "  7 ", "-0.005", "0.015", "1_000.5"].map do |s|
    [s, dec(Item.new(price: s).price), dec(Item.create!(price: s).reload.price)]
  end
end

STEPS["Y05"] = lambda do
  ["2020-01-02", "2020-13-45", "", "abc", "2020-02-30", "2020/01/02", "0000-01-01", "2020-1-2", "2020-01-02 10:00", "2024-02-29", "2023-02-29"].map do |s|
    [s, Item.new(born: s).born&.to_s, Item.create!(born: s).reload.born&.to_s]
  end
end

STEPS["Y06"] = lambda do
  ["2020-01-02 03:04:05", "2020-01-02T03:04:05Z", "2020-01-02 03:04:05.123456", "2020-01-02 03:04:05.1234567",
   "2020-01-02 03:04:05+02:00", "2020-01-02 03:04:05-0530", "2020-02-30 10:00:00", "2020-13-01 00:00:00",
   "2020-01-02 25:00:00", "2020-01-02 24:00:00", "2020-01-02 23:59:60", "", "abc", "2020-01-02"].map do |s|
    [s, time_s(Item.new(at: s).at), time_s(Item.create!(at: s).reload.at)]
  end
end

STEPS["Y07"] = lambda do
  i = Item.new(qty: "12abc", flag: "off")
  assigned = [i.qty_before_type_cast, i.qty_came_from_user?, i.qty]
  flag = [i.flag_before_type_cast, i.flag_came_from_user?, i.flag]
  i.save!
  loaded = Item.find(i.id)
  reloaded = [loaded.qty_before_type_cast.to_s, loaded.qty_came_from_user?, loaded.qty]
  { assigned: assigned, reloaded: reloaded, flag: flag }
end

STEPS["Y08"] = lambda do
  row = Item.find(1)
  { reader: row.qty, read_attribute: row.read_attribute(:qty) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
