# Workflow, ActiveRecord side (D1836). `ruby run.rb <db> [R01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "bigdecimal"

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
class << Time
  def now(**) = NOW.dup
end

LOG = []
def ev(name) = LOG << name

class Project < ActiveRecord::Base
  enum :status, { draft: "draft", active: "active", archived: "archived" }
  has_many :tasks, dependent: :destroy, inverse_of: :project
  accepts_nested_attributes_for :tasks, allow_destroy: true, limit: 4, reject_if: ->(a) { a["title"].to_s.strip.empty? }
  validates :name, length: { minimum: 1 }

  before_validation { ev "P.before_validation" }
  after_validation { ev "P.after_validation" }
  before_save { ev "P.before_save" }
  before_create { ev "P.before_create" }
  before_update { ev "P.before_update" }
  after_create { ev "P.after_create" }
  after_update { ev "P.after_update" }
  after_save { ev "P.after_save" }
  before_destroy { ev "P.before_destroy" }
  after_destroy { ev "P.after_destroy" }
  after_commit(on: :create) { ev "P.commit_create" }
  after_commit { ev "P.commit_any" }
  after_rollback { ev "P.rollback" }
end

class Task < ActiveRecord::Base
  enum :state, { todo: "todo", doing: "doing", done: "done" }
  belongs_to :project, inverse_of: :tasks
  validates :hours, numericality: { greater_than_or_equal_to: 0 }

  before_save { ev "T.before_save" }
  after_save { ev "T.after_save" }
  before_destroy { ev "T.before_destroy" }
  after_destroy { ev "T.after_destroy" }
  after_commit { ev "T.commit" }
  after_rollback { ev "T.rollback" }
end

def counts = { projects: Project.count, tasks: Task.count }
def pstate(id) = Project.find(id).then { |p| [p.name, p.status, p.priority, p.lock_version] }
def logged
  LOG.clear
  yield
  LOG.dup
ensure
  LOG.clear
end
def tasks_of(id) = Task.where(project_id: id).order(:id).pluck(:id, :title, :state, :hours)
def sym(klass, &blk)
  blk.call
  "ok"
rescue klass
  "raised"
end

STEPS = {}

STEPS["W01"] = lambda do
  { counts: Project.group(:status).order(:status).count.to_a, active: Project.active.order(:id).pluck(:name),
    not_archived: Project.not_archived.order(:id).pluck(:name),
    predicates: Project.order(:id).map { |p| [p.name, p.active?, p.draft?, p.archived?] }, statuses: Project.statuses.keys,
    task_states: Task.group(:state).order(:state).count.to_a, done: Task.done.count, not_done: Task.not_done.order(:id).pluck(:title),
    active_or_draft: Project.active.or(Project.draft).order(:id).pluck(:name),
    combo: Project.where.not(status: :archived).where(priority: 2..).order(:id).pluck(:name),
    summed: Project.joins(:tasks).group(:status).order(:status).sum("tasks.hours").to_a }
end

STEPS["W02"] = lambda do
  p = Project.find(2)
  r = p.active!
  mid = [p.status, p.lock_version, pstate(2)]
  n = Project.where(status: :draft).update_all(status: "archived")
  p.update!(priority: 7)
  Project.find(4).archived!
  { bang: r, mid: mid, n: n, after: Project.order(:id).map { |x| [x.name, x.status, x.lock_version] },
    archived: Project.archived.order(:id).pluck(:name), task: Task.find(1).tap { |t| t.doing! }.state, tasks_doing: Task.doing.order(:id).pluck(:id) }
end

STEPS["W03"] = lambda do
  a = Project.find(1)
  b = Project.find(1)
  a.update!(name: "Alpha A")
  stale = begin; b.update!(name: "Alpha B"); "ok"; rescue ActiveRecord::StaleObjectError; "stale"; end
  del = begin; b.destroy; "ok"; rescue ActiveRecord::StaleObjectError; "stale"; end
  tasks_left = Task.where(project_id: 1).count
  b.reload
  b.update!(name: "Alpha B")
  { a_lock: a.lock_version, stale: stale, del: del, tasks_left: tasks_left, final: pstate(1), b_lock: b.lock_version,
    same_value: (c = Project.find(1); c.update!(name: "Alpha B"); c.lock_version) }
end

STEPS["W04"] = lambda do
  lock = ->(id) { Project.find(id).lock_version }
  Project.where(id: 4).update_all(priority: 9)
  l1 = lock.(4)
  Project.where(id: 4).update_all("priority = priority + 1")
  l2 = lock.(4)
  p = Project.find(4)
  p.touch
  l3 = [p.lock_version, lock.(4)]
  p.update_columns(priority: 0)
  l4 = [p.lock_version, lock.(4)]
  Project.where(id: 4).update_all(priority: 4)
  l5 = lock.(4)
  Project.update_counters(4, priority: 1)
  l6 = lock.(4)
  p = Project.find(4)
  p.increment!(:priority)
  l7 = [p.lock_version, lock.(4), p.priority]
  Project.update_counters(4, priority: 1, touch: true)
  l8 = [lock.(4), Project.find(4).updated_at.utc.strftime("%H:%M")]
  { l1: l1, l2: l2, l3: l3, l4: l4, l5: l5, l6: l6, l7: l7, l8: l8, priority: Project.find(4).priority }
end

STEPS["W05"] = lambda do
  p = nil
  log = logged do
    p = Project.create!(name: "Epsilon", status: "draft", priority: 1,
                        tasks_attributes: [{ title: "a", state: "todo", hours: 2 }, { title: "", state: "todo", hours: 1 },
                                           { title: "c", state: "doing", hours: 3 }, { title: "  ", state: "done", hours: 9 }])
  end
  { id: p.id, tasks: tasks_of(p.id).map { |t| t.drop(1) }, task_ids: Task.where(project_id: p.id).order(:id).pluck(:id), log: log,
    counts: counts, lock: Project.find(p.id).lock_version }
end

STEPS["W06"] = lambda do
  p = Project.find(4)
  t = Task.where(project_id: 4).order(:id).to_a
  lock0 = p.lock_version
  log = logged do
    p.update!(tasks_attributes: [{ id: t[0].id, hours: 40 }, { id: t[1].id, _destroy: "1" }, { id: t[2].id, title: "" },
                                 { title: "extra", state: "todo", hours: 1 }])
  end
  after_children = [Project.find(4).lock_version, tasks_of(4)]
  log2 = logged { p.update!(name: "Delta 2", tasks_attributes: [{ id: t[0].id, hours: 41 }]) }
  missing = begin; p.update!(tasks_attributes: [{ id: 99_999, hours: 1 }]); "ok"; rescue ActiveRecord::RecordNotFound; "not_found"; end
  { lock0: lock0, log: log, after_children: after_children, log2: log2, final: [Project.find(4).lock_version, tasks_of(4)], missing: missing }
end

STEPS["W07"] = lambda do
  p = Project.find(1)
  r = begin
    p.update!(tasks_attributes: 5.times.map { |i| { title: "n#{i}", state: "todo", hours: 1 } })
    "ok"
  rescue ActiveRecord::NestedAttributes::TooManyRecords
    "too_many"
  end
  four = begin
    p.update!(tasks_attributes: 4.times.map { |i| { title: "m#{i}", state: "todo", hours: 1 } })
    "ok"
  rescue ActiveRecord::NestedAttributes::TooManyRecords
    "too_many"
  end
  { five: r, four: four, tasks: Task.where(project_id: 1).count, titles: Task.where(project_id: 1).order(:id).pluck(:title) }
end

STEPS["W08"] = lambda do
  before = counts
  p = Project.new(name: "Bad", status: "draft", tasks_attributes: [{ title: "x", state: "todo", hours: -1 }, { title: "y", state: "todo", hours: 2 }])
  saved = p.save
  empty = Project.new(name: "", status: "draft")
  saved2 = empty.save
  { saved: saved, keys: p.errors.attribute_names.map(&:to_s).sort, empty_saved: saved2, empty_keys: empty.errors.attribute_names.map(&:to_s),
    before: before, after: counts, persisted: p.persisted? }
end

STEPS["W09"] = lambda do
  p = nil
  log = logged { p = Project.create!(name: "Zeta", status: "active") }
  with_tasks = nil
  log2 = logged { with_tasks = Project.create!(name: "Eta", status: "draft", tasks_attributes: [{ title: "t1", state: "todo", hours: 1 }, { title: "t2", state: "todo", hours: 2 }]) }
  { create: log, nested: log2, ids: [p.id, with_tasks.id] }
end

STEPS["W10"] = lambda do
  p = Project.find(3)
  upd = logged { p.update!(priority: 8) }
  same = logged { p.update!(priority: 8) }
  touched = logged { p.touch }
  saved_no_change = logged { p.save! }
  bumped = logged { p.update!(name: "Gamma 2", status: "active") }
  { update: upd, same: same, touch: touched, save: saved_no_change, bumped: bumped, state: pstate(3) }
end

STEPS["W11"] = lambda do
  p = Project.find(2)
  tasks = Task.where(project_id: 2).count
  log = logged { p.destroy }
  p2 = Project.find(1)
  n = Task.where(project_id: 1).count
  log2 = logged { p2.destroy }
  { log: log, tasks: tasks, log2: log2, n: n, counts: counts, destroyed: [p.destroyed?, p2.destroyed?] }
end

STEPS["W12"] = lambda do
  a = b = nil
  log = logged do
    ActiveRecord::Base.transaction do
      a = Project.create!(name: "Theta", status: "draft")
      b = Project.create!(name: "Iota", status: "draft")
      Task.create!(project: a, title: "inner", state: "todo", hours: 1)
      ev "block_end"
    end
  end
  { log: log, ids: [a.id, b.id], counts: counts }
end

STEPS["W13"] = lambda do
  before = counts
  c = nil
  log = logged do
    ActiveRecord::Base.transaction do
      c = Project.create!(name: "Kappa", status: "draft")
      Task.create!(project: c, title: "gone", state: "todo", hours: 1)
      raise ActiveRecord::Rollback
    end
  end
  { log: log, before: before, after: counts, found: Project.where(name: "Kappa").exists? }
end

STEPS["W14"] = lambda do
  before = counts
  log = logged do
    ActiveRecord::Base.transaction do
      Project.create!(name: "Lambda", status: "draft")
      ActiveRecord::Base.transaction(requires_new: true) do
        Project.create!(name: "Mu", status: "draft")
        Task.create!(project: Project.find_by!(name: "Mu"), title: "inner", state: "todo", hours: 1)
        raise ActiveRecord::Rollback
      end
      Project.create!(name: "Nu", status: "draft")
      ev "block_end"
    end
  end
  { log: log, names: Project.where(name: %w[Lambda Mu Nu]).order(:name).pluck(:name), counts: [before, counts] }
end

STEPS["W15"] = lambda do
  before = counts
  err = nil
  log = logged do
    begin
      ActiveRecord::Base.transaction do
        Project.create!(name: "Xi", status: "draft")
        Project.create!(name: "", status: "draft")
      end
    rescue ActiveRecord::RecordInvalid => e
      err = e.class.name
    end
  end
  log2 = logged do
    begin
      ActiveRecord::Base.transaction do
        Project.create!(name: "Omicron", status: "draft")
        raise "boom"
      end
    rescue RuntimeError => e
      err = [err, e.message]
    end
  end
  { err: err, log: log, log2: log2, before: before, after: counts }
end

STEPS["W16"] = lambda do
  log = logged do
    Project.transaction do
      Project.create!(name: "Pi", status: "draft")
      Project.with_connection do |c|
        c.create_savepoint("a")
        Project.create!(name: "Rho", status: "draft")
        c.rollback_to_savepoint("a")
        Project.create!(name: "Sigma", status: "draft")
        c.release_savepoint("a")
      end
    end
  end
  # Rails does not know a raw savepoint: a record written inside a rolled-back one still reaches `commit_records`,
  # where records of the same class and id are folded into one (`prepare_instances_to_run_callbacks_on`); SQLite hands
  # Rho's id to Sigma, PostgreSQL does not, so the log differs per dialect and Loco must do the same.
  { log: log, names: Project.where(name: %w[Pi Rho Sigma]).order(:name).pluck(:name) }
end

STEPS["W17"] = lambda do
  p = Project.find(4)
  stale = Project.find(4)
  log = logged { p.update!(tasks_attributes: [{ id: Task.where(project_id: 4).order(:id).first.id, hours: 1 }], priority: 6) }
  r = begin; stale.update!(priority: 66); "ok"; rescue ActiveRecord::StaleObjectError; "stale"; end
  { log: log, stale: r, lock: Project.find(4).lock_version }
end

STEPS["W18"] = lambda do
  { projects: Project.order(:id).pluck(:name, :status, :lock_version), tasks: Task.group(:state).order(:state).count.to_a,
    hours: Task.where(state: :done).sum(:hours), counts: counts }
end

wanted = STEPS.keys if wanted.empty?
STEPS.sort_by { |k, _| k }.each do |id, f|
  next unless wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
