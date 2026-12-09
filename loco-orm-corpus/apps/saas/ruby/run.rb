# Saas, ActiveRecord side. `ruby run.rb <sqlite-path> [saas.01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "digest"
require "bigdecimal"

ActiveRecord.default_timezone = :utc
path, *wanted = ARGV
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: path)
ActiveRecord::Base.connection.execute("PRAGMA foreign_keys = ON")
ActiveRecord::Base.connection.execute("PRAGMA busy_timeout = 5000")

NOW = Time.utc(2025, 3, 10, 15, 30, 0)
TODAY = "2025-03-10"

def ts(t)
  t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

def dec(d, scale)
  d.nil? ? nil : format("%.#{scale}f", d.round(scale, half: :up))
end

class Account < ActiveRecord::Base
  self.locking_column = nil
  has_many :projects
  attribute :settings, :json
end
class User < ActiveRecord::Base; self.locking_column = nil; end
class Membership < ActiveRecord::Base
  self.locking_column = nil
  belongs_to :account
  belongs_to :user
end
class Project < ActiveRecord::Base
  self.locking_column = nil
  belongs_to :lead, class_name: "User", optional: true
  has_many :issues
end
class Issue < ActiveRecord::Base
  self.locking_column = "lock_version"
  belongs_to :project
  belongs_to :reporter, class_name: "User"
  belongs_to :assignee, class_name: "User", optional: true
  has_many :issue_labels
  has_many :labels, through: :issue_labels
  has_many :comments
end
class Label < ActiveRecord::Base; self.locking_column = nil; end
class IssueLabel < ActiveRecord::Base
  self.primary_key = [:issue_id, :label_id]
  belongs_to :issue
  belongs_to :label
end
class Comment < ActiveRecord::Base
  self.locking_column = nil
  belongs_to :author, class_name: "User", optional: true
end
class ApiKey < ActiveRecord::Base; self.locking_column = nil; end
class AuditEvent < ActiveRecord::Base; self.locking_column = nil; end
class Invitation < ActiveRecord::Base; self.locking_column = nil; end

STATUSES = %w[open in_progress blocked done wontfix].freeze
OPEN_STATUSES = %w[open in_progress blocked].freeze

ACCOUNT_STATUS = %w[active suspended cancelled].freeze
def live(rel) = rel.where(deleted_at: nil)
def person(u) = u.nil? ? nil : { id: u.id, name: u.name }

STEPS = {}

STEPS["saas.01"] = lambda do
  %w[acme ACME defunct nope globex].map do |s|
    a = Account.where(deleted_at: nil).find_by(subdomain: s.downcase)
    a ? { id: a.id, name: a.name, plan: a.plan, status: ACCOUNT_STATUS[a.status] } : { error: "not_found" }
  end
end

STEPS["saas.02"] = lambda do
  Membership.where(user_id: 1, deleted_at: nil).where.not(accepted_at: nil)
            .joins(:account).where(accounts: { deleted_at: nil })
            .order("accounts.subdomain").map do |m|
    { account_id: m.account_id, subdomain: m.account.subdomain, role: m.role }
  end
end

STEPS["saas.03"] = lambda do
  live(Project.where(account_id: 1)).where(archived_at: nil).includes(:lead)
    .order(:position, :id).map do |p|
    { id: p.id, key: p.key, name: p.name, issues_count: p.issues_count, lead: person(p.lead) }
  end
end

STEPS["saas.04"] = lambda do
  [5, 1, 3].map do |id|
    p = live(Project.where(account_id: 1)).find_by(id: id)
    p ? { id: p.id, key: p.key } : { error: "not_found" }
  end
end

STEPS["saas.05"] = lambda do
  rel = live(Issue.where(account_id: 1, project_id: 1, status: %w[open in_progress blocked]))
  total = rel.count
  items = rel.order(priority: :asc, created_at: :desc, id: :desc).offset(25).limit(25).map do |i|
    { number: i.number, title: i.title, status: i.status, priority: i.priority,
      assignee_id: i.assignee_id, created_at: ts(i.created_at) }
  end
  { total: total, page: 2, per_page: 25, items: items }
end

STEPS["saas.06"] = lambda do
  ["50%_off", "50% ", "OFF"].map do |q|
    esc = q.downcase.gsub(/[\\%_]/) { |c| "\\#{c}" }
    live(Issue.where(account_id: 1)).joins(:project)
      .where("lower(issues.title) LIKE ? ESCAPE '\\'", "%#{esc}%")
      .order("issues.id").map { |i| [i.project.key, i.number] }
  end
end

STEPS["saas.07"] = lambda do
  proj = live(Project.where(account_id: 1)).find_by!(key: "OPS")
  i = live(Issue.where(account_id: 1, project_id: proj.id)).find_by!(number: 1)
  labels = i.labels.order("labels.id").map { |l| { id: l.id, name: l.name, color: l.color } }
  comments = live(Comment.where(issue_id: i.id)).includes(:author).order(:created_at, :id).map do |c|
    { id: c.id, body: c.body, created_at: ts(c.created_at), author: person(c.author) }
  end
  { id: i.id, key: proj.key, number: i.number, title: i.title, status: i.status, priority: i.priority,
    lock_version: i.lock_version, reporter: person(i.reporter), assignee: person(i.assignee),
    labels: labels, comments: comments }
end

STEPS["saas.08"] = lambda do
  live(Issue.where(account_id: 1, assignee_id: 2)).where.not(status: %w[done wontfix])
    .joins(:project).where(projects: { deleted_at: nil, archived_at: nil })
    .order(Arel.sql("issues.due_on IS NULL, issues.due_on ASC, issues.id")).map do |i|
    { project_key: i.project.key, number: i.number, due_on: i.due_on&.to_s }
  end
end

STEPS["saas.09"] = lambda do
  h = live(Issue.where(account_id: 1)).group(:status).count
  STATUSES.to_h { |s| [s, h[s] || 0] }
end

STEPS["saas.10"] = lambda do
  Label.where(account_id: 1)
       .joins("LEFT JOIN issue_labels il ON il.label_id = labels.id LEFT JOIN issues i ON i.id = il.issue_id AND i.deleted_at IS NULL")
       .group("labels.id", "labels.name")
       .order(Arel.sql("COUNT(i.id) DESC, labels.id"))
       .pluck("labels.id", "labels.name", Arel.sql("COUNT(i.id)")).map do |id, name, n|
    { label_id: id, name: name, issues: n }
  end
end

STEPS["saas.11"] = lambda do
  live(Issue.where(account_id: 1)).where("due_on < ?", TODAY).where(status: OPEN_STATUSES)
    .group(:assignee_id).having("COUNT(*) >= 1")
    .order(Arel.sql("COUNT(*) DESC, issues.assignee_id IS NOT NULL, issues.assignee_id"))
    .pluck(:assignee_id, Arel.sql("COUNT(*)"), Arel.sql("MIN(due_on)")).map do |a, n, d|
    { assignee_id: a, count: n, oldest_due_on: d.to_s }
  end
end

STEPS["saas.22"] = lambda do
  rel = Project.where(account_id: 1)
  { live: rel.where(deleted_at: nil).count, with_deleted: rel.count, only_deleted: rel.where.not(deleted_at: nil).count }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
