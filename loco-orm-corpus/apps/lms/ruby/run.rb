# LMS, ActiveRecord side (KPI16). `ruby run.rb <sqlite-path|pg-url> [L01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require_relative "../../stats"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

class User < ActiveRecord::Base; end
class Course < ActiveRecord::Base; end
class CourseModule < ActiveRecord::Base
  self.table_name = "modules"
end
class Enrollment < ActiveRecord::Base; end
class ModuleProgress < ActiveRecord::Base
  self.table_name = "module_progress"
  self.primary_key = %i[enrollment_id module_id]
end
class QuizAttempt < ActiveRecord::Base; end
class Certificate < ActiveRecord::Base; end

def ts(t)
  t&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  else raise e
  end
end

def doc_in(h)
  h # AR serialises the Hash itself in insertion order; the Loco step writes the same key order (D1363: Json<Value> keeps order, D1036)
end

def doc_out(v)
  v.is_a?(String) ? JSON.parse(v) : v
end

PK = %i[enrollment_id module_id].freeze

def progress_of(enrollment)
  ModuleProgress.where(enrollment_id: enrollment).order(:module_id).pluck(:module_id, :points, :attempts)
end

def prow(e, m, points, attempts)
  { enrollment_id: e, module_id: m, points: points, attempts: attempts, touched_at: NOW }
end

def slugs(ids)
  Course.where(id: ids).order(:id).pluck(:slug)
end

STEPS = {}

STEPS["L01"] = lambda do
  courses = Course.order(:id).to_a
  agg = CourseModule.group(:course_id).order(:course_id)
                    .pluck(:course_id, Arel.sql("count(*)"), Arel.sql("sum(max_points)"))
                    .to_h { |c, n, p| [c, [n, p]] }
  courses.map do |c|
    n, pts = agg[c.id] || [0, 0]
    pre = courses.find { |x| x.id == c.prerequisite_id }
    { slug: c.slug, level: c.level, prerequisite: pre&.slug, modules: n, points: pts }
  end
end

STEPS["L02"] = lambda do
  make = lambda do |user|
    Enrollment.create!(user_id: user, course_id: 1, status: "active", enrolled_at: NOW)
  end
  first = begin
    e = make.call(6)
    { id: e.id, status: e.status }
  rescue ActiveRecord::ActiveRecordError => e
    { error: label(e) }
  end
  dup = begin
    make.call(6)
    "created"
  rescue ActiveRecord::ActiveRecordError => e
    { error: label(e) }
  end
  ghost = begin
    make.call(99)
    "created"
  rescue ActiveRecord::ActiveRecordError => e
    { error: label(e) }
  end
  [first, dup, ghost]
end

STEPS["L03"] = lambda do
  [[2, 3, 40, 1], [2, 3, 70, 2], [2, 1, 45, 3]].each do |e, m, p, a|
    ModuleProgress.upsert(prow(e, m, p, a), unique_by: PK)
  end
  progress_of(2)
end

STEPS["L04"] = lambda do
  [[5, 1, 35, 1], [5, 1, 35, 4], [5, 3, 10, 1]].each do |e, m, p, a|
    ModuleProgress.upsert(prow(e, m, p, a), unique_by: PK,
                          on_duplicate: Arel.sql("attempts = module_progress.attempts + excluded.attempts"))
  end
  progress_of(5)
end

STEPS["L05"] = lambda do
  [[1, 1, 5, 9], [4, 3, 60, 1]].each do |e, m, p, a|
    ModuleProgress.insert_all([prow(e, m, p, a)], unique_by: PK)
  end
  [progress_of(1), progress_of(4)]
end

def grade(doc)
  { "q1" => "b", "q2" => "c", "q3" => "a" }.count { |q, a| doc[q] == a }
end

STEPS["L06"] = lambda do
  [
    [5, 1, { "q1" => "b", "q2" => "z", "q3" => "a" }],
    [5, 1, { "q1" => "b", "q2" => "c", "q3" => "a", "meta" => { "secs" => 61, "flags" => [true, nil] } }],
    [5, 2, { "q1" => "x" }],
  ].each do |e, m, doc|
    QuizAttempt.create!(enrollment_id: e, module_id: m, answers: doc_in(doc), score: grade(doc), submitted_at: NOW)
  end
  best = QuizAttempt.group(:enrollment_id, :module_id).order(:enrollment_id, :module_id)
                    .pluck(:enrollment_id, :module_id, Arel.sql("count(*)"), Arel.sql("max(score)"))
  {
    attempts: QuizAttempt.order(:id).map { |a| [a.id, a.enrollment_id, a.module_id, doc_out(a.answers), a.score] },
    best: best,
  }
end

STEPS["L07"] = lambda do
  by_total = "over (order by sum(points) desc)"
  ModuleProgress.where(enrollment_id: Enrollment.where(course_id: 1).select(:id))
                .group(:enrollment_id)
                .order(Arel.sql("sum(points) desc"), :enrollment_id)
                .pluck(:enrollment_id, Arel.sql("sum(points)"), Arel.sql("rank() #{by_total}"),
                       Arel.sql("dense_rank() #{by_total}"))
                .map { |e, t, r, d| { enrollment: e, total: t, rank: r, dense_rank: d } }
end

STEPS["L08"] = lambda do
  ModuleProgress.where(module_id: [1, 2, 3])
                .order(:module_id, points: :desc, enrollment_id: :asc)
                .pluck(:module_id, :enrollment_id, :points,
                       Arel.sql("row_number() over (partition by module_id order by points desc, enrollment_id)"))
                .select { |r| r[3] <= 2 }
end

def complete(enrollment)
  Enrollment.transaction do
    e = Enrollment.find(enrollment)
    next { result: "already" } if e.status == "completed"

    modules = CourseModule.where(course_id: e.course_id).order(:id).to_a
    done = ModuleProgress.where(enrollment_id: e.id).pluck(:module_id, :points)
    missing = modules.reject { |m| done.any? { |d| d[0] == m.id && d[1] * 100 >= m.max_points * 60 } }.map(&:id)
    next { result: "incomplete", missing: missing } unless missing.empty?

    e.update!(status: "completed", completed_at: NOW)
    code = "CERT-#{e.course_id}-#{e.user_id}"
    Certificate.create!(enrollment_id: e.id, code: code, issued_at: NOW)
    { result: "completed", code: code }
  end
end

STEPS["L09"] = lambda do
  results = [10, 2, 10, 1].map { |e| complete(e) }
  { results: results, certificates: Certificate.order(:id).pluck(:enrollment_id, :code) }
end

STEPS["L10"] = lambda do
  err = begin
    Enrollment.transaction do
      Enrollment.find(5).update!(status: "completed", completed_at: NOW)
      Certificate.create!(enrollment_id: 5, code: "CERT-1-1", issued_at: NOW)
    end
    nil
  rescue ActiveRecord::ActiveRecordError => e
    label(e)
  end
  e = Enrollment.find(5)
  { error: err, status: e.status, completed_at: ts(e.completed_at), certificates: Certificate.count }
end

def chain(start, upward, distinct)
  join = upward ? "l.prerequisite_id = c.id" : "c.prerequisite_id = l.id"
  set = distinct ? "UNION" : "UNION ALL"
  Course.connection.select_values(<<~SQL).map(&:to_i)
    WITH RECURSIVE l(id, prerequisite_id) AS (
      SELECT id, prerequisite_id FROM courses WHERE id = #{start}
      #{set}
      SELECT c.id, c.prerequisite_id FROM l JOIN courses c ON #{join}
    ) SELECT id FROM courses WHERE id IN (SELECT id FROM l) ORDER BY id
  SQL
end

STEPS["L11"] = lambda do
  { ancestors_of_systems: slugs(chain(4, true, false)), descendants_of_intro: slugs(chain(1, false, false)) }
end

STEPS["L12"] = lambda do
  required = chain(4, true, false)
  [1, 3, 5].map do |user|
    done = Enrollment.where(user_id: user, status: "completed").pluck(:course_id)
    { user: user, missing: slugs(required.reject { |c| c == 4 || done.include?(c) }) }
  end
end

STEPS["L13"] = lambda do
  Course.find(1).update!(prerequisite_id: 3)
  chain(1, true, true)
end

STEPS["L14"] = lambda do
  Enrollment.group(:course_id).order(:course_id)
            .pluck(:course_id, Arel.sql("count(*)"),
                   Arel.sql("count(*) filter (where status = 'completed')"),
                   Arel.sql("count(*) filter (where status = 'active')"))
            .map { |c, n, d, a| { course: c, enrollments: n, completed: d, active: a } }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
