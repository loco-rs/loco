# Jobs, ActiveRecord side (PLAN 5A.3). `ruby run.rb <sqlite-path> [J01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: path)
ActiveRecord::Base.connection.execute("PRAGMA foreign_keys = ON")

NOW = Time.utc(2026, 3, 1, 12, 0, 0)
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers
ActiveRecord.default_timezone = :utc
travel_to NOW

def ts(t) = t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")

class JobQueue < ActiveRecord::Base
  self.table_name = "queues"
end
class Batch < ActiveRecord::Base; end
class Job < ActiveRecord::Base; end
class JobExecution < ActiveRecord::Base
  belongs_to :job
end
class Worker < ActiveRecord::Base; end
class RecurringTask < ActiveRecord::Base; end
class RecurringExecution < ActiveRecord::Base; end

STEPS = {}

# J08 stale_workers
STEPS["J08"] = lambda do
  Worker.where("last_heartbeat_at < ?", NOW - 300).order(:name).map do |w|
    { name: w.name, last_heartbeat_at: ts(w.last_heartbeat_at) }
  end
end

def qid(name) = JobQueue.find_by!(name: name).id

# J01 queue_overview
STEPS["J01"] = lambda do
  JobQueue.order(:name).map do |q|
    c = ->(st) { Job.where(queue_id: q.id, status: st).count }
    { queue: q.name, paused: q.paused, ready: c.("ready"), scheduled: c.("scheduled"),
      claimed: c.("claimed"), blocked: c.("blocked") }
  end
end

# J02 status_histogram
STEPS["J02"] = lambda do
  %w[blocked cancelled claimed discarded failed ready scheduled succeeded].filter_map do |st|
    n = Job.where(status: st).count
    { status: st, count: n } if n > 0
  end
end

# J03 peek_next
STEPS["J03"] = lambda do
  Job.where(queue_id: qid("default"), status: "ready").where("run_at <= ?", NOW)
     .order(:priority, :run_at, :id).limit(20).map do |j|
    { id: j.id, job_class: j.job_class, priority: j.priority, run_at: ts(j.run_at) }
  end
end

# J04 queue_latency
STEPS["J04"] = lambda do
  JobQueue.where(paused: false).order(:name).filter_map do |q|
    j = Job.where(queue_id: q.id, status: "ready").where("run_at <= ?", NOW).order(:run_at).first
    { queue: q.name, latency_seconds: (NOW - j.run_at).to_i } if j
  end
end

# J05 failed_page
STEPS["J05"] = lambda do
  scope = Job.where(status: "failed")
  rows = scope.order(finished_at: :desc, id: :desc).limit(25).offset(50).map do |j|
    { id: j.id, job_class: j.job_class, attempts: j.attempts,
      finished_at: j.finished_at && ts(j.finished_at), error_head: j.last_error&.slice(0, 200) }
  end
  { total: scope.count, rows: rows }
end

# J06 job_detail
STEPS["J06"] = lambda do
  q = JobQueue.find_by!(name: "mailers")
  j = Job.find_by!(queue_id: q.id, idempotency_key: "anchor:retried-3")
  ex = JobExecution.where(job_id: j.id).order(:attempt).map do |e|
    { attempt: e.attempt, worker_name: e.worker_name, outcome: e.outcome,
      error_class: e.error_class, duration_ms: e.duration_ms }
  end
  { id: j.id, queue: q.name, job_class: j.job_class, status: j.status, attempts: j.attempts,
    result: j.result, executions: ex }
end

# J07 batch_progress_literal_prefix
STEPS["J07"] = lambda do
  Batch.where("substr(label, 1, 8) = ?", "nightly_").order(:label, :id).map do |b|
    { label: b.label, total_jobs: b.total_jobs, pending_jobs: b.pending_jobs,
      failed_jobs: b.failed_jobs, finished_at: b.finished_at && ts(b.finished_at) }
  end
end

# J08 order kept above

# J09 jobs_for_tenant
STEPS["J09"] = lambda do
  ids = Job.where(queue_id: qid("webhooks"), status: %w[ready scheduled]).order(:id)
           .select { |j| j.args.is_a?(Hash) && j.args["tenant_id"].is_a?(Numeric) && j.args["tenant_id"] == 42 }
           .map(&:id)
  { count: ids.size, ids: ids }
end

# J10 class_failure_counts
STEPS["J10"] = lambda do
  Job.where(status: "failed").where("substr(job_class, 1, 9) = ?", "Billing::")
     .group(:job_class).order(:job_class).count.map { |c, n| { job_class: c, count: n } }
end

# J12 chain_walk
STEPS["J12"] = lambda do
  keys = []
  cur = Job.find_by(idempotency_key: "anchor:chain-50")
  while cur
    keys << cur.idempotency_key
    cur = cur.parent_job_id && Job.find_by(id: cur.parent_job_id)
  end
  keys.reverse
end

# J13 worker_load
STEPS["J13"] = lambda do
  Worker.order(:name).map { |w| { name: w.name, claimed: Job.where(status: "claimed", locked_by: w.name).count } }
end

# J15 recurring_due_at_tick
STEPS["J15"] = lambda do
  RecurringTask.where(enabled: true).order(:key).filter_map do |t|
    t.key unless RecurringExecution.where(recurring_task_id: t.id, scheduled_at: NOW).exists?
  end
end

# J16 orphan_locks
STEPS["J16"] = lambda do
  names = Worker.pluck(:name)
  Job.where(status: "claimed").order(:id).reject { |j| j.locked_by && names.include?(j.locked_by) }.map(&:id)
end

# J11 ids_in_lists
STEPS["J11"] = lambda do
  anchor = Job.find_by!(idempotency_key: "anchor:ready-1")
  many = Job.where(id: (1..70_000).map { |k| k * 3 }).pluck(:id)
  { empty: Job.where(id: []).order(:id).pluck(:id),
    one: Job.where(id: [anchor.id]).order(:id).pluck(:id),
    many_count: many.size, many_sum: many.sum }
end

# J14 execution_stats_24h
STEPS["J14"] = lambda do
  JobExecution.joins(:job).where(jobs: { queue_id: qid("default") })
              .where("job_executions.finished_at >= ? AND job_executions.finished_at < ?", NOW - 86_400, NOW)
              .group("jobs.job_class").order("jobs.job_class")
              .pluck(Arel.sql("jobs.job_class"), Arel.sql("COUNT(*)"),
                     Arel.sql("SUM(CASE WHEN job_executions.outcome IN ('error','timeout') THEN 1 ELSE 0 END)"),
                     Arel.sql("SUM(job_executions.duration_ms)")).map do |c, runs, errs, tot|
    { job_class: c, runs: runs, errors: errs, avg_ms: tot.to_i / runs }
  end
end

def enqueue(queue, klass, args, run_at, status, key = nil)
  Job.create!(queue_id: qid(queue), job_class: klass, args: args, run_at: run_at, status: status, idempotency_key: key)
end

# J17 enqueue
STEPS["J17"] = lambda do
  j = enqueue("default", "Mailer::WelcomeJob", { "user_id" => 7 }, NOW, "ready")
  { job: { id: j.id, status: j.status, attempts: j.attempts, max_attempts: j.max_attempts,
           lock_version: j.lock_version, created_at: ts(j.created_at) },
    ready_in_default: Job.where(queue_id: qid("default"), status: "ready").count }
end

# J18 enqueue_idempotent
STEPS["J18"] = lambda do
  %w[anchor:ready-1 fresh-key-1].map do |key|
    j = Job.find_by(queue_id: qid("default"), idempotency_key: key)
    created = j.nil?
    j ||= enqueue("default", "Mailer::WelcomeJob", {}, NOW, "ready", key)
    { key: key, created: created, status: j.status }
  end
end

# J19 enqueue_scheduled
STEPS["J19"] = lambda do
  j = enqueue("reports", "Reports::DailyJob", {}, NOW + 3600, "scheduled")
  { status: j.status, run_at: ts(j.run_at) }
end

# J20 bulk_enqueue_batch
STEPS["J20"] = lambda do
  q = qid("imports")
  ActiveRecord::Base.transaction do
    b = Batch.create!(label: "bulk-import-1", total_jobs: 5000, pending_jobs: 5000, failed_jobs: 0)
    rows = (1..5000).map do |i|
      { queue_id: q, job_class: "Imports::RowJob", args: { "row" => i }, priority: i % 3,
        status: "ready", run_at: NOW, batch_id: b.id, created_at: NOW, updated_at: NOW }
    end
    rows.each_slice(1000) { |s| Job.insert_all!(s) }
  end
  b = Batch.find_by!(label: "bulk-import-1")
  { total_jobs: b.total_jobs, pending_jobs: b.pending_jobs,
    by_priority: Job.where(batch_id: b.id).group(:priority).order(:priority).count
                    .map { |p, c| { priority: p, count: c } } }
end

# J21 bulk_enqueue_skip_duplicates
STEPS["J21"] = lambda do
  q = qid("imports")
  rows = (51..250).map do |k|
    { queue_id: q, job_class: "Imports::RowJob", args: { "n" => k }, priority: 0, status: "ready",
      run_at: NOW, idempotency_key: "dup:#{k}", created_at: NOW, updated_at: NOW }
  end
  inserted = Job.insert_all(rows, unique_by: :ux_jobs_idem).length
  { inserted: inserted, skipped: 200 - inserted,
    total_dup: Job.where(queue_id: q).where("idempotency_key LIKE 'dup:%'").count }
end

# J22 promote_scheduled
STEPS["J22"] = lambda do
  { promoted: Job.where(status: "scheduled").where("run_at <= ?", NOW).update_all(status: "ready", updated_at: NOW) }
end

# J23 unblock_children
STEPS["J23"] = lambda do
  scope = Job.where(status: "blocked").where(parent_job_id: Job.where(status: "succeeded").select(:id))
  keys = scope.pluck(:idempotency_key).compact.select { |k| k.start_with?("anchor:") }.sort
  { count: scope.update_all(status: "ready", run_at: NOW, updated_at: NOW), anchor_keys: keys }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
