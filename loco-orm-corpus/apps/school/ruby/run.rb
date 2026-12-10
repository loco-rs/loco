# School, ActiveRecord side. `ruby run.rb <sqlite-path|pg-url> [L01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "bigdecimal"

NOW = 1_772_809_200

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, pool: 40, timeout_ms: 5000)

module FrozenNow
  def current_time_from_proper_timezone
    Time.at(NOW).utc
  end
end
ActiveRecord::Base.singleton_class.prepend(FrozenNow)

module AlwaysFraction
  def quoted_date(value)
    out = super
    value.respond_to?(:usec) && out !~ /\.\d+\z/ ? "#{out}.000000" : out
  end
end
ActiveRecord::ConnectionAdapters::SQLite3Adapter.prepend(AlwaysFraction) if DIALECT == :sqlite

class Student < ActiveRecord::Base; end
class Course < ActiveRecord::Base; end
class Prerequisite < ActiveRecord::Base; end
class Enrollment < ActiveRecord::Base; end

STEPS = {}

def busy?(e)
  (defined?(SQLite3::BusyException) && e.is_a?(SQLite3::BusyException)) ||
    e.is_a?(ActiveRecord::LockWaitTimeout) || (e.cause && busy?(e.cause))
end

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::NotNullViolation then "not_null_violation"
  when ActiveRecord::CheckViolation then "check_violation"
  when ActiveRecord::RecordNotFound then "not_found"
  when ActiveRecord::Deadlocked then "deadlock"
  when ActiveRecord::SerializationFailure then "serialization_failure"
  else
    if busy?(e) then "busy"
    elsif e.message =~ /CHECK constraint/ then "check_violation"
    else raise e
    end
  end
end

# nil on success, the label on a database error
def attempt
  ActiveRecord::Base.transaction { yield }
  nil
rescue ActiveRecord::ActiveRecordError, SQLite3::Exception => e
  label(e)
end

# the block's value, or the label
def value_or_label
  ActiveRecord::Base.transaction { yield }
rescue ActiveRecord::ActiveRecordError, SQLite3::Exception => e
  label(e)
end

def stu(name) = Student.find_by!(name: name).id
def crs(code) = Course.find_by!(code: code).id
def codes = Course.pluck(:id, :code).to_h
def grade(d) = format("%.2f", d)

class Gate
  def initialize(n)
    @n = n
    @c = 0
    @m = Mutex.new
    @cv = ConditionVariable.new
  end

  def wait
    @m.synchronize do
      @c += 1
      if @c >= @n
        @cv.broadcast
      else
        @cv.wait(@m) while @c < @n
      end
    end
  end
end

RETRYABLE = %w[busy deadlock serialization_failure lock_timeout].freeze

def enroll(sid, cid, term)
  ActiveRecord::Base.transaction do
    course = Course.lock.find(cid)
    reqs = Prerequisite.joins("JOIN courses c ON c.id = prerequisites.required_id").where(course_id: cid)
                       .order("c.code").pluck("prerequisites.required_id", "c.code", "prerequisites.min_grade")
    missing = reqs.reject do |rid, _code, min|
      Enrollment.where(student_id: sid, course_id: rid, status: "completed").where("grade >= ?", min).exists?
    end.map { |_, code, _| code }
    next "missing:#{missing.join(',')}" unless missing.empty?

    taken = Enrollment.where(course_id: cid, term: term, status: "enrolled").count
    status = taken < course.capacity ? "enrolled" : "waitlisted"
    Enrollment.create!(student_id: sid, course_id: cid, term: term, status: status)
    status
  end
end

STEPS["L01"] = lambda do
  [%w[Fay MATH101], %w[Fay MATH201], %w[Ana CS301], %w[Cy CS301], %w[Ben CS201], %w[Dee ART100]].map do |s, c|
    r = begin
      enroll(stu(s), crs(c), "2026S")
    rescue ActiveRecord::ActiveRecordError, SQLite3::Exception => e
      "error:#{label(e)}"
    end
    [s, c, r]
  end
end

STEPS["L02"] = lambda do
  lab = crs("LAB1")
  gate = Gate.new(12)
  outs = (0...12).map do |n|
    Thread.new do
      ActiveRecord::Base.connection_pool.with_connection do
        gate.wait
        tries = 0
        begin
          enroll(100 + n, lab, "2026S")
        rescue StandardError => e
          lb = (label(e) rescue "error")
          if RETRYABLE.include?(lb) && tries < 8
            tries += 1
            retry
          end
          "error"
        end
      end
    end
  end.map(&:value)
  out = { enrolled: outs.count("enrolled"), waitlisted: outs.count("waitlisted"), errors: outs.count("error"),
          seats_taken: Enrollment.where(course_id: lab, status: "enrolled").count }
  Enrollment.where(course_id: lab).delete_all
  out
end

def drop_and_promote(name, code)
  sid = stu(name)
  cid = crs(code)
  ActiveRecord::Base.transaction do
    e = Enrollment.where(student_id: sid, course_id: cid, term: "2026S", status: "enrolled").first
    next "not_enrolled" unless e

    e.update!(status: "dropped")
    w = Enrollment.where(course_id: cid, term: "2026S", status: "waitlisted").order(:id).first
    if w
      w.update!(status: "enrolled")
      "promoted:#{w.student_id}"
    else
      "no_waitlist"
    end
  end
end

STEPS["L03"] = lambda do
  actions = [%w[Dee ART100], %w[Fay ART100], %w[Dee ART100]].map do |n, c|
    r = begin
      drop_and_promote(n, c)
    rescue ActiveRecord::ActiveRecordError, SQLite3::Exception => e
      "error:#{label(e)}"
    end
    [n, c, r]
  end
  names = Student.pluck(:id, :name).to_h
  state = Enrollment.where(course_id: crs("ART100"), term: "2026S").map { |e| [names[e.student_id], e.status] }.sort
  { actions: actions, state: state }
end

def required_of(code)
  seen = []
  frontier = Prerequisite.where(course_id: crs(code)).pluck(:required_id)
  until frontier.empty?
    frontier -= seen
    seen |= frontier
    frontier = Prerequisite.where(course_id: frontier).pluck(:required_id)
  end
  n = codes
  seen.map { |i| n[i] }.sort
end

STEPS["L04"] = lambda do
  { CS401: required_of("CS401"), CS201: required_of("CS201"), MATH101: required_of("MATH101"), G0005: required_of("G0005") }
end

STEPS["L05"] = lambda do
  Prerequisite.joins("JOIN courses c ON c.id = prerequisites.course_id JOIN courses req ON req.id = prerequisites.required_id")
              .where("prerequisites.course_id < 100").order(Arel.sql("c.code, req.code"))
              .pluck(Arel.sql("c.code, req.code, prerequisites.min_grade")).map { |c, r, g| [c, r, grade(g)] }
end

STEPS["L06"] = lambda do
  n = codes
  Prerequisite.joins("JOIN prerequisites p2 ON prerequisites.required_id = p2.required_id AND prerequisites.course_id < p2.course_id")
              .order(Arel.sql("prerequisites.required_id, prerequisites.course_id, p2.course_id"))
              .pluck(Arel.sql("prerequisites.required_id, prerequisites.course_id, p2.course_id")).map { |r, a, b| [n[r], n[a], n[b]] }
end

def completed_rows
  Enrollment.joins("JOIN students s ON s.id = enrollments.student_id JOIN courses c ON c.id = enrollments.course_id")
            .where(status: "completed").pluck(Arel.sql("s.name, enrollments.grade, c.credits"))
end

STEPS["L07"] = lambda do
  by = Hash.new { |h, k| h[k] = [BigDecimal("0"), 0] }
  completed_rows.each do |n, g, c|
    by[n][0] += BigDecimal(g.to_s) * c
    by[n][1] += c
  end
  by.keys.sort.map { |n| { name: n, points: grade(by[n][0]), credits: by[n][1] } }
end

STEPS["L08"] = lambda do
  by = Hash.new { |h, k| h[k] = [0, BigDecimal("0")] }
  completed_rows.each do |n, g, _|
    by[n][0] += 1
    by[n][1] += BigDecimal(g.to_s)
  end
  by.select { |_, (c, _)| c >= 2 }.map { |n, (c, s)| [n, c, s] }
    .sort_by { |n, _, s| [-s, n] }.map { |n, c, s| [n, c, grade(s)] }
end

STEPS["L09"] = lambda do
  ana = stu("Ana")
  math = crs("MATH101")
  {
    dup_email: attempt { Student.create!(email: "ana@school.test", name: "X", standing: "good") },
    bad_standing: attempt { Student.create!(email: "x@school.test", name: "X", standing: "expelled") },
    zero_credits: attempt { Course.create!(code: "NEW1", title: "New", credits: 0, capacity: 5) },
    self_prereq: attempt { Prerequisite.create!(course_id: math, required_id: math, min_grade: BigDecimal("2.00")) },
    dup_prereq: attempt { Prerequisite.create!(course_id: 2, required_id: 1, min_grade: BigDecimal("1.00")) },
    no_course: attempt { Enrollment.create!(student_id: ana, course_id: 9999, term: "2026S", status: "enrolled") },
    grade_range: attempt { Enrollment.create!(student_id: ana, course_id: math, term: "2030X", status: "completed", grade: BigDecimal("4.50")) },
    bad_status: attempt { Enrollment.create!(student_id: ana, course_id: math, term: "2030X", status: "ghost") }
  }
end

STEPS["L10"] = lambda do
  none = Student.where("students.id < 100").where("NOT EXISTS (SELECT 1 FROM enrollments e WHERE e.student_id = students.id)")
                .order(:name).pluck(:name)
  per = Course.joins("LEFT JOIN enrollments e ON e.course_id = courses.id").where("courses.id < 100")
              .group("courses.code").order("courses.code").pluck(Arel.sql("courses.code, COUNT(e.id)"))
  { no_enrollments: none, per_course: per }
end

STEPS["L11"] = lambda do
  fay = stu("Fay")
  cs = crs("CS101")
  math = crs("MATH101")
  art = crs("ART100")
  t = Time.at(NOW).utc
  n = nil
  err = attempt do
    n = Enrollment.insert_all([[cs, "enrolled"], [math, "enrolled"], [art, "waitlisted"]].map do |c, st|
      { student_id: fay, course_id: c, term: "2026S", status: st, created_at: t, updated_at: t }
    end).length
  end
  names = codes
  fays = Enrollment.where(student_id: fay).map { |e| [names[e.course_id], e.status] }.sort
  { inserted: err || n, fay: fays }
end

STEPS["L12"] = lambda do
  math = crs("MATH101")
  cs4 = crs("CS401")
  cs3 = crs("CS301")
  ben = stu("Ben")
  before = [Prerequisite.where(course_id: cs4).count, Enrollment.where(student_id: ben).count]
  blocked = value_or_label { Course.where(id: math).delete_all }
  blocked_ref = value_or_label { Course.where(id: cs3).delete_all }
  gone = value_or_label { Course.where(id: cs4).delete_all }
  ben_gone = value_or_label { Student.where(id: ben).delete_all }
  {
    enrolled_course: blocked, required_course: blocked_ref, free_course: gone, student: ben_gone, before: before,
    prereqs_left: Prerequisite.where(course_id: cs4).count, ben_enrollments: Enrollment.where(student_id: ben).count
  }
end

STEPS["L13"] = lambda do
  n = codes
  rows = Enrollment.where(status: "completed").pluck(:course_id, :student_id, :grade)
                   .sort_by { |c, s, g| [c, -g, s] }
  rank = Hash.new(0)
  rows.map { |c, s, g| [c, s, g, (rank[c] += 1)] }.select { |r| r[3] <= 2 }.map { |c, s, g, k| [n[c], s, grade(g), k] }
end

STEPS["L14"] = lambda do
  { page: Student.order(:email).limit(4).offset(4).pluck(:email), total: Student.count }
end

STEPS["L15"] = lambda do
  m3 = crs("MATH301")
  art = crs("ART100")
  finished = Enrollment.where(course_id: m3, status: "enrolled").update_all(status: "completed", grade: BigDecimal("3.50"))
  bad = value_or_label { Enrollment.where(course_id: art, status: "enrolled").update_all(status: "completed", grade: BigDecimal("5.00")) }
  { finished: finished, bad_grade: bad, art_completed: Enrollment.where(course_id: art, status: "completed").count }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
