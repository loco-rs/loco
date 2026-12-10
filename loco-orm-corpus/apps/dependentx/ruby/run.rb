# dependentx, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

HISTORY = []
def take_history = HISTORY.slice!(0..)

module Logged
  def self.included(base)
    base.before_destroy { HISTORY << "before:#{self.class.name}:#{id}:#{!destroyed_by_association.nil?}" }
    base.after_destroy { HISTORY << "after:#{self.class.name}:#{id}" }
  end
end

class Company < ActiveRecord::Base
  has_many :employees, dependent: :destroy
  has_one :logo, dependent: :destroy
  has_many :projects, dependent: :destroy
  has_many :notes, dependent: :delete_all
  has_many :memos, dependent: :nullify
  has_many :locks, dependent: :restrict_with_exception
  has_many :guards, dependent: :restrict_with_error
  include Logged
end
class Employee < ActiveRecord::Base
  belongs_to :company
  has_many :assignments, dependent: :destroy
  has_many :skills, through: :assignments
  include Logged
end
class Logo < ActiveRecord::Base
  belongs_to :company
  include Logged
end
class Note < ActiveRecord::Base; belongs_to :company; end
class Memo < ActiveRecord::Base; belongs_to :company, optional: true; end
class Lock < ActiveRecord::Base; belongs_to :company; end
class Guard < ActiveRecord::Base; belongs_to :company; end
class Project < ActiveRecord::Base
  belongs_to :company
  has_many :tasks, dependent: :destroy
  include Logged
end
class Task < ActiveRecord::Base
  belongs_to :project
  has_many :subtasks, dependent: :destroy
  include Logged
end
class Subtask < ActiveRecord::Base
  belongs_to :task
  include Logged
end
class Skill < ActiveRecord::Base
  has_many :assignments
end
class Assignment < ActiveRecord::Base
  belongs_to :employee
  belongs_to :skill
  include Logged
end
class Badge < ActiveRecord::Base
  belongs_to :holder, class_name: "Company", dependent: :destroy
  include Logged
end

TABLES = %w[companies employees logos notes memos locks guards projects tasks subtasks skills assignments badges].freeze

def left
  TABLES.to_h { |t| [t, ActiveRecord::Base.connection.select_value("SELECT COUNT(*) FROM #{t}").to_i] }
end

STEPS = {}

STEPS["D01"] = lambda do
  take_history
  Company.find(1).destroy
  log = take_history
  { log: log, left: left, memos_nullified: Memo.where(company_id: nil).count }
end

STEPS["D02"] = lambda do
  take_history
  message = begin
    Company.find(2).destroy
    "deleted"
  rescue ActiveRecord::DeleteRestrictionError => e
    e.message
  end
  { error: message, log: take_history, left: left }
end

STEPS["D03"] = lambda do
  take_history
  company = Company.find(3)
  result = company.destroy
  shown = result == false ? company.errors.full_messages.first : "deleted"
  { result: shown, log: take_history, left: left }
end

STEPS["D04"] = lambda do
  take_history
  Employee.find(3).skills.destroy(Skill.find(1))
  { assignments: Assignment.count, skills: Skill.count, log: take_history }
end

STEPS["D05"] = lambda do
  take_history
  Badge.find(1).destroy
  { log: take_history, companies: Company.count, badges: Badge.count }
end

STEPS["D06"] = lambda do
  take_history
  Employee.find(3).destroy
  direct = take_history
  Company.find(5).destroy
  { direct: direct, by_company: take_history, left: left }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
