# Attrtypes, ActiveRecord side (D1909). `ruby run.rb <db> [T01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "bigdecimal"
require_relative "../../stats"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

class CentsType < ActiveRecord::Type::Value
  def type = :cents
  def cast(value)
    return nil if value.nil?
    value.is_a?(String) ? (BigDecimal(value.strip) * 100).round.to_i : value
  end
  def serialize(value) = cast(value)
  def deserialize(value) = value&.to_i
end

class CsvType < ActiveRecord::Type::Value
  def type = :csv
  def cast(value)
    return nil if value.nil?
    value.is_a?(String) ? (value.empty? ? [] : value.split(",")) : value
  end
  def serialize(value) = cast(value)&.join(",")
  def deserialize(value) = value.nil? ? nil : cast(value)
  def changed_in_place?(raw_old_value, new_value) = raw_old_value != serialize(new_value)
end

class CaselessType < ActiveRecord::Type::Value
  def type = :caseless
  def cast(value) = value&.to_s
  def changed?(old_value, new_value, _new_value_before_type_cast) = old_value.to_s.downcase != new_value.to_s.downcase
end

ActiveRecord::Type.register(:cents, CentsType)
ActiveRecord::Type.register(:csv, CsvType)
ActiveRecord::Type.register(:caseless, CaselessType)

class Item < ActiveRecord::Base
  attribute :price, :cents, default: 0
  attribute :tags, :csv, default: -> { [] }
  attribute :weight, :integer
  attribute :code, :caseless
  attribute :note, :string, default: "n"
end

def find(id) = Item.find(id)
def raw(id, col) = ActiveRecord::Base.connection.select_value("SELECT CAST(#{col} AS TEXT) FROM items WHERE id = #{id}")

STEPS = {}

# T01 the registered types cast what is assigned.
STEPS["T01"] = lambda do
  cents = ActiveRecord::Type.lookup(:cents)
  csv = ActiveRecord::Type.lookup(:csv)
  int = ActiveRecord::Type.lookup(:integer)
  {
    cents: [cents.cast("12.34"), cents.cast(" 5 "), cents.cast(7), cents.cast(nil)],
    csv: [csv.cast("a,b"), csv.cast(""), csv.cast(nil)],
    integer: [int.cast("1.9"), int.cast("7"), int.cast(2.7), int.cast(nil)]
  }
end

# T02 serialize and deserialize are the two directions to the column.
STEPS["T02"] = lambda do
  cents = ActiveRecord::Type.lookup(:cents)
  csv = ActiveRecord::Type.lookup(:csv)
  {
    cents_out: cents.serialize("12.34"),
    cents_in: cents.deserialize(1234),
    csv_out: csv.serialize(%w[a b]),
    csv_in: csv.deserialize("a,b,c"),
    csv_in_empty: csv.deserialize("")
  }
end

# T03 a row is read through the types, whole and plucked.
STEPS["T03"] = lambda do
  i = find(1)
  { price: i.price, tags: i.tags, weight: i.weight, code: i.code,
    plucked: Item.order(:id).limit(3).pluck(:price, :tags, :weight) }
end

# T04 a value assigned as user input is serialized into the column.
STEPS["T04"] = lambda do
  i = Item.create!(price: "12.34", tags: "a,b", weight: "2.7", code: "Zed")
  { id: i.id, price: i.price, stored_price: raw(i.id, "price"), stored_tags: raw(i.id, "tags"),
    stored_weight: raw(i.id, "weight"), weight: i.weight, reread: find(i.id).tags }
end

# T05 where values are cast and serialized by the attribute's type.
STEPS["T05"] = lambda do
  {
    string: Item.where(price: "12.34").order(:id).pluck(:id),
    list: Item.where(price: ["5", 99]).order(:id).pluck(:id),
    csv: Item.where(tags: "a,b").order(:id).pluck(:id),
    integer_on_float: Item.where(weight: "2.7").order(:id).pluck(:id)
  }
end

# T06 an assignment that casts to the stored value is no change.
STEPS["T06"] = lambda do
  i = find(1)
  i.price = "12.34"
  same = i.changed?
  i.price = "12.35"
  { same: same, different: i.changed?, changes: i.changes.map { |k, (a, b)| [k, a, b] } }
end

# T07 `changed?` is the type's to decide (case-blind).
STEPS["T07"] = lambda do
  i = find(1)
  i.code = "ABC"
  blind = i.changed?
  i.code = "xyz"
  { blind: blind, different: i.changed? }
end

# T08 a value changed in place is a change (`changed_in_place?`), saved when the record is.
STEPS["T08"] = lambda do
  i = find(3)
  i.tags << "y"
  detected = i.changed?
  i.save!
  { detected: detected, stored: raw(3, "tags"), reread: find(3).tags }
end

# T09 an attribute over a column of another type: read and write.
STEPS["T09"] = lambda do
  i = find(2)
  before = i.weight
  i.weight = "4.8"
  i.save!
  { before: before, after: find(2).weight, stored: raw(2, "weight"), nil_cast: (i.weight = nil; i.weight) }
end

# T10 the default of an attribute goes through the type.
STEPS["T10"] = lambda do
  n = Item.new
  { price: n.price, tags: n.tags, weight: n.weight, code: n.code }
end

# T11 a virtual attribute (no column): default, assignment, not stored, in attribute_names.
STEPS["T11"] = lambda do
  n = Item.new
  d = n.note
  n.note = 5
  { default: d, assigned: n.note, names: Item.attribute_names, in_attributes: n.attributes.key?("note") }
end

# T12 a virtual attribute named in where is a column that is not there.
STEPS["T12"] = lambda do
  Item.where(note: "x").to_a
  "no error"
rescue ActiveRecord::StatementInvalid
  "statement_invalid"
end

# T13 plucked expressions are typed by the attribute of the same name.
STEPS["T13"] = lambda do
  {
    cents: Item.order(:id).limit(2).pluck(Arel.sql("price * 2 AS price")),
    virtual_string: Item.order(:id).limit(2).pluck(Arel.sql("price * 2 AS note")),
    untyped: Item.order(:id).limit(2).pluck(Arel.sql("price * 2 AS doubled"))
  }
end

# T14 a select alias is typed by an attribute of its name too.
STEPS["T14"] = lambda do
  r = Item.select("price * 2 AS price", "price AS note").order(:id).first
  { price: r.price, note: r.note }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
