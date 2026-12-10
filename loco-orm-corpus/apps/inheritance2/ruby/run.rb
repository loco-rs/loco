# Inheritance2, ActiveRecord side (D2002). `ruby run.rb <db> [I01 ..]` prints one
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

class ApplicationRecord < ActiveRecord::Base
  self.abstract_class = true
end

class Owner < ApplicationRecord
  has_many :vehicles, class_name: "Fleet::Vehicle"
  has_many :cars, class_name: "Fleet::Car"
end

module Fleet
  class Vehicle < ApplicationRecord
    self.table_name = "vehicles"
    self.inheritance_column = "kind"
    belongs_to :owner, optional: true

    def self.find_sti_class(name)
      case name
      when "Legacy" then Fleet::Car
      when "Sports" then Fleet::SportsCar
      when "Boat" then Fleet::Boat
      else super
      end
    end
  end

  class Car < Vehicle; end
  class Truck < Vehicle; end

  class SportsCar < Car
    def self.sti_name = "Sports"
  end

  class Boat < Vehicle
    self.store_full_sti_class = false
  end
end

def kind_of_row(id) = ActiveRecord::Base.connection.select_value("SELECT kind FROM vehicles WHERE id = #{id}")
def ids(rel) = rel.order(:id).pluck(:id)

STEPS = {}

STEPS["I01"] = -> { Fleet::Vehicle.order(:id).map { |v| [v.id, v.class.name.demodulize] } }
STEPS["I02"] = -> { ids(Fleet::Car.all) }
STEPS["I03"] = lambda do
  { sports: ids(Fleet::SportsCar.all), truck: ids(Fleet::Truck.all), boat: ids(Fleet::Boat.all), base_rows: ids(Fleet::Vehicle.where(kind: nil)) }
end
STEPS["I04"] = lambda do
  car = Fleet::Car.create!(name: "new car", wheels: 4)
  sports = Fleet::SportsCar.create!(name: "new sports", wheels: 4)
  boat = Fleet::Boat.create!(name: "new boat", wheels: 0)
  truck = Fleet::Truck.create!(name: "new truck", wheels: 8)
  { car: kind_of_row(car.id), sports: kind_of_row(sports.id), boat: kind_of_row(boat.id), truck: kind_of_row(truck.id) }
end
STEPS["I05"] = lambda do
  truck_for_car = begin
    Fleet::Truck.find(2)
    nil
  rescue ActiveRecord::RecordNotFound
    "not_found"
  end
  legacy_as_car = begin
    Fleet::Car.find(5)
    nil
  rescue ActiveRecord::RecordNotFound
    "not_found"
  end
  { sports_as_car: Fleet::Car.find(4).id, truck_for_car: truck_for_car, legacy_as_car: legacy_as_car, legacy_from_base: Fleet::Vehicle.find(5).id }
end
STEPS["I06"] = lambda do
  car = Fleet::Car.find(6)
  kept_kind = car.becomes(Fleet::Truck).kind
  as_truck = car.becomes!(Fleet::Truck)
  before = kind_of_row(6)
  as_truck.name = "coupe-t"
  as_truck.save!
  {
    becomes_kind: kept_kind,
    before: before,
    after_becomes_bang_save: kind_of_row(6),
    as_truck_name: Fleet::Truck.find(6).name
  }
end
STEPS["I07"] = lambda do
  {
    join: Owner.joins(:cars).order("owners.id", "vehicles.id").pluck("owners.name", "vehicles.name"),
    related: Owner.find(1).cars.order(:id).pluck(:id)
  }
end
STEPS["I08"] = lambda do
  four = Fleet::Car.where(wheels: 4).count
  exists = Fleet::Car.where(name: "hauler").exists?
  changed = Fleet::Car.where(wheels: 4).update_all(wheels: 5)
  { four: four, exists: exists, changed: changed, still_four: ids(Fleet::Vehicle.where(wheels: 4)) }
end
STEPS["I09"] = -> { { car: Fleet::Car.unscoped.count, truck: Fleet::Truck.unscoped.count } }
STEPS["I10"] = lambda do
  boats = Fleet::Boat.delete_all
  { boats: boats, left: Fleet::Vehicle.count }
end
STEPS["I11"] = lambda do
  Fleet::Car.find(2).destroy
  ids(Fleet::Car.all)
end
STEPS["I12"] = lambda do
  ActiveRecord::Base.connection.execute("UPDATE vehicles SET kind = 'Fleet::Truck' WHERE id = 6")
  { cars: ids(Fleet::Car.all), trucks: ids(Fleet::Truck.all) }
end
STEPS["I13"] = lambda do
  ActiveRecord::Base.connection.execute("INSERT INTO vehicles (kind, name, wheels) VALUES ('Mystery', 'ghost', 0)")
  from_base = begin
    Fleet::Vehicle.order(:id).to_a
    false
  rescue ActiveRecord::SubclassNotFound
    true
  end
  cars_ok = begin
    Fleet::Car.all.to_a
    true
  rescue ActiveRecord::SubclassNotFound
    false
  end
  ActiveRecord::Base.connection.execute("DELETE FROM vehicles WHERE kind = 'Mystery'")
  { base_fails: from_base, cars_ok: cars_ok }
end
STEPS["I14"] = lambda do
  ActiveRecord::Base.connection.select_rows("SELECT kind, COUNT(*) FROM vehicles GROUP BY kind ORDER BY kind").map { |k, c| [k, c.to_i] }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
