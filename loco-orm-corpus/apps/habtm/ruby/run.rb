# Habtm, ActiveRecord side (XF, D1869). `ruby run.rb <sqlite-path|pg-url> [HB01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class School < ActiveRecord::Base
  has_many :departments
  has_many :courses, through: :departments
  has_many :active_courses, -> { where(active: true) }, through: :departments, source: :courses
  has_many :students, through: :courses
end
class Department < ActiveRecord::Base
  belongs_to :school
  has_many :courses
  has_many :students, through: :courses
end
class Course < ActiveRecord::Base
  belongs_to :department
  has_and_belongs_to_many :students
  has_many :taggings, as: :taggable
  has_many :tags, through: :taggings
end
class Student < ActiveRecord::Base
  has_and_belongs_to_many :courses
  has_many :taggings, as: :taggable
  has_many :tags, through: :taggings
end
class Tag < ActiveRecord::Base
  has_many :taggings
  has_many :courses, through: :taggings, source: :taggable, source_type: "Course"
  has_many :students, through: :taggings, source: :taggable, source_type: "Student"
end
class Tagging < ActiveRecord::Base
  belongs_to :tag
  belongs_to :taggable, polymorphic: true
end

# The habtm join table as plain rows (it has no primary key).
class Link < ActiveRecord::Base
  self.table_name = "courses_students"
  self.primary_key = nil
end

def links = Link.all.map { |l| [l.course_id, l.student_id] }.sort
def students_of(id) = Course.find(id).students.order(:id).pluck(:name)
def courses_of(id) = Student.find(id).courses.order(:id).pluck(:title)

STEPS = {}

STEPS["HB01"] = lambda do
  { links: links, algebra: students_of(1), ann: courses_of(1) }
end

STEPS["HB02"] = lambda do
  c = Course.find(4)
  s = Student.find(4)
  c.students << s
  c.students << s
  { students_of_4: students_of(4), courses_of_di: courses_of(4), join_rows: links.count { |l| l[0] == 4 } }
end

STEPS["HB03"] = lambda do
  c = Course.find(4)
  s = Student.find(4)
  before = links.count { |l| l[0] == 4 }
  c.students.delete(s)
  { removed: before - links.count { |l| l[0] == 4 }, students_of_4: students_of(4), join_rows: links.count { |l| l[0] == 4 } }
end

STEPS["HB04"] = lambda do
  c = Course.find(1)
  c.student_ids = [3, 4]
  ids = students_of(1)
  c.students = [Student.find(2), Student.find(4)]
  replaced = students_of(1)
  c.students.clear
  { ids_set: ids, replaced: replaced, cleared: students_of(1), links: links }
end

STEPS["HB05"] = lambda do
  before = links.size
  Student.find(4).destroy
  after_student = links.size
  Course.find(2).destroy
  { before: before, after_student: after_student, after_course: links.size, links: links }
end

STEPS["HB06"] = lambda do
  # A new, inactive course in Maths with Ann in it as well as in Algebra: she is reached twice.
  calculus = Course.create!(department_id: 1, title: "Calculus", active: false)
  [Course.find(1), calculus].each { |c| c.students << Student.find(1) }
  { school_courses: School.find(1).courses.order(:id).pluck(:title), dept_students: Department.find(1).students.order(:id).pluck(:name) }
end

STEPS["HB07"] = lambda do
  n = School.find(1)
  { students: n.students.order(:id).pluck(:name), distinct: n.students.distinct.order(:name).pluck(:name), count: n.students.count }
end

STEPS["HB08"] = lambda do
  hard = Tag.find(1)
  fun = Tag.find(2)
  { hard_courses: hard.courses.order(:id).pluck(:title), fun_courses: fun.courses.order(:id).pluck(:title),
    hard_students: hard.students.order(:id).pluck(:name), fun_students: fun.students.order(:id).pluck(:name),
    course_tags: Course.find(1).tags.order(:id).pluck(:name) }
end

STEPS["HB09"] = lambda do
  refused = lambda do |&blk|
    blk.call
    false
  rescue ActiveRecord::HasManyThroughNestedAssociationsAreReadonly, ActiveRecord::HasManyThroughCantAssociateThroughHasOneOrManyReflection
    true
  end
  { nested_through_readonly: refused.call { School.find(1).students << Student.find(3) },
    through_has_many_source: refused.call { Department.find(1).students << Student.find(3) } }
end

STEPS["HB10"] = lambda do
  n = School.find(1)
  { active: n.active_courses.order(:id).pluck(:title), all: n.courses.order(:id).pluck(:title) }
end

STEPS["HB11"] = lambda do
  n = School.find(1)
  s = School.find(2)
  { north_courses: n.courses.count, south_courses: s.courses.count, north_students_exist: n.students.exists?,
    joined: School.joins(:courses).group("schools.name").order("schools.name").pluck("schools.name", Arel.sql("count(*)")) }
end

STEPS["HB12"] = lambda do
  c = Course.find(3)
  t = c.tags.create!(name: "new")
  { tag: t.name, taggings_for_tag: Tagging.where(tag_id: t.id).count, course_tags: Course.find(3).tags.order(:id).pluck(:name) }
end

STEPS["HB13"] = lambda do
  fun = Tag.find(2)
  fun.courses << Course.find(5)
  { fun_courses: fun.courses.order(:id).pluck(:title), taggings: Tagging.where(tag_id: fun.id).count }
end

STEPS["HB14"] = lambda do
  { ann_course_ids: Student.find(1).courses.order(:id).pluck(:id), painting_student_ids: Course.find(3).students.order(:id).pluck(:id) }
end

STEPS["HB15"] = lambda do
  { per_student: Student.joins(:courses).group("students.name").order("students.name").pluck("students.name", Arel.sql("count(*)")),
    busy: Student.joins(:courses).group("students.name").having("count(*) > 1").order("students.name").pluck("students.name") }
end

STEPS["HB16"] = lambda do
  { courses: Course.count, students: Student.count, links: links.size, taggings: Tagging.count, tags: Tag.count }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
