# composedof, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [V01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc

# Value objects: immutable.
Money = Data.define(:cents, :currency)
Address = Data.define(:street, :city)
Gps = Data.define(:lat, :lon)

class GpsType < ActiveRecord::Type::Value
  def type = :gps
  def cast(value)
    case value
    when Gps then value
    when String then (a, b = value.split(","); Gps.new(a.to_f, b.to_f))
    end
  end
  def deserialize(value) = value.nil? ? nil : cast(value)
  def serialize(value) = value.nil? ? nil : "#{value.lat.to_f},#{value.lon.to_f}"
end

class Customer < ActiveRecord::Base
  composed_of :balance, class_name: "Money", mapping: { balance_cents: :cents, balance_currency: :currency },
              constructor: ->(cents, currency) { Money.new(cents || 0, currency || "USD") },
              converter: ->(value) { Money.new((value * 100).to_i, "USD") }
  composed_of :address, class_name: "Address", mapping: { address_street: :street, address_city: :city },
              allow_nil: true,
              converter: ->(value) { Address.new(*value.split(", ", 2)) }
  attribute :location, GpsType.new
end

def money(m) = m && { "cents" => m.cents, "currency" => m.currency }
def addr(a) = a && { "street" => a.street, "city" => a.city }
def raw(id) = Customer.connection.select_rows("select balance_cents, balance_currency, address_street, address_city, location from customers where id = #{id}").first
def names(rel) = rel.order(:id).pluck(:name)

STEPS = {}

# V01 reading: every mapped column NULL composes nil only with allow_nil; the constructor otherwise.
STEPS["V01"] = lambda do
  Customer.order(:id).limit(4).map { |c| { "id" => c.id, "balance" => money(c.balance), "address" => addr(c.address) } }
end

# V02 the constructor: it receives the mapped columns in order, nil included, and may fill them in.
STEPS["V02"] = lambda do
  bob = Customer.find_by!(name: "bob")
  cat = Customer.find_by!(name: "cat")
  { "bob_raw" => raw(bob.id)[0, 2], "bob" => money(bob.balance), "cat_raw" => raw(cat.id)[2, 2], "cat" => addr(cat.address) }
end

# V03 assigning a value object writes every mapped column; the changes are those columns.
STEPS["V03"] = lambda do
  c = Customer.find_by!(name: "bob")
  c.balance = Money.new(900, "GBP")
  c.address = Address.new("elm", "rome")
  changed = c.changes.keys.sort
  c.save!
  { "changed" => changed, "raw" => raw(c.id), "balance" => money(Customer.find(c.id).balance), "address" => addr(Customer.find(c.id).address) }
end

# V04 assigning nil to an allow_nil aggregate clears its columns.
STEPS["V04"] = lambda do
  c = Customer.find_by!(name: "bob")
  c.address = nil
  after_assign = addr(c.address)
  c.save!
  { "after_assign" => after_assign, "raw" => raw(c.id), "reread" => addr(Customer.find(c.id).address) }
end

# V05 the converter: a number or a string stands for the value object.
STEPS["V05"] = lambda do
  c = Customer.find_by!(name: "cat")
  c.balance = 12.5
  c.address = "oak street, lima"
  c.save!
  { "balance" => money(Customer.find(c.id).balance), "address" => addr(Customer.find(c.id).address), "raw" => raw(c.id) }
end

# V06 where with a value object, a list of them and nil.
STEPS["V06"] = lambda do
  a = Address.new("main", "paris")
  b = Address.new("elm", "rome")
  { "balance" => names(Customer.where(balance: Money.new(1250, "USD"))),
    "balances" => names(Customer.where(balance: [Money.new(1250, "USD"), Money.new(900, "GBP")])),
    "address" => names(Customer.where(address: a)), "addresses" => names(Customer.where(address: [a, b])),
    "nil" => names(Customer.where(address: nil)), "none" => names(Customer.where(address: [])) }
end

# V07 value objects are immutable: an attempt to change one leaves the record as it was.
STEPS["V07"] = lambda do
  c = Customer.find_by!(name: "ann")
  a = c.address
  frozen_error = begin
    a.instance_variable_set(:@street, "x")
    false
  rescue FrozenError
    true
  end
  { "attempt_refused" => frozen_error, "equal" => a == Address.new("main", "paris"), "same_read" => c.address == c.address,
    "changed" => c.changed?, "raw" => raw(c.id) }
end

# V08 several rows at once.
STEPS["V08"] = lambda do
  Customer.where(name: %w[ann cat]).find_each { |c| c.update!(balance: Money.new(1, "JPY")) }
  Customer.where(name: %w[ann cat]).order(:id).map { |c| [c.name, money(c.balance), raw(c.id)[0, 2]] }
end

# V09 the attribute API: a custom type casts a struct to a text column.
STEPS["V09"] = lambda do
  c = Customer.find_by!(name: "ann")
  c.location = Gps.new(1.5, 2.5)
  c.save!
  c2 = Customer.find_by!(name: "cat")
  c2.location = "3,4"
  changed = c2.location_changed?
  c2.save!
  { "ann" => [c.location.lat, c.location.lon], "raw_ann" => raw(c.id)[4], "cat" => (g = Customer.find(c2.id).location; [g.lat, g.lon]), "changed" => changed,
    "raw_cat" => raw(c2.id)[4], "where" => names(Customer.where(location: Gps.new(1.5, 2.5))),
    "nil" => names(Customer.where(location: nil)), "unchanged" => (c2.reload; c2.location = Gps.new(3.0, 4.0); c2.location_changed?) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  value = begin
    f.call
  rescue => e
    { "error" => "#{e.class}:#{e.message[0, 80]}" }
  end
  puts JSON.generate({ "step" => id, "value" => value })
end
