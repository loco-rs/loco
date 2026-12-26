# Countersx2 (XJ, D2902), ActiveRecord side. Loco's migrations own the schema.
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

SEED = Time.utc(2026, 2, 1)

class Author < ActiveRecord::Base
  has_many :posts
end
class Post < ActiveRecord::Base
  belongs_to :author, optional: true, counter_cache: true, touch: :bumped_at
  has_many :comments
  has_many :post_tags
  has_many :tags, through: :post_tags
end
class Comment < ActiveRecord::Base
  belongs_to :post, optional: true, counter_cache: true
end
class Tag < ActiveRecord::Base
  has_many :post_tags
end
class PostTag < ActiveRecord::Base
  belongs_to :post, counter_cache: true
  belongs_to :tag
end

def wrap
  value = yield
  { "result" => value,
    "authors" => Author.order(:id).map { |a| [a.id, a.posts_count, !a.bumped_at.nil?, a.updated_at != SEED] },
    "posts" => Post.order(:id).map { |p| [p.id, p.author_id, p.likes_count, p.comments_count, p.post_tags_count, !p.bumped_at.nil?, p.updated_at != SEED] } }
end

STEPS = {}

STEPS["C01"] = -> { [Post.update_counters(1, likes_count: 1), Post.update_counters(1, likes_count: 2)] }

STEPS["C02"] = lambda do
  Post.update_counters(1, comments_count: 40)
  Post.reset_counters(1, :comments, touch: true)
  nil
end

STEPS["C03"] = lambda do
  Post.update_counters(2, comments_count: 7)
  Post.reset_counters(2, :comments)
  nil
end

STEPS["C04"] = -> { Post.update_counters(3, comments_count: 1, touch: [:updated_at, :bumped_at]) }

STEPS["C05"] = lambda do
  Post.update_counters(1, post_tags_count: 9)
  Post.reset_counters(1, :tags)
  nil
end

STEPS["C06"] = -> { Post.create!(author_id: 2, title: "P5").id }

STEPS["C07"] = lambda do
  post = Post.find(1)
  post.update!(author_id: nil)
  post.update!(author_id: 2)
  nil
end

STEPS["C08"] = lambda do
  made = PostTag.create!(post_id: 3, tag_id: 3)
  mid = Post.find(3).post_tags_count
  made.destroy
  mid
end

STEPS["C09"] = lambda do
  Comment.create!(body: "orphan")
  Comment.find(3).destroy
  nil
end

STEPS["C10"] = lambda do
  Post.find(4).update!(author_id: 1)
  nil
end

STEPS["C11"] = lambda do
  Author.update_counters(1, posts_count: 5)
  Author.reset_counters(1, :posts, touch: true)
  nil
end

(wanted.empty? ? STEPS.keys : wanted).each do |id|
  puts({ step: id, value: wrap { STEPS.fetch(id).call } }.to_json)
end
