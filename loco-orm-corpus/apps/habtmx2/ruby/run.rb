# Habtmx2 (XJ, D2901), ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Writer < ActiveRecord::Base
  has_and_belongs_to_many :works, join_table: "authorships", foreign_key: "writer_id", association_foreign_key: "work_id"
  has_and_belongs_to_many :published_works, -> { where(published: true) }, class_name: "Work", join_table: "authorships",
                          foreign_key: "writer_id", association_foreign_key: "work_id"
end
class Work < ActiveRecord::Base
  has_and_belongs_to_many :writers, join_table: "authorships", foreign_key: "work_id", association_foreign_key: "writer_id"
end

def works_of(w) = Writer.find(w).works.order(:id).pluck(:title)
def links = ActiveRecord::Base.connection.select_rows("SELECT writer_id, work_id FROM authorships").map { |r| r.map(&:to_i) }.sort

STEPS = {}

STEPS["X01"] = lambda do
  { works_of_1: works_of(1), published_of_1: Writer.find(1).published_works.order(:id).pluck(:title),
    writers_of_3: Work.find(3).writers.order(:id).pluck(:name), links: links }
end

STEPS["X02"] = lambda do
  a = Writer.find(4); w = Work.find(4)
  a.works << w
  a.works << w
  { works: works_of(4), rows_of_4: links.count { |l| l[0] == 4 } }
end

STEPS["X03"] = lambda do
  c = Writer.find(3); w = Work.find(3)
  before = links.count { |l| l == [3, 3] }
  c.works.delete(w)
  removed = before - links.count { |l| l == [3, 3] }
  { removed: removed, works_of_3: works_of(3), work_3_still: !Work.find_by(id: 3).nil? }
end

STEPS["X04"] = lambda do
  a = Writer.find(1)
  a.work_ids = [3, 3, 4]
  ids = [works_of(1), links.count { |l| l[0] == 1 }]
  a.works = [Work.find(1), Work.find(2)]
  { after_ids: ids, after_replace: works_of(1) }
end

STEPS["X05"] = lambda do
  b = Writer.find(2)
  cleared = b.works.size
  b.works.clear
  { cleared: cleared, works_of_2: works_of(2), links: links }
end

STEPS["X06"] = lambda do
  d = Writer.find(4)
  d.published_works << Work.find(2)
  { scoped: d.published_works.reload.order(:id).pluck(:title), all: works_of(4) }
end

STEPS["X07"] = lambda do
  c = Writer.find(3)
  made = c.works.create!(title: "W5", published: true)
  { title: made.title, found: c.works.where(title: "W5").count, works_of_3: works_of(3) }
end

STEPS["X08"] = lambda do
  before = links.size
  Writer.find(4).destroy
  after_writer = links.size
  Work.find(1).destroy
  { before: before, after_writer: after_writer, after_work: links }
end

STEPS["X09"] = lambda do
  { join_published: Writer.joins(:published_works).count, join_any: Writer.joins(:works).count,
    distinct_writers: Writer.joins(:works).distinct.count }
end

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  puts({ step: id, value: STEPS.fetch(id).call }.to_json)
end
