# Recruiting, ActiveRecord side (KPI 17, D1040). `ruby run.rb <db> [R01 ..]` prints one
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

class Job < ActiveRecord::Base
  has_many :applications
  has_many :candidates, through: :applications
end
class Candidate < ActiveRecord::Base
  has_many :applications
  has_and_belongs_to_many :skills, join_table: "candidates_skills"
end
class Application < ActiveRecord::Base
  belongs_to :candidate
  belongs_to :job, counter_cache: true
  has_many :interviews
end
class Skill < ActiveRecord::Base
  has_and_belongs_to_many :candidates, join_table: "candidates_skills"
end
class Interview < ActiveRecord::Base
  belongs_to :application
end

def ts(t) = t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
def rows(sql) = ActiveRecord::Base.connection.select_rows(sql)
def job_counts = Job.order(:id).pluck(:id, :applications_count)

STEPS = {}

STEPS["R01"] = lambda do
  cy = Candidate.find(3)
  cy.skills << Skill.find(2)
  cy.skills << Skill.find(4)
  cy.skills.delete(Skill.find(3))
  { cy: cy.skills.order(:name).pluck(:name),
    with_sql: Candidate.joins(:skills).where(skills: { name: "sql" }).order(:name).pluck(:name),
    per_skill: Skill.left_joins(:candidates).group(:name).order(:name).pluck(:name, Arel.sql("COUNT(candidates.id)")) }
end

STEPS["R02"] = lambda do
  a = Application.create!(candidate_id: 3, job_id: 3, status: "open", applied_at: NOW)
  after_create = job_counts
  Application.find(14).destroy
  after_delete = job_counts
  Job.where(id: 1).update_all(applications_count: 99)
  corrupt = job_counts
  Job.reset_counters(1, :applications)
  { new_id: a.id, create: after_create, delete: after_delete, corrupt: corrupt, reset: job_counts }
end

STEPS["R03"] = lambda do
  rows("SELECT job_id, candidate_id, rating, RANK() OVER (PARTITION BY job_id ORDER BY rating DESC) " \
       "FROM applications WHERE rating IS NOT NULL ORDER BY job_id, id")
    .map { |j, c, r, k| [j.to_i, c.to_i, r&.to_i, k.to_i] }
end

STEPS["R04"] = lambda do
  Application.where.not(rating: nil).group(:job_id).having("COUNT(*) >= 2").order(:job_id)
             .pluck(:job_id, Arel.sql("COUNT(*)"), Arel.sql("SUM(rating)"))
             .map { |j, n, s| { job: j, n: n, sum: s } }
end

STEPS["R05"] = lambda do
  ada = Candidate.find_by(email: "ada@x.io")
  made_ada = false
  if ada.nil?
    ada = Candidate.create!(name: "Ada Dup", email: "ada@x.io", stage: "applied", created_at: NOW, updated_at: NOW)
    made_ada = true
  end
  zed = Candidate.find_by(email: "zed@x.io")
  made_zed = false
  if zed.nil?
    zed = Candidate.create!(name: "Zed", email: "zed@x.io", stage: "applied", created_at: NOW, updated_at: NOW)
    made_zed = true
  end
  { ada: [ada.id, ada.name, made_ada], zed: [zed.id, zed.name, made_zed, zed.stage, ts(zed.created_at)], total: Candidate.count }
end

STEPS["R06"] = lambda do
  { job1: Job.find(1).candidates.order(:name).pluck(:name),
    hired_jobs: Job.joins(:candidates).where(candidates: { stage: "hired" }).distinct.order(:title).pluck(:title),
    applicants: Candidate.joins(:applications).distinct.count }
end

STEPS["R07"] = lambda do
  { desc: Candidate.order(Arel.sql("score DESC NULLS LAST, name")).pluck(:name),
    asc: Candidate.order(Arel.sql("score ASC NULLS FIRST, name")).pluck(:name) }
end

STEPS["R08"] = lambda do
  Candidate.upsert_all(
    [{ name: "Ada B", email: "ada@x.io", stage: "offer", score: 99, created_at: NOW, updated_at: NOW }],
    unique_by: :email, update_only: %i[name stage score updated_at], record_timestamps: false
  )
  Candidate.upsert_all(
    [{ name: "Ida", email: "ida@x.io", stage: "applied", score: nil, created_at: NOW, updated_at: NOW }],
    unique_by: :email, update_only: %i[name stage score updated_at], record_timestamps: false
  )
  Candidate.order(:id).map { |c| [c.id, c.name, c.stage, c.score, ts(c.created_at)] }
end

STEPS["R09"] = lambda do
  n = Candidate.where(stage: %w[applied screening interview])
               .where(id: Application.where("rating >= 9").select(:candidate_id))
               .update_all(stage: "offer", updated_at: NOW)
  { updated: n, rows: Candidate.order(:id).map { |c| [c.name, c.stage, ts(c.updated_at)] } }
end

STEPS["R10"] = lambda do
  totals = Interview.joins(:application).group("applications.candidate_id").order("applications.candidate_id")
                    .pluck("applications.candidate_id", Arel.sql("SUM(interviews.points)"), Arel.sql("COUNT(*)"))
  none = Candidate.where.not(id: Application.select(:candidate_id)).order(:name).pluck(:name)
  { totals: totals.map { |c, s, n| [c, s&.to_i, n] }, no_apps: none, any: Application.where(id: 1).exists? }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
