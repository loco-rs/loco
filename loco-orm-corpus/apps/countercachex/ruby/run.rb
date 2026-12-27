# countercachex, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Post < ActiveRecord::Base
  has_many :taggings
  has_many :tags, through: :taggings
end
class Tag < ActiveRecord::Base
  has_many :taggings
end
class Tagging < ActiveRecord::Base
  belongs_to :post, counter_cache: :taggings_count
  belongs_to :tag, counter_cache: :uses
end

def counters
  { posts: Post.order(:id).pluck(:id, :taggings_count, :tags_total), tags: Tag.order(:id).pluck(:id, :uses) }
end

STEPS = {}

STEPS["M01"] = lambda do
  out = []
  [[1, 1], [1, 2], [2, 1], [2, 3]].each do |post_id, tag_id|
    Tagging.create!(post_id: post_id, tag_id: tag_id)
    out << { op: "create #{post_id}/#{tag_id}", **counters }
  end
  out
end

STEPS["M02"] = lambda do
  out = []
  Tagging.find(1).destroy
  out << { op: "destroy", **counters }
  Tagging.find(2).delete
  out << { op: "delete", **counters }
  Tagging.where(post_id: 2).delete_all
  out << { op: "delete_all", **counters }
  out
end

STEPS["M03"] = lambda do
  t = Tagging.create!(post_id: 1, tag_id: 1)
  t.update!(post_id: 2)
  after_post = counters
  t.update!(tag_id: 3)
  { after_post: after_post, after_tag: counters }
end

STEPS["M04"] = lambda do
  Post.where(id: 1).update_all(taggings_count: 99, tags_total: 99)
  Tag.where(id: 1).update_all(uses: 99)
  corrupted = counters
  Post.reset_counters(1, :taggings)
  Tag.reset_counters(1, :taggings)
  after_reset = counters
  { corrupted: corrupted, after_reset: after_reset }
end

STEPS["M05"] = lambda do
  Post.update_counters(1, taggings_count: 5)
  a = counters
  Post.increment_counter(:taggings_count, 2)
  Post.decrement_counter(:taggings_count, 2, by: 3)
  { after_update: a, after_inc_dec: counters }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
