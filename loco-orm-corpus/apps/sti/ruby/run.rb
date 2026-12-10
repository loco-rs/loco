# STI, ActiveRecord side (XF, D1872). `ruby run.rb <sqlite-path|pg-url> [ST01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Vehicle < ActiveRecord::Base
  # A custom `sti_name` needs the matching `find_sti_class` (Rails looks a class up by constantizing the stored name):
  # `Lorry` is Truck, and `Legacy` rows are cars.
  def self.find_sti_class(type_name)
    { "Lorry" => Truck, "Legacy" => Car }.fetch(type_name) { super }
  end
end
class Car < Vehicle
  validates :doors, presence: true
  scope :fast, -> { where("speed >= 110") }
end
class SportsCar < Car; end
class Machine < Vehicle
  self.abstract_class = true
end
class Truck < Machine
  validates :payload, presence: true
  validates :payload, numericality: { greater_than_or_equal_to: 1 }, allow_nil: true
  def self.sti_name = "Lorry"
end

def classes = Vehicle.order(:id).map { |v| [v.id, v.class.name, v.name] }
def stored = Vehicle.order(:id).pluck(:id, :type)

def outcome(r)
  r.persisted? ? { ok: true } : { ok: false, full: r.errors.full_messages }
end

STEPS = {}

STEPS["ST01"] = -> { classes }

STEPS["ST02"] = -> { { vehicle: Vehicle.count, car: Car.count, sports_car: SportsCar.count, truck: Truck.count } }

STEPS["ST03"] = lambda do
  Car.create!(name: "coupe", doors: 2, speed: 180)
  SportsCar.create!(name: "gt", doors: 2, speed: 300)
  Truck.create!(name: "big", payload: 12_000, speed: 80)
  stored
end

STEPS["ST04"] = lambda do
  { cars_fast: Car.where("speed >= 110").order(:id).pluck(:name), via_scope: Car.fast.order(:id).pluck(:name),
    sports_fast: SportsCar.where("speed >= 110").order(:id).pluck(:name) }
end

STEPS["ST05"] = lambda do
  { car_no_doors: outcome(Car.create(name: "x")), truck_no_payload: outcome(Truck.create(name: "x")),
    truck_zero_payload: outcome(Truck.create(name: "x", payload: 0)), vehicle_anything: outcome(Vehicle.create(name: "x")),
    sports_no_doors: outcome(SportsCar.create(name: "x")) }
end

STEPS["ST06"] = lambda do
  t = Car.find(2).becomes(Truck)
  { becomes_name: t.name, becomes_type: t.type, id: t.id }
end

STEPS["ST07"] = lambda do
  t = Car.find(5).becomes!(Truck)
  t.payload = 500
  t.save!
  { stored: stored.select { |r| r[0] == 5 }, classes: classes.select { |r| r[0] == 5 } }
end

STEPS["ST08"] = lambda do
  Vehicle.connection.execute("INSERT INTO vehicles (id, type, name) VALUES (90, 'Boat', 'ahoy')")
  all_fails = begin
    Vehicle.order(:id).to_a
    false
  rescue ActiveRecord::SubclassNotFound
    true
  end
  one_fails = begin
    Vehicle.where(id: 90).to_a
    false
  rescue ActiveRecord::SubclassNotFound
    true
  end
  cars = Car.count
  trucks = Truck.count
  Vehicle.connection.execute("DELETE FROM vehicles WHERE id = 90")
  { all_fails: all_fails, one_fails: one_fails, cars_unaffected: cars, trucks_unaffected: trucks }
end

STEPS["ST09"] = lambda do
  Vehicle.connection.execute("INSERT INTO vehicles (id, type, name, doors) VALUES (91, 'Legacy', 'old', 4)")
  out = begin
    Vehicle.where(id: 91).map { |v| v.class.name }
  rescue ActiveRecord::SubclassNotFound
    ["error"]
  end
  Vehicle.connection.execute("DELETE FROM vehicles WHERE id = 91")
  { class: out }
end

STEPS["ST10"] = lambda do
  refused = begin
    Machine.new
    false
  rescue NotImplementedError
    true
  end
  { truck_count: Truck.count, machine_instantiation_refused: refused, base_sees_trucks: Vehicle.where(type: "Lorry").count }
end

STEPS["ST11"] = lambda do
  Car.insert_all([{ name: "bulk-car", doors: 5 }])
  Truck.insert_all([{ name: "bulk-truck", payload: 100 }])
  Vehicle.insert_all([{ name: "bulk-base", type: "SportsCar" }, { name: "bulk-untyped", type: nil }])
  Vehicle.where("name LIKE 'bulk-%'").order(:name).pluck(:name, :type)
end

STEPS["ST12"] = lambda do
  n = Car.update_all(speed: 111)
  after = Vehicle.order(:id).pluck(:id, :speed)
  gone = SportsCar.where(name: "gt").delete_all
  { updated: n, speeds: after, deleted: gone, left: Vehicle.count }
end

STEPS["ST13"] = lambda do
  s = Vehicle.find(3)
  before = Vehicle.count
  s.destroy
  { before: before, after: Vehicle.count, cars_after: Car.count }
end

STEPS["ST14"] = lambda do
  { exact_car: Vehicle.where(type: "Car").count, car_query: Car.count, sports: SportsCar.count }
end

STEPS["ST15"] = lambda do
  Vehicle.group(:type).pluck(:type, Arel.sql("count(*)")).map { |t, n| [t.nil? ? "nil" : t, n] }.sort
end

STEPS["ST16"] = -> { { vehicles: Vehicle.count, classes: classes } }

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
