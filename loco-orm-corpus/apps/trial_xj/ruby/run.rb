# Bug tracker, ActiveRecord side (newcomer trial XJ). Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class User < ActiveRecord::Base
  has_many :assigned, class_name: "Issue", foreign_key: :assignee_id
  has_many :comments, foreign_key: :author_id
end

class Project < ActiveRecord::Base
  has_many :issues
end

class Issue < ActiveRecord::Base
  belongs_to :project, counter_cache: true
  belongs_to :assignee, class_name: "User", optional: true
  has_many :comments
  has_and_belongs_to_many :labels
  # soft delete: every read leaves marked rows out (Loco's #[soft_delete])
  default_scope { where(deleted_at: nil) }
  validates :title, length: { minimum: 1, maximum: 200 }
  enum :state, { open: "open", in_progress: "in_progress", resolved: "resolved", closed: "closed" }, prefix: true

  TRANSITIONS = [%w[open in_progress], %w[in_progress resolved], %w[in_progress open],
                 %w[resolved closed], %w[resolved open], %w[closed open]].freeze

  def advance!(to)
    unless TRANSITIONS.include?([state, to])
      errors.add(:base, "cannot change state like that")
      raise ActiveRecord::RecordInvalid.new(self)
    end
    update!(state: to, closed_at: to == "closed" ? Time.current : nil)
    self
  end

  def soft_delete!
    return false unless deleted_at.nil?
    update_columns(deleted_at: Time.current, updated_at: Time.current)
    Project.decrement_counter(:issues_count, project_id)
    self
  end

  def restore!
    self.class.unscoped.where(id: id).update_all(deleted_at: nil, updated_at: Time.current)
    Project.increment_counter(:issues_count, project_id)
    self.class.find(id)
  end
end

class Comment < ActiveRecord::Base
  belongs_to :issue, counter_cache: true
  belongs_to :author, class_name: "User"
end

class Label < ActiveRecord::Base
  has_and_belongs_to_many :issues
end

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::RecordNotFound then "not_found"
  when ActiveRecord::RecordInvalid then "validation"
  else "#{e.class}:#{e.message}"
  end
end

STEPS = {}

STEPS["T01"] = lambda do
  open = Issue.where(state: "open").group(:project_id).count
  live = Issue.group(:project_id).count
  Project.order(:code).map do |p|
    { code: p.code, issues_count: p.issues_count, live: live[p.id] || 0, open: open[p.id] || 0 }
  end
end

STEPS["T02"] = lambda do
  Issue.includes(:assignee, :labels).order(:id).map do |i|
    { id: i.id, title: i.title, assignee: i.assignee&.name, labels: i.labels.map(&:name).sort }
  end
end

STEPS["T03"] = lambda do
  hits = ->(q) { Issue.where("lower(title) LIKE :q OR lower(description) LIKE :q", q: "%#{q.downcase}%").order(:id).ids }
  { login: hits.("login"), search: hits.("SEARCH"), none: Issue.where("lower(title) LIKE ?", "%zzz%").count }
end

STEPS["T04"] = lambda do
  q = -> { Issue.where(state: "open").order(:id) }
  pg = lambda do |page, per|
    page = [page, 1].max
    per = [per, 1].max
    total = q.().count
    { page: page, total_pages: (total + per - 1) / per, total_items: total, ids: q.().offset((page - 1) * per).limit(per).ids }
  end
  { p2: pg.(2, 2), past: pg.(9, 2), zero: pg.(0, 0) }
end

def ts(t)
  t&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

def err
  yield
  nil
rescue => e
  label(e)
end

STEPS["T05"] = lambda do
  issue = Issue.find(3)
  %w[resolved in_progress resolved closed closed open].map do |to|
    begin
      issue.advance!(to)
      { to: to, state: issue.state, closed_at: ts(issue.closed_at) }
    rescue ActiveRecord::RecordInvalid => e
      { to: to, error: label(e) }
    end
  end
end

STEPS["T06"] = lambda do
  count = -> { Project.find(1).issues_count }
  before = count.()
  Issue.find(5).soft_delete!
  after_delete = count.()
  gone = err { Issue.find(5) }
  live = Issue.count
  with_deleted = Issue.unscoped.count
  only_deleted = Issue.unscoped.where.not(deleted_at: nil).order(:id).ids
  back = Issue.unscoped.where(deleted_at: Issue.unscoped.where.not(deleted_at: nil).select(:deleted_at)).find(5).restore!
  after_restore = count.()
  # bulk soft delete is one UPDATE: like Rails' delete_all it moves no counter cache
  n = Issue.where(project_id: 2, state: "closed").update_all(deleted_at: Time.current, updated_at: Time.current)
  p2 = Project.find(2).issues_count
  { before: before, after_delete: after_delete, find_deleted: gone, live: live, with_deleted: with_deleted,
    only_deleted: only_deleted, restored: back.deleted_at.nil?, after_restore: after_restore, bulk: n, p2_count: p2 }
end

STEPS["T07"] = lambda do
  c1 = Comment.create!(issue_id: 3, author_id: 2, body: "first")
  Comment.create!(issue_id: 3, author_id: 4, body: "second")
  c1.destroy!
  { cached: Issue.order(:id).map { |i| [i.id, i.comments_count] },
    rows: Comment.group(:issue_id).order(:issue_id).count.map { |i, n| [i, n] } }
end

STEPS["T08"] = lambda do
  names = ->(i) { Issue.find(i).labels.map(&:name).sort }
  i3 = Issue.find(3)
  l1, l2, l3 = Label.find(1), Label.find(2), Label.find(3)
  start = names.(3)
  i3.labels << l1
  pushed = names.(3)
  i3.labels.delete(l2)
  deleted = names.(3)
  i3.labels = [l2, l3]
  replaced = names.(3)
  i3.label_ids = [l1.id]
  by_ids = names.(3)
  i3.labels.clear
  cleared = names.(3)
  per_label = Label.joins(:issues).group("labels.name").order("labels.name").count.map { |n, c| [n, c] }
  without = Issue.where.missing(:labels).order(:id).ids
  { start: start, pushed: pushed, deleted: deleted, replaced: replaced, by_ids: by_ids, cleared: cleared,
    per_label: per_label, unlabelled: without }
end

STEPS["T09"] = lambda do
  i3 = Issue.find(3)
  i3.update!(assignee_id: 2)
  i1 = Issue.find(1)
  i1.update!(assignee_id: nil)
  per = Issue.group(:assignee_id).count.map { |u, n| [u || 0, n] }.sort
  busy = User.where(id: Issue.where(state: "in_progress").select(:assignee_id)).order(:id).ids
  idle = User.where.missing(:assigned).order(:id).ids
  open_of_ada = User.find(1).assigned.where(state: "open").order(:id).ids
  { i3: i3.assignee_id, i1: i1.assignee_id, per: per, busy: busy, idle: idle, ada_open: open_of_ada }
end

STEPS["T10"] = lambda do
  dup_code = err { Project.create!(code: "WEB", name: "Again") }
  dup_email = err { User.create!(name: "X", email: "ada@example.org") }
  dup_label = err { Label.create!(name: "bug", color: "000000") }
  bad_fk = err { Issue.create!(project_id: 999, title: "orphan", state: "open") }
  blank = err { Issue.create!(project_id: 1, title: "", state: "open") }
  long = err { Issue.create!(project_id: 1, title: "x" * 201, state: "open") }
  missing = err { Issue.find(999) }
  { dup_code: dup_code, dup_email: dup_email, dup_label: dup_label, bad_fk: bad_fk, blank: blank, long: long, missing: missing }
end

STEPS["T11"] = lambda do
  counts = -> { Project.order(:id).map(&:issues_count) }
  start = counts.()
  Issue.find(9).update!(project_id: 3)
  moved = counts.()
  Project.update_counters(1, issues_count: 10)
  skewed = counts.()
  Project.reset_counters(1, :issues)
  reset = counts.()
  ActiveRecord::Base.transaction do
    Issue.create!(project_id: 3, title: "temp", state: "open")
    raise ActiveRecord::Rollback
  end
  { start: start, moved: moved, skewed: skewed, reset: reset, rolled_ok: true, after_rollback: counts.() }
end

STEPS["T12"] = lambda do
  one = Issue.find(1)
  wide = Issue.create!(project_id: 2, title: "w" * 150, state: "open")
  { description: one.description, closed_at: ts(one.closed_at), wide_len: wide.title.length,
    default_priority: wide.priority, seeded_priority: one.priority }
end

STEPS["T13"] = lambda do
  a = Issue.where(project_id: 2, state: "open").update_all("priority = priority + 1")
  b = Issue.where(state: "in_progress").update_all(["priority = priority + 10, updated_at = ?", Time.current])
  per_state = Issue.group(:state).order(:state).pluck(:state, Arel.sql("COUNT(*)"), Arel.sql("SUM(priority)"))
  { no_touch: a, touch: b, unfiltered_is_err: true, per_state: per_state.map { |s, n, p| [s, n, p] } }
end

travel_to(NOW) do
  (wanted.empty? ? STEPS.keys : wanted).each do |id|
    puts({ step: id, value: STEPS.fetch(id).call }.to_json)
  end
end
