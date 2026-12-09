# Saas, ActiveRecord side. `ruby run.rb <sqlite-path> [saas.01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "digest"
require "bigdecimal"

ActiveRecord.default_timezone = :utc
path, *wanted = ARGV
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: path, pool: 40, timeout: 5000, default_transaction_mode: :immediate)
ActiveRecord::Base.connection.execute("PRAGMA foreign_keys = ON")
ActiveRecord::Base.connection.execute("PRAGMA busy_timeout = 5000")

NOW = Time.utc(2025, 3, 10, 15, 30, 0)
# SQLite timestamps are text. AR omits ".000000" when usec = 0; the corpus stores the fixed
# 6-digit form (gen.rs, CONVENTIONS section 13.3) and text comparison needs the same form.
module ActiveRecord::ConnectionAdapters::Quoting
  def quoted_date(value)
    value = value.getutc if value.acts_like?(:time) && !value.utc?
    result = value.to_fs(:db)
    value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
  end
end
# Every timestamp a step writes is NOW (CONVENTIONS section 2).
class << Time
  def now(**) = NOW.dup
end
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

STEPS["saas.12"] = lambda do
  base = AuditEvent.where(account_id: 1).order(created_at: :desc, id: :desc)
  p1 = base.limit(50).to_a
  next { page1: p1.map(&:id), cursor: nil, page2: [] } if p1.size < 50
  l = p1.last
  # SQLite stores text with six fractional digits; bind the same text so equality holds.
  c = l.created_at.utc.strftime("%Y-%m-%d %H:%M:%S.%6N")
  p2 = base.where("created_at < ? OR (created_at = ? AND id < ?)", c, c, l.id).limit(50).to_a
  { page1: p1.map(&:id), cursor: "#{ts(l.created_at)}|#{l.id}", page2: p2.map(&:id) }
end

STEPS["saas.13"] = lambda do
  evs = AuditEvent.where(auditable_type: "Issue", auditable_id: 1).order(:created_at, :id).to_a
  users = User.where(id: evs.select { |e| e.actor_type == "User" }.map(&:actor_id)).index_by(&:id)
  keys = ApiKey.where(id: evs.select { |e| e.actor_type == "ApiKey" }.map(&:actor_id)).index_by(&:id)
  evs.map do |e|
    actor = case e.actor_type when "User" then users[e.actor_id]&.name when "ApiKey" then keys[e.actor_id]&.name else "system" end
    ch = e.audited_changes
    { id: e.id, action: e.action, actor: actor, audited_changes: ch, created_at: ts(e.created_at) }
  end
end

STEPS["saas.14"] = lambda do
  live(Membership.where(account_id: 1)).includes(:user)
    .order(Arel.sql("CASE role WHEN 'owner' THEN 0 WHEN 'admin' THEN 1 WHEN 'member' THEN 2 ELSE 3 END"), :user_id).map do |m|
    { user_id: m.user_id, email: m.user.email, role: m.role, accepted: !m.accepted_at.nil? }
  end
end

STEPS["saas.15"] = lambda do
  Account.where(id: 1..6).order(:id).map do |a|
    used = live(Membership.where(account_id: a.id)).where.not(accepted_at: nil).where.not(role: "guest").count
    { account_id: a.id, seats_used: used, seats_limit: a.seats_limit,
      over_limit: !a.seats_limit.nil? && used > a.seats_limit }
  end
end

STEPS["saas.16"] = lambda do
  base = live(Issue.where(account_id: 1))
  { empty: base.where(id: []).count, one: base.where(id: [1]).count, huge: base.where(id: (1000..70999).to_a).count }
end

STEPS["saas.17"] = lambda do
  %w[1 2 3 4 8 0].map do |d|
    k = ApiKey.find_by(token_digest: d * 64)
    a = k && Account.where(deleted_at: nil).find_by(id: k.account_id)
    if k && k.revoked_at.nil? && (k.expires_at.nil? || k.expires_at > NOW) && a && a.status == 0
      { account_id: a.id, key_id: k.id, scopes: k.scopes.split(",").map(&:strip).reject(&:empty?).sort }
    else
      { error: "forbidden" }
    end
  end
end

STEPS["saas.18"] = lambda do
  [1, 3].map do |aid|
    base = live(Issue.where(account_id: aid))
    { account_id: aid,
      has_overdue: base.where("due_on < ?", TODAY).where(status: OPEN_STATUSES).exists?,
      has_unassigned_urgent: base.where(assignee_id: nil, priority: 0).exists? }
  end
end

STEPS["saas.19"] = lambda do
  base = live(Issue.where(account_id: 1))
  { reporters: base.distinct.count(:reporter_id), assignees: base.distinct.count(:assignee_id) }
end

STEPS["saas.20"] = lambda do
  rel = live(Issue.where(account_id: 1)).where("closed_at >= ? AND closed_at < ?", Time.utc(2025, 2, 24), Time.utc(2025, 3, 10))
  rel.group(Arel.sql("date(closed_at)")).order(Arel.sql("date(closed_at)"))
     .pluck(Arel.sql("date(closed_at)"), Arel.sql("COUNT(*)"), Arel.sql("SUM(estimate_points)")).map do |d, n, p|
    { day: d, issues: n, points: format("%.1f", BigDecimal((p || 0).to_s)) }
  end
end

STEPS["saas.21"] = lambda do
  from = Time.utc(2025, 3, 9, 5); to = Time.utc(2025, 3, 10, 4)
  ids = live(Issue.where(account_id: 1)).where("created_at >= ? AND created_at < ?", from, to).order(:id).pluck(:id)
  { from: ts(from), to: ts(to), issue_ids: ids }
end

STEPS["saas.22"] = lambda do
  rel = Project.where(account_id: 1)
  { live: rel.where(deleted_at: nil).count, with_deleted: rel.count, only_deleted: rel.where.not(deleted_at: nil).count }
end

# ---------------------------------------------------------------- writes

class Abort < StandardError
  attr_reader :label
  def initialize(label) = (@label = label; super(label))
end

def err_label(e)
  case e
  when Abort then e.label
  when ActiveRecord::StaleObjectError then "stale"
  when ActiveModel::RangeError then "out_of_range"
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::NotNullViolation then "not_null_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::RecordInvalid then "validation"
  else raise e
  end
end

def guarded
  yield
rescue StandardError => e
  { error: err_label(e) }
end

def audit!(account_id, actor, action, subject, changes = nil)
  AuditEvent.create!(account_id: account_id, actor_type: actor[0], actor_id: actor[1], action: action,
                     auditable_type: subject[0], auditable_id: subject[1], audited_changes: changes)
end

def create_issue!(project_id, reporter_id, title, priority)
  project = Project.lock.find(project_id)
  number = project.next_issue_number
  raise Abort.new("out_of_range") if number + 1 > 2_147_483_647
  issue = Issue.new(account_id: project.account_id, project_id: project.id, number: number, title: title,
                    priority: priority, status: "open", reporter_id: reporter_id)
  issue.save!(validate: false)
  project.update!(next_issue_number: number + 1, issues_count: project.issues_count + 1)
  [issue, project]
end

def create_issue_audited(project_id, user, title, priority)
  ActiveRecord::Base.transaction do
    issue, project = create_issue!(project_id, user, title, priority)
    audit!(issue.account_id, ["User", user], "issue.created", ["Issue", issue.id],
           { "priority" => [nil, priority], "status" => [nil, "open"], "title" => [nil, title] })
    { id: issue.id, number: issue.number, project_issues_count: project.issues_count,
      project_next_issue_number: project.next_issue_number }
  end
end

STEPS["saas.23"] = -> { guarded { create_issue_audited(1, 1, "Fix login redirect", 1) } }
STEPS["saas.24"] = -> { guarded { create_issue_audited(8, 9, "One too many", 2) } }

STEPS["saas.25"] = lambda do
  guarded do
    ActiveRecord::Base.transaction do
      issue = Issue.find(1)
      issue.update!(status: "done", closed_at: NOW)
      audit!(issue.account_id, ["User", 2], "issue.updated", ["Issue", 1],
             { "closed_at" => [nil, ts(NOW)], "status" => %w[open done] })
      { status: issue.status, closed_at: ts(issue.closed_at), lock_version: issue.lock_version, updated_at: ts(issue.updated_at) }
    end
  end
end

STEPS["saas.26"] = lambda do
  guarded do
    issue = Issue.find(1)
    issue.assign_attributes(title: "Login fails with SSO", status: "open")
    changed = issue.changed?
    issue.save!
    back = Issue.find(1)
    { changed: changed, lock_version: back.lock_version, updated_at: ts(back.updated_at) }
  end
end

STEPS["saas.27"] = lambda do
  a = Issue.find(3); b = Issue.find(3)
  one = lambda do |&blk|
    r = blk.call
    { lock_version: r.lock_version }
  rescue ActiveRecord::StaleObjectError => e
    { error: err_label(e) }
  end
  first = one.call { a.update!(title: "Write runbook v2"); a }
  second = one.call { b.update!(priority: 0); b }
  { first: first, second: second }
end

STEPS["saas.29"] = lambda do
  guarded do
    ActiveRecord::Base.transaction do
      project = Project.find(2)
      n = Issue.where(project_id: 2, deleted_at: nil).update_all(deleted_at: NOW, updated_at: NOW)
      project.update!(deleted_at: NOW, issues_count: 0)
      audit!(project.account_id, ["User", 1], "project.deleted", ["Project", 2], { "deleted_at" => [nil, ts(NOW)] })
      { issues_soft_deleted: n }
    end
  end
end

STEPS["saas.30"] = lambda do
  guarded do
    ActiveRecord::Base.transaction do
      Project.find(3).update!(deleted_at: nil)
      { restored: true }
    end
  end
end

STEPS["saas.31"] = lambda do
  guarded do
    have = IssueLabel.where(label_id: 2).pluck(:issue_id)
    ids = Issue.where(project_id: 1, status: "open").order(:id).pluck(:id) - have
    IssueLabel.insert_all(ids.map { |i| { issue_id: i, label_id: 2, created_at: NOW } }) unless ids.empty?
    { inserted: ids.size }
  end
end

STEPS["saas.32"] = lambda do
  guarded do
    ActiveRecord::Base.transaction do
      Membership.find(2).update!(deleted_at: NOW)
      unassigned = Issue.where(account_id: 1, assignee_id: 2, deleted_at: nil)
                        .update_all(["assignee_id = NULL, updated_at = ?, lock_version = lock_version + 1", NOW])
      unled = Project.where(account_id: 1, lead_id: 2, deleted_at: nil).update_all(lead_id: nil, updated_at: NOW)
      audit!(1, ["User", 1], "membership.removed", ["Membership", 2])
      { unassigned: unassigned, projects_unled: unled }
    end
  end
end

STEPS["saas.33"] = lambda do
  guarded do
    ActiveRecord::Base.transaction do
      others = Membership.where(account_id: 3, role: "owner", deleted_at: nil).where.not(accepted_at: nil).where.not(id: 8).count
      raise Abort, "forbidden" if others.zero?
      { removed: true }
    end
  end
end

# ---------------------------------------------------------------- batch 2

def with_retry
  tries = 0
  begin
    yield
  rescue ActiveRecord::Deadlocked, ActiveRecord::SerializationFailure, ActiveRecord::StatementTimeout,
         ActiveRecord::LockWaitTimeout, SQLite3::BusyException
    tries += 1
    retry if tries <= 3
    raise
  end
end

# n threads released together by a start latch; each result is [:ok, v] or [:err, label].
def concurrently(n)
  latch = Queue.new
  threads = (0...n).map do |k|
    Thread.new do
      latch.pop
      ActiveRecord::Base.connection_pool.with_connection do
        [:ok, with_retry { yield k }]
      rescue ActiveRecord::StatementTimeout, ActiveRecord::LockWaitTimeout, SQLite3::BusyException
        [:err, "lock_timeout"]
      rescue StandardError => e
        [:err, err_label(e)]
      end
    end
  end
  n.times { latch << true }
  threads.map(&:value)
end

STEPS["saas.28"] = lambda do
  rs = concurrently(8) { |k| create_issue_audited(2, 1, "Concurrent #{k}", 2) }
  bad = rs.find { |t, _| t == :err }
  next({ error: bad[1] }) if bad
  nums = rs.map { |_, v| v[:number] }.sort
  { created: nums.size, numbers: nums }
end

def accept_invitation(token)
  guarded do
    ActiveRecord::Base.transaction do
      inv = Invitation.find_by(token: token) or raise Abort, "not_found"
      raise Abort, "validation" if inv.accepted_at || inv.expires_at <= NOW
      n = Invitation.where(id: inv.id, accepted_at: nil).update_all(accepted_at: NOW, updated_at: NOW)
      raise Abort, "validation" if n.zero?
      user = User.where("lower(email) = ?", inv.email.downcase).order(:id).first
      created = user.nil?
      user ||= User.create!(email: inv.email, name: inv.email.split("@").first, time_zone: "Etc/UTC", sign_in_count: 0)
      m = Membership.create!(account_id: inv.account_id, user_id: user.id, role: inv.role,
                             invited_by_id: inv.invited_by_id, accepted_at: NOW)
      audit!(inv.account_id, ["User", inv.invited_by_id], "membership.created", ["Membership", m.id])
      { user_id: user.id, membership_id: m.id, created_user: created }
    end
  end
end

STEPS["saas.34"] = -> { %w[a d].map { |t| accept_invitation(t * 32) } }
STEPS["saas.35"] = -> { accept_invitation("b" * 32) }

STEPS["saas.36"] = lambda do
  rs = concurrently(2) do
    r = accept_invitation("c" * 32)
    raise Abort, r[:error] if r[:error]
    r
  end
  failed = rs.select { |t, _| t == :err }.map { |_, l| l }.sort
  { succeeded: rs.count { |t, _| t == :ok }, failed: failed.size, failed_errors: failed }
end

STEPS["saas.37"] = lambda do
  guarded do
    ActiveRecord::Base.transaction do
      cutoff = Time.utc(2024, 12, 10, 15, 30, 0)
      ids = ApiKey.where(account_id: 2, revoked_at: nil)
                  .where("last_used_at < ? OR (last_used_at IS NULL AND created_at < ?)", cutoff, cutoff)
                  .order(:id).pluck(:id)
      unless ids.empty?
        ApiKey.where(id: ids).update_all(revoked_at: NOW, updated_at: NOW)
        AuditEvent.insert_all(ids.map do |i|
          { account_id: 2, actor_type: "System", actor_id: nil, action: "api_key.revoked",
            auditable_type: "ApiKey", auditable_id: i, audited_changes: nil, created_at: NOW }
        end)
      end
      { revoked: ids, audit_rows: ids.size }
    end
  end
end

STEPS["saas.38"] = lambda do
  guarded do
    n = Account.where(id: 4).delete_all
    { deleted: n, audit_rows_remaining: AuditEvent.where(account_id: 4).count }
  end
end

STEPS["saas.39"] = lambda do
  rows = [["Imp 1", 1], ["Imp 2", 2], ["Imp 3", nil], ["Imp 4", 1], ["Imp 5", 999_999]]
  guarded do
    ActiveRecord::Base.transaction do
      numbers = []
      failed = []
      rows.each_with_index do |(title, rep), i|
        begin
          ActiveRecord::Base.transaction(requires_new: true) do
            issue, = create_issue!(1, rep, title, 2)
            numbers << issue.number
          end
        rescue StandardError => e
          failed << { index: i, error: err_label(e) }
        end
      end
      { imported: numbers.size, numbers: numbers, failed: failed }
    end
  end
end

STEPS["saas.40"] = lambda do
  r = guarded do
    ActiveRecord::Base.transaction do
      Label.create!(account_id: 2, name: "triage", color: "#cccccc")
      ActiveRecord::Base.transaction(requires_new: true) do
        Label.create!(account_id: 2, name: "urgent", color: "#cccccc")
        begin
          ActiveRecord::Base.transaction(requires_new: true) do
            Label.create!(account_id: 2, name: "TRIAGE", color: "#cccccc")
          end
        rescue ActiveRecord::RecordNotUnique
          nil
        end
        raise ActiveRecord::Rollback
      end
      nil
    end
  end
  next r if r.is_a?(Hash) && r[:error]
  { labels: Label.where(account_id: 2).pluck(:name).sort_by(&:b) }
end

def deep_sort(v)
  case v
  when Hash then v.keys.sort.to_h { |k| [k, deep_sort(v[k])] }
  when Array then v.map { |x| deep_sort(x) }
  else v
  end
end

STEPS["saas.41"] = lambda do
  r = guarded do
    ActiveRecord::Base.transaction do
      a = Account.find(1)
      s = a.settings.deep_dup
      s["features"] ||= {}
      s["features"]["beta_board"] = true
      s["features"]["audit_export"] = "csv"
      s.delete("legacy_theme")
      a.update!(settings: deep_sort(s))
      nil
    end
  end
  next r if r.is_a?(Hash) && r[:error]
  { settings: deep_sort(Account.find(1).settings) }
end

def touch_sign_in
  User.where(id: 1).update_all(["last_sign_in_at = ?, sign_in_count = sign_in_count + 1", NOW])
end

STEPS["saas.42"] = lambda do
  guarded do
    touch_sign_in
    u = User.find(1)
    { sign_in_count: u.sign_in_count, last_sign_in_at: ts(u.last_sign_in_at), updated_at: ts(u.updated_at) }
  end
end

STEPS["saas.43"] = lambda do
  rs = concurrently(32) { touch_sign_in }
  bad = rs.find { |t, _| t == :err }
  next({ error: bad[1] }) if bad
  { sign_in_count: User.find(1).sign_in_count }
end

STEPS["saas.44"] = lambda do
  [[1, "2.25"], [3, "2.35"], [13, "9999.95"]].map do |id, text|
    guarded do
      issue = Issue.find(id)
      issue.update!(estimate_points: BigDecimal(text).round(1, half: :up))
      { issue_id: id, estimate_points: dec(Issue.find(id).estimate_points, 1) }
    rescue ActiveModel::RangeError, ActiveRecord::RangeError
      { issue_id: id, error: "out_of_range" }
    end.then { |h| h.key?(:error) && !h.key?(:issue_id) ? h.merge(issue_id: id) : h }
  end
end

STEPS["saas.45"] = lambda do
  cutoff = Time.utc(2024, 3, 10, 15, 30, 0)
  batches = deleted = 0
  loop do
    n = ActiveRecord::Base.transaction do
      ids = AuditEvent.where("created_at < ?", cutoff).order(:id).limit(1000).pluck(:id)
      next 0 if ids.empty?
      AuditEvent.where(id: ids).delete_all
    end
    break if n.zero?
    batches += 1
    deleted += n
  end
  { batches: batches, deleted: deleted }
end

STEPS["saas.46"] = lambda do
  d = Digest::SHA256.new
  rows = batches = sum = last = 0
  loop do
    b = Issue.where(account_id: 1).where("id > ?", last).order(:id).limit(500).to_a
    break if b.empty?
    batches += 1
    b.each do |i|
      title = i.title.start_with?("Concurrent ") ? "Concurrent #" : i.title # saas.28 titles depend on scheduling
      d << "#{i.id}\t#{i.number}\t#{title}\n"
      rows += 1
      sum += i.number
      last = i.id
    end
  end
  { rows: rows, batches: batches, sum_number: sum, sha256: d.hexdigest }
end

STEPS.sort_by { |k, _| k }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
