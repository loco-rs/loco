# Joinsx2 (XJ, D2906), ActiveRecord side. `ruby run.rb <db> [L01 ..]` prints one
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

unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end


class Dept < ActiveRecord::Base
  has_many :employees
end
class Employee < ActiveRecord::Base
  belongs_to :dept
  belongs_to :manager, class_name: "Employee", optional: true
  has_many :reports, class_name: "Employee", foreign_key: :manager_id
  has_many :assignments
  has_many :projects, through: :assignments
end
class Project < ActiveRecord::Base
  has_many :assignments
  scope :live, -> { where(active: true) }
end
class Assignment < ActiveRecord::Base
  belongs_to :employee
  belongs_to :project
end

STEPS = {}

STEPS["K01"] = -> { Employee.joins(:manager).order("employees.id").pluck("employees.name", "managers_employees.name") }
STEPS["K02"] = -> { Employee.left_joins(:manager).where(managers_employees: { id: nil }).order("employees.id").pluck("employees.name") }
STEPS["K03"] = lambda do
  Employee.joins(:manager).where("employees.dept_id <> managers_employees.dept_id").order("employees.id").pluck("employees.name")
end
STEPS["K04"] = -> { Employee.joins(:projects).where(projects: { name: "alpha" }).order("employees.id").pluck("employees.name") }
STEPS["K05"] = -> { Employee.joins(:assignments).where(assignments: { role: "lead" }).order("employees.id").pluck("employees.name") }
STEPS["K06"] = lambda do
  { names: Employee.joins(:projects).distinct.order("employees.name").pluck("employees.name"), rows: Employee.joins(:projects).count }
end
STEPS["K07"] = -> { Employee.joins(:projects).merge(Project.live).distinct.order("employees.name").pluck("employees.name") }
STEPS["K08"] = -> { Employee.joins(:projects).group("projects.name").order("projects.name").count.to_a }

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
