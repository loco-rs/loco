# scopesx2, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Author < ActiveRecord::Base
  has_many :posts
end
class Post < ActiveRecord::Base
  belongs_to :author
  default_scope { order(:position) }
  scope :published, -> { where(status: "published") }
  scope :cheap, ->(max = 10) { where("price <= ?", max) }
  scope :recent, ->(n = 2) { reorder(id: :desc).limit(n) }
  scope :by_status, ->(s) { where(status: s) if s }
end

def titles(rel) = rel.pluck(:title)

STEPS = {}

STEPS["X01"] = lambda do
  { all: titles(Post.all), unscoped: titles(Post.unscoped.order(:id)), reorder: titles(Post.reorder(price: :desc)),
    reverse: titles(Post.all.reverse_order) }
end

STEPS["X02"] = lambda do
  { recent: titles(Post.recent), recent1: titles(Post.recent(1)), cheap: titles(Post.cheap), cheap5: titles(Post.cheap(5)) }
end

STEPS["X03"] = lambda do
  { nil: titles(Post.by_status(nil)), draft: titles(Post.by_status("draft")) }
end

STEPS["X04"] = lambda do
  ann = Author.find(1)
  bob = Author.find(2)
  { ann: titles(ann.posts.published.cheap), bob: titles(bob.posts.published.recent), ann_all: titles(ann.posts) }
end

STEPS["X05"] = lambda do
  # `merge` carries the default order into the joined statement; PostgreSQL refuses it under DISTINCT, so the
  # order is unscoped (Loco's `merge_joined` takes the conditions only).
  { joined: Author.joins(:posts).merge(Post.published.cheap(9).unscope(:order)).distinct.order(:name).pluck(:name),
    subquery: Author.where(id: Post.published.cheap(9).select(:author_id)).order(:name).pluck(:name) }
end

STEPS["X06"] = lambda do
  Author.preload(:posts).order(:id).to_h { |a| [a.name, a.posts.map(&:title)] }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
