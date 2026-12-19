# inheritance2, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
ar_connect(path)

class Employee < ActiveRecord::Base
  self.table_name = "staff"
end

class Worker < Employee; end

module Admin
  class Boss < ::Employee; end
  class Director < Boss; end
end

# `inheritance_column = nil`: `type` is a plain column.
class Note < ActiveRecord::Base
  self.inheritance_column = nil
end

def stored = ActiveRecord::Base.connection.select_rows("SELECT id, type, name FROM staff ORDER BY id")

STEPS = {}

STEPS["I01"] = lambda do
  Employee.order(:id).map { |e| [e.id, e.type.nil? ? nil : e.class.name, e.name] }
end

STEPS["I02"] = lambda do
  { employees: Employee.count, bosses: Admin::Boss.count, workers: Worker.count }
end

STEPS["I03"] = lambda do
  Admin::Boss.create!(name: "barb", level: 6)
  stored
end

STEPS["I04"] = lambda do
  { where_type_boss: Employee.where(type: "Admin::Boss").order(:id).pluck(:name),
    boss_query: Admin::Boss.order(:id).pluck(:name) }
end

STEPS["I05"] = lambda do
  b = Worker.find(2).becomes!(Admin::Boss)
  b.level = 7
  b.save!
  stored.select { |r| r[0] == 2 }
end

STEPS["I06"] = lambda do
  Note.create!(type: "Other::Thing", body: "made")
  Note.order(:id).map { |n| [n.id, n.type, n.body] }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
