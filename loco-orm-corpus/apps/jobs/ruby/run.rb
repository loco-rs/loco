# Jobs, ActiveRecord side (PLAN 5A.3). `ruby run.rb <sqlite-path> [J01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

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

# ---- worker-side transitions (J24-J37) ----------------------------------------------------
def claim(worker, queues, limit)
  qs = queues.map { |n| JobQueue.find_by!(name: n) }.reject(&:paused)
  cands = Job.where(queue_id: qs.map(&:id), status: "ready").where("run_at <= ?", NOW)
             .order(:priority, :run_at, :id).limit(qs.any?(&:max_concurrency) ? 1000 : limit).to_a
  out = []
  cands.each do |j|
    break if out.length >= limit
    q = qs.find { |x| x.id == j.queue_id }
    next if q.max_concurrency && Job.where(queue_id: j.queue_id, status: "claimed").count >= q.max_concurrency
    attempt = j.attempts + 1
    begin
      j.update!(status: "claimed", locked_by: worker, locked_at: NOW, attempts: attempt)
    rescue ActiveRecord::StaleObjectError
      next # another worker claimed it first (READ COMMITTED on PG; SQLite serialises writers)
    end
    JobExecution.create!(job_id: j.id, attempt: attempt, worker_name: worker, started_at: NOW, outcome: "running")
    out << [j, q.name]
  end
  out
end

def terminal(batch_id, status)
  return unless batch_id
  b = Batch.find(batch_id)
  pending = b.pending_jobs - 1
  failed = b.failed_jobs + (%w[failed discarded].include?(status) ? 1 : 0)
  b.update!(pending_jobs: pending, failed_jobs: failed, finished_at: pending == 0 ? NOW : b.finished_at)
  enqueue("default", b.on_finish_class, { "batch_id" => b.id }, NOW, "ready") if pending == 0 && b.on_finish_class
end

def end_execution(job, outcome, err = nil)
  ex = JobExecution.find_by!(job_id: job.id, outcome: "running")
  ex.update!(outcome: outcome, finished_at: NOW, duration_ms: ((NOW - ex.started_at) * 1000).to_i,
             error_class: err&.first, error_message: err&.last)
end

def find_job(key) = Job.find_by!(idempotency_key: key)

def complete(key)
  j = find_job(key)
  end_execution(j, "ok")
  j.update!(status: "succeeded", result: { "ok" => true }, finished_at: NOW, locked_by: nil, locked_at: nil)
  terminal(j.batch_id, "succeeded")
  j
end

def fail_job(key, klass, msg)
  j = find_job(key)
  end_execution(j, "error", [klass, msg])
  exhausted = j.attempts >= j.max_attempts
  attrs = { locked_by: nil, locked_at: nil, last_error: "#{klass}: #{msg}" }
  if exhausted
    j.update!(attrs.merge(status: "failed", finished_at: NOW))
    terminal(j.batch_id, "failed")
  else
    j.update!(attrs.merge(status: "scheduled", run_at: NOW + (j.attempts**4 + 15)))
  end
  j
end

STEPS["J24"] = lambda do
  j, q = Job.transaction { claim("w-live-1", %w[critical default], 1) }.first
  { id: j.id, queue: q, attempts: j.attempts, execution_attempt: j.attempts }
end

STEPS["J25"] = lambda do
  Job.transaction { claim("w-live-2", %w[default], 10) }.map { |j, _| j.id }
end

STEPS["J26"] = lambda do
  j = Job.transaction { complete("anchor:claimed-live") }
  b = Batch.find(j.batch_id)
  fin = Job.where(job_class: "Imports::FinalizeJob").to_a.count { |f| f.args["batch_id"] == b.id }
  { status: j.status, result: j.result,
    batch: { pending_jobs: b.pending_jobs, failed_jobs: b.failed_jobs, finished_at: b.finished_at && ts(b.finished_at) },
    finalize_jobs: fin }
end

STEPS["J27"] = lambda do
  j = Job.transaction { fail_job("anchor:claimed-retry", "Net::ReadTimeout", "timed out after 30s") }
  { status: j.status, run_at: ts(j.run_at), attempts: j.attempts, last_error: j.last_error }
end

STEPS["J28"] = lambda do
  j = Job.transaction { fail_job("anchor:claimed-last", "RuntimeError", "boom") }
  { status: j.status, finished_at: j.finished_at && ts(j.finished_at), attempts: j.attempts }
end

STEPS["J29"] = lambda do
  n = Job.where(queue_id: qid("webhooks"), status: "failed").where("finished_at < ?", NOW - 30 * 86_400)
         .update_all(status: "discarded", updated_at: NOW)
  { discarded: n }
end

STEPS["J30"] = lambda do
  j = find_job("anchor:failed-1")
  j.update!(status: "ready", run_at: NOW, finished_at: nil, max_attempts: j.attempts + 1)
  { status: j.status, attempts: j.attempts, max_attempts: j.max_attempts, last_error: j.last_error,
    lock_version: j.lock_version }
end

STEPS["J31"] = lambda do
  [["anchor:ready-1", 0], ["anchor:ready-2", 2]].map do |key, expect|
    j = find_job(key)
    stale = Job.instantiate(j.attributes.merge("lock_version" => expect))
    begin
      stale.update!(status: "cancelled", finished_at: NOW)
      { key: key, outcome: "cancelled" }
    rescue ActiveRecord::StaleObjectError
      { key: key, outcome: { error: "stale" } }
    end
  end
end

STEPS["J32"] = lambda do
  released = failed = 0
  names = []
  Worker.where("last_heartbeat_at < ?", NOW - 300).order(:name).each do |w|
    Job.transaction do
      Job.where(locked_by: w.name, status: "claimed").order(:id).each do |j|
        end_execution(j, "timeout")
        if j.attempts >= j.max_attempts
          j.update!(locked_by: nil, locked_at: nil, status: "failed", finished_at: NOW)
          terminal(j.batch_id, "failed")
          failed += 1
        else
          j.update!(locked_by: nil, locked_at: nil, status: "ready", run_at: NOW)
          released += 1
        end
      end
      w.destroy!
    end
    names << w.name
  end
  { released: released, failed: failed, workers_deleted: names }
end

STEPS["J33"] = lambda do
  cutoff = NOW - 90 * 86_400
  deleted = chunks = 0
  loop do
    n = Job.transaction do
      ids = Job.where(status: "succeeded", batch_id: nil).where("finished_at < ?", cutoff).order(:id).limit(1000).pluck(:id)
      ids.empty? ? 0 : Job.where(id: ids).delete_all
    end
    break if n == 0
    deleted += n
    chunks += 1
  end
  { deleted: deleted, chunks: chunks, remaining_succeeded: Job.where(status: "succeeded").count }
end

STEPS["J34"] = lambda do
  q = JobQueue.find_by!(name: "low")
  q.update!(paused: true)
  got = Job.transaction { claim("w-live-2", %w[low], 1) }
  { paused: q.paused, claimed: got.first&.first&.id }
end

STEPS["J35"] = lambda do
  %w[hourly-sync pulse-5m].map do |key|
    Job.transaction do
      t = RecurringTask.find_by!(key: key)
      ex = RecurringExecution.create!(recurring_task_id: t.id, scheduled_at: NOW, job_id: nil)
      j = Job.create!(queue_id: t.queue_id, job_class: t.job_class, args: t.args, priority: 0, status: "ready",
                      run_at: NOW, attempts: 0, max_attempts: 25, idempotency_key: nil)
      ex.update!(job_id: j.id)
      t.update!(last_enqueued_at: NOW)
      { key: key, job_class: t.job_class, queue: JobQueue.find(t.queue_id).name, run_at: ts(j.run_at) }
    end
  end
end

STEPS["J36"] = lambda do
  %w[reports unused].map do |name|
    q = JobQueue.find_by!(name: name)
    begin
      q.destroy!
      { queue: name, outcome: "deleted" }
    rescue ActiveRecord::InvalidForeignKey
      { queue: name, outcome: { error: "foreign_key_violation" } }
    end
  end
end

STEPS["J37"] = lambda do
  # Own anchors: J25/J26 complete the seeded anchor:claimed-* jobs, so claim three fresh ones here.
  keys = ["j37:dead-1", "j37:live", "j37:dead-2"]
  batch = Batch.create!(label: "j37-batch", total_jobs: 3, pending_jobs: 3, failed_jobs: 0)
  keys.each do |key|
    j = Job.create!(queue_id: qid("default"), job_class: "Seed::ClaimedJob", args: {}, priority: 0, status: "claimed",
                    run_at: NOW, attempts: 1, max_attempts: 25, locked_by: "w-j37", locked_at: NOW,
                    idempotency_key: key, batch_id: batch.id)
    JobExecution.create!(job_id: j.id, attempt: 1, worker_name: "w-j37", started_at: NOW, outcome: "running")
  end
  outcomes = Job.transaction do
    keys.map do |key|
      begin
        Job.transaction(requires_new: true) do
          j = complete(key)
          if key == "j37:live"
            JobExecution.create!(job_id: j.id, attempt: j.attempts, worker_name: "dup", started_at: NOW, outcome: "ok")
          end
        end
        "completed"
      rescue ActiveRecord::RecordNotUnique
        { error: "unique_violation" }
      end
    end
  end
  keys.zip(outcomes).map { |k, o| { key: k, outcome: o, status: find_job(k).status } }
end

# ---- concurrency (J38-J43): SQLite writers serialize on BEGIN IMMEDIATE + busy timeout ------
def in_threads(n)
  Array.new(n) { |i| Thread.new { ActiveRecord::Base.connection_pool.with_connection { yield i } } }.map(&:value)
end

def drain(tasks, per_tx)
  qname = "drain-#{tasks}"
  q = JobQueue.create!(name: qname, paused: false, max_concurrency: nil)
  rows = (1..2000).map do |i|
    { queue_id: q.id, job_class: "Drain::Job", args: { "n" => i }, priority: 0, status: "ready", run_at: NOW,
      attempts: 0, max_attempts: 25, created_at: NOW, updated_at: NOW }
  end
  rows.each_slice(1000) { |sl| Job.insert_all!(sl) }
  in_threads(tasks) do
    loop do
      n = Job.transaction do
        got = claim("w-drain", [qname], per_tx)
        got.each do |j, _|
          end_execution(j, "ok")
          j.update!(status: "succeeded", finished_at: NOW, locked_by: nil, locked_at: nil)
        end
        got.length
      end
      break if n == 0
    end
  end
  ids = Job.where(queue_id: q.id).pluck(:id)
  per = JobExecution.where(job_id: ids).group(:job_id).count
  { succeeded: Job.where(queue_id: q.id, status: "succeeded").count, executions: per.values.sum,
    max_executions_per_job: per.values.max || 0, still_ready: Job.where(queue_id: q.id, status: "ready").count }
end

STEPS["J38"] = -> { drain(8, 1) }
STEPS["J39"] = -> { drain(32, 5) }

STEPS["J40"] = lambda do
  in_threads(8) { Job.transaction { claim("w-race", %w[critical], 1).length } }
  q = qid("critical")
  { claimed: Job.where(queue_id: q, status: "claimed").count, ready: Job.where(queue_id: q, status: "ready").count }
end

STEPS["J41"] = lambda do
  tick = NOW + 3600
  outcomes = in_threads(2) do
    begin
      Job.transaction do
        t = RecurringTask.find_by!(key: "hourly-sync")
        next "duplicate" if RecurringExecution.where(recurring_task_id: t.id, scheduled_at: tick).exists?
        ex = RecurringExecution.create!(recurring_task_id: t.id, scheduled_at: tick, job_id: nil)
        j = enqueue("default", t.job_class, t.args, tick, "ready")
        ex.update!(job_id: j.id)
        "created"
      end
    rescue ActiveRecord::RecordNotUnique
      "duplicate"
    end
  end.sort
  { outcomes: outcomes, executions: RecurringExecution.where(scheduled_at: tick).count,
    jobs: Job.where(job_class: "SyncJob", run_at: tick).count }
end

STEPS["J42"] = lambda do
  outcomes = in_threads(8) do
    begin
      Job.transaction do
        next "existing" if Job.where(idempotency_key: "race:1").exists?
        enqueue("default", "Race::Job", {}, NOW, "ready", "race:1")
        "created"
      end
    rescue ActiveRecord::RecordNotUnique
      "existing"
    end
  end.sort
  { outcomes: outcomes, rows: Job.where(idempotency_key: "race:1").count }
end

STEPS["J43"] = lambda do
  Job.transaction do
    j = find_job("anchor:ready-1")
    attempt = j.attempts + 1
    j.update!(status: "claimed", locked_by: "w-crash", locked_at: NOW, attempts: attempt)
    JobExecution.create!(job_id: j.id, attempt: attempt, worker_name: "w-crash", started_at: NOW, outcome: "running")
    raise ActiveRecord::Rollback
  end
  j = find_job("anchor:ready-1")
  { status: j.status, attempts: j.attempts, executions: JobExecution.where(job_id: j.id).count,
    pool_ok: JobQueue.where(name: "default").exists? }
end

STEPS["J44"] = lambda do
  next { n_a: "sqlite" } unless DIALECT == :postgres
  locked = Queue.new
  done = Queue.new
  a = Thread.new do
    ActiveRecord::Base.connection_pool.with_connection do
      Job.transaction do
        Job.lock.find_by!(idempotency_key: "anchor:ready-1")
        locked << true
        done.pop
        raise ActiveRecord::Rollback
      end
    end
  end
  locked.pop
  b_update = begin
    Job.transaction do
      Job.connection.execute("SET LOCAL lock_timeout = '200ms'")
      find_job("anchor:ready-1").update!(priority: 5)
    end
    { error: nil }
  rescue ActiveRecord::LockWaitTimeout
    { error: "lock_timeout" }
  end
  anchor = find_job("anchor:ready-1")
  other = Job.transaction do
    q = JobQueue.find_by!(name: "default")
    j = Job.where(queue_id: q.id, status: "ready").where("run_at <= ?", NOW)
           .order(:priority, :run_at, :id).limit(1).lock("FOR UPDATE SKIP LOCKED").first
    attempt = j.attempts + 1
    j.update!(status: "claimed", locked_by: "w-skip", locked_at: NOW, attempts: attempt)
    JobExecution.create!(job_id: j.id, attempt: attempt, worker_name: "w-skip", started_at: NOW, outcome: "running")
    j.id != anchor.id
  end
  done << true
  a.join
  { b_update: b_update, b_skip_claimed_other: other }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
