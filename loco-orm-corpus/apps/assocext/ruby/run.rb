# assocext, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

module Counted
  def count_by_status
    group(:status).order(:status).count
  end
end

class Author < ActiveRecord::Base
  has_many :posts do
    def recent(n = 2) = order(id: :desc).limit(n)
    def by_status(status) = where(status: status)
    def titles = order(:id).pluck(:title)
    def owner_name = proxy_association.owner.name
  end
  has_many :big_posts, ->(author) { where("views > ?", author.threshold) }, class_name: "Post"
  has_many :published_posts, -> { where(status: "published") }, class_name: "Post"
end
class Post < ActiveRecord::Base
  belongs_to :author
end

STEPS = {}

STEPS["A01"] = lambda do
  Author.order(:id).to_h do |a|
    [a.name, { recent: a.posts.recent.pluck(:title), draft: a.posts.by_status("draft").titles, titles: a.posts.titles }]
  end
end

STEPS["A02"] = lambda do
  { owner_names: Author.order(:id).map { |a| a.posts.owner_name } }
end

STEPS["A03"] = lambda do
  a = Author.find(1)
  { counts: Author.order(:id).to_h { |x| [x.name, x.big_posts.count] }, sql: a.big_posts.to_sql }
end

STEPS["A04"] = lambda do
  a = Author.find(1)
  { count: a.published_posts.count, size: a.published_posts.size, exists: a.published_posts.exists?,
    none_exists: Author.find(3).published_posts.exists?,
    first: a.published_posts.order(:id).first.title, where_count: a.published_posts.where("views > 8").count,
    pluck: a.published_posts.order(:id).pluck(:title), sql: a.published_posts.to_sql }
end

STEPS["A05"] = lambda do
  a = Author.find(3)
  built = a.published_posts.build(title: "b1")
  created = a.published_posts.create!(title: "c1")
  { built: [built.status, built.author_id, built.new_record?], created: [created.status, created.persisted?],
    stored: Post.where(author_id: 3).order(:id).pluck(:title, :status) }
end

STEPS["A06"] = lambda do
  a = Author.find(1)
  { all: a.posts.extending(Counted).count_by_status,
    big: a.posts.where("views > 5").extending(Counted).count_by_status }
end

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
