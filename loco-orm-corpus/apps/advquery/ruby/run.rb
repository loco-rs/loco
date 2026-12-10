# Advquery, ActiveRecord side (D1862). `ruby run.rb <db> [L01 ..]` prints one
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

NOW = Time.utc(2025, 1, 1, 0, 30, 0)

class Dept < ActiveRecord::Base
  has_many :employees
end

class Employee < ActiveRecord::Base
  belongs_to :dept
end

def pairs(hash) = hash.map { |k, v| [*k, v] }.sort_by(&:to_s)

STEPS = {}

# Q01 a common table expression joined to the model.
STEPS["Q01"] = lambda do
  Employee.with(rich: Employee.where("salary >= 100").select(:id))
          .joins("INNER JOIN rich ON rich.id = employees.id").order(:id).pluck(:id)
end

# Q02 subqueries in where: IN and NOT IN.
STEPS["Q02"] = lambda do
  eng = Dept.where(name: "eng").select(:id)
  { in: Employee.where(dept_id: eng).order(:id).pluck(:id), not_in: Employee.where.not(dept_id: eng).order(:id).pluck(:id) }
end

# Q03 a subquery in from, then grouped.
STEPS["Q03"] = lambda do
  rel = Employee.from(Employee.where(active: true).select(:dept_id, :salary), :employees)
  { sum: pairs(rel.group(:dept_id).sum(:salary)), count: rel.count }
end

# Q04 a recursive CTE: the management tree with depths.
STEPS["Q04"] = lambda do
  anchor = Employee.where(manager_id: nil).select("id, 0 AS depth")
  step = Employee.joins("INNER JOIN tree ON employees.manager_id = tree.id").select("employees.id, tree.depth + 1")
  Employee.with_recursive(tree: [anchor, step]).from("tree")
          .order(Arel.sql("tree.depth, tree.id")).pluck(Arel.sql("tree.id"), Arel.sql("tree.depth"))
end

# Q05 a recursive CTE from one node: the subtree of employee 2.
STEPS["Q05"] = lambda do
  anchor = Employee.where(id: 2).select("id, 0 AS depth")
  step = Employee.joins("INNER JOIN tree ON employees.manager_id = tree.id").select("employees.id, tree.depth + 1")
  Employee.with_recursive(tree: [anchor, step]).from("tree")
          .order(Arel.sql("tree.depth, tree.id")).pluck(Arel.sql("tree.id"), Arel.sql("tree.depth"))
end

# Q06 group by two columns, count (hash keys are arrays).
STEPS["Q06"] = lambda { pairs(Employee.group(:dept_id, :role).count) }

# Q07 having over a grouped count.
STEPS["Q07"] = lambda { pairs(Employee.group(:dept_id, :role).having("COUNT(*) > 1").count) }

# Q08 grouped aggregates.
STEPS["Q08"] = lambda do
  { sum: pairs(Employee.group(:dept_id).sum(:salary)), max: pairs(Employee.group(:dept_id).maximum(:salary)),
    min: pairs(Employee.group(:dept_id).minimum(:salary)), by_active: pairs(Employee.group(:dept_id, :active).count) }
end

# Q09 pluck of several columns.
STEPS["Q09"] = lambda { Employee.where(active: true).order(:id).pluck(:name, :salary).first(5) }

# Q10 pick and ids.
STEPS["Q10"] = lambda do
  { pick: Employee.order(:id).pick(:name), pick2: Employee.order(salary: :desc).pick(:name, :salary),
    ids: Employee.where(dept_id: 1).order(:id).ids, none: Employee.where(id: 0).pick(:name) }
end

# Q11 distinct pluck.
STEPS["Q11"] = lambda { Employee.distinct.order(:role).pluck(:role) }

# Q12 find_each and find_in_batches in key order.
STEPS["Q12"] = lambda do
  ids = []
  Employee.find_each(batch_size: 5) { |e| ids << e.id }
  batches = []
  Employee.find_in_batches(batch_size: 5) { |b| batches << b.map(&:id) }
  { each: ids, batches: batches }
end

# Q13 descending batches.
STEPS["Q13"] = lambda do
  batches = []
  Employee.find_in_batches(batch_size: 5, order: :desc) { |b| batches << b.map(&:id) }
  batches
end

# Q14 a custom cursor.
STEPS["Q14"] = lambda do
  batches = []
  Employee.find_in_batches(batch_size: 5, cursor: [:dept_id, :id]) { |b| batches << b.map(&:id) }
  batches
end

# Q15 start, finish and a descending order.
STEPS["Q15"] = lambda do
  ids = []
  Employee.find_each(start: 3, finish: 9, batch_size: 3, order: :desc) { |e| ids << e.id }
  { desc: ids }
end

# Q16 in_batches over a filtered relation.
STEPS["Q16"] = lambda { Employee.where(active: true).in_batches(of: 4).map { |rel| rel.ids.sort } }

# Q17 the shape of explain.
STEPS["Q17"] = lambda do
  ex = Employee.where(id: 1).explain.inspect
  { prefix: ex.start_with?("EXPLAIN for: "), select: ex.include?("SELECT"), plan_lines: ex.lines.size - 1 }
end

# Q18 a grouped subquery with having in where.
STEPS["Q18"] = lambda do
  Dept.where(id: Employee.group(:dept_id).having("COUNT(*) > 3").select(:dept_id)).order(:id).pluck(:name)
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
