# selfref, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Category < ActiveRecord::Base
  belongs_to :parent, class_name: "Category", optional: true, counter_cache: :children_count
  has_many :children, class_name: "Category", foreign_key: :parent_id, dependent: :destroy
end
class User < ActiveRecord::Base
  has_many :following_rels, class_name: "Follow", foreign_key: :follower_id
  has_many :follower_rels, class_name: "Follow", foreign_key: :followed_id
  has_many :following, through: :following_rels, source: :followed
  has_many :followers, through: :follower_rels, source: :follower
end
class Follow < ActiveRecord::Base
  belongs_to :follower, class_name: "User"
  belongs_to :followed, class_name: "User"
end

def names(rel)
  rel.order(:id).pluck(:name)
end

def counts
  Category.order(:id).pluck(:id, :children_count)
end

def recursive(down, id)
  sql = if down
    "WITH RECURSIVE tree(id) AS (SELECT id FROM categories WHERE id = #{id.to_i} " \
    "UNION ALL SELECT c.id FROM categories c JOIN tree ON c.parent_id = tree.id) SELECT id FROM tree"
  else
    "WITH RECURSIVE tree(id, parent_id) AS (SELECT id, parent_id FROM categories WHERE id = #{id.to_i} " \
    "UNION ALL SELECT c.id, c.parent_id FROM categories c JOIN tree ON c.id = tree.parent_id) SELECT id FROM tree"
  end
  Category.where(id: Category.connection.select_values(sql))
end

STEPS = {}

STEPS["Z01"] = lambda do
  a1 = Category.find(2)
  {
    roots: names(Category.where(parent_id: nil)),
    children_of_a1: names(Category.where(parent_id: a1.id)),
    parent_of_a1a: Category.find(4).parent.then { |p| p ? [p.name] : [] },
    siblings_of_a1: names(Category.where(parent_id: a1.parent_id).where.not(id: a1.id))
  }
end

STEPS["Z02"] = lambda do
  out = {}
  kid = Category.create!(name: "Bx", parent_id: 8)
  out[:after_create] = counts
  Category.find(7).update!(parent_id: 5)
  out[:after_reparent] = counts
  kid.destroy
  out[:after_delete] = counts
  out
end

STEPS["Z03"] = lambda do
  { below_a1: names(recursive(true, 2)), chain_of_a1a1: names(recursive(false, 7)) }
end

STEPS["Z04"] = lambda do
  u1 = User.find(1)
  {
    following: names(u1.following),
    followers: names(u1.followers),
    per_user: User.includes(:following).order(:id).map { |u| [u.name, u.following.sort_by(&:id).map(&:name)] }
  }
end

STEPS["Z05"] = lambda do
  before = counts
  Category.find(2).destroy
  { before: before, left: names(Category.all), counts: counts }
end

# Rails spells the outer join `LEFT OUTER JOIN` and, on Postgres, a join alias without `AS`;
# Loco renders `LEFT JOIN ... AS` (the same statement; renderer-wide text, reported in D1838).
def norm(sql)
  sql.sub("LEFT OUTER JOIN", "LEFT JOIN").gsub(/(JOIN "\w+") ("\w+" ON)/, '\1 AS \2')
end

STEPS["Z06"] = lambda do
  {
    children: norm(Category.joins(:children).to_sql),
    parent: norm(Category.left_joins(:parent).to_sql),
    following: norm(User.joins(:following).to_sql)
  }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
