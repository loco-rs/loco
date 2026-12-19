# Preload, ActiveRecord side (D1860). `ruby run.rb <db> [P01 ..]` prints one {"step","value"} line per step; the value is
# {"v": result, "q": number of statements the step sent}. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)

QUERIES = []
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
  next if payload[:name] == "SCHEMA" || payload[:cached]
  QUERIES << payload[:sql] if payload[:sql] =~ /\A\s*(SELECT|INSERT|UPDATE|DELETE|WITH)\b/i
end

class Author < ActiveRecord::Base
  has_many :posts
  has_many :comments
  has_many :pictures, as: :imageable
end
class Category < ActiveRecord::Base
  has_many :posts
end
class Post < ActiveRecord::Base
  belongs_to :author
  belongs_to :category, optional: true
  has_many :comments
  has_many :good_comments, -> { where(score: 4..).order(:id) }, class_name: "Comment"
  has_many :taggings
  has_many :tags, through: :taggings
  has_many :pictures, as: :imageable
end
class Comment < ActiveRecord::Base
  belongs_to :post
  belongs_to :author, optional: true
end
class Tag < ActiveRecord::Base
  has_many :taggings
  has_many :posts, through: :taggings
end
class Tagging < ActiveRecord::Base
  belongs_to :post
  belongs_to :tag
end
class Picture < ActiveRecord::Base
  belongs_to :imageable, polymorphic: true
end

# Model-level strict loading.
class StrictPost < ActiveRecord::Base
  self.table_name = "posts"
  self.strict_loading_by_default = true
  belongs_to :author
  has_many :comments, class_name: "Comment", foreign_key: :post_id
end
class StrictAuthor < ActiveRecord::Base
  self.table_name = "authors"
  has_many :posts, class_name: "Post", foreign_key: :author_id, strict_loading: true
end

def strict
  yield
rescue ActiveRecord::StrictLoadingViolationError
  "strict_loading"
end

def titles(rel) = rel.map(&:title).sort

STEPS = {}

# P01 includes with no condition on the association: a preload, one statement per association.
STEPS["P01"] = lambda do
  Author.includes(:posts).order(:id).map { |a| [a.name, titles(a.posts)] }
end

# P02 includes with a condition on the association's table: a JOIN, one statement.
STEPS["P02"] = lambda do
  Author.includes(:posts).where(posts: { published: true }).order(:id).map { |a| [a.name, titles(a.posts)] }
end

# P03 includes + references: a JOIN with no condition.
STEPS["P03"] = lambda do
  Author.includes(:posts).references(:posts).order(:id).map { |a| [a.name, titles(a.posts)] }
end

# P04 preload with a condition on the parent only.
STEPS["P04"] = lambda do
  Author.preload(:posts).where(active: true).order(:id).map { |a| [a.name, titles(a.posts)] }
end

# P05 eager_load with no condition.
STEPS["P05"] = lambda do
  Author.eager_load(:posts).order(:id).map { |a| [a.name, titles(a.posts)] }
end

# P06 nested hashes: posts, their comments, the commenter.
STEPS["P06"] = lambda do
  Author.includes(posts: { comments: :author }).order(:id).map do |a|
    [a.name, a.posts.sort_by(&:id).map { |p| [p.title, p.comments.sort_by(&:id).map { |c| [c.body, c.author&.name] }] }]
  end
end

# P07 several associations of one model, one of them polymorphic from the owner's side.
STEPS["P07"] = lambda do
  Author.includes(:posts, :pictures, :comments).order(:id).map { |a| [a.name, a.posts.size, a.pictures.map(&:url).sort, a.comments.size] }
end

# P08 a polymorphic belongs_to: one statement per target type.
STEPS["P08"] = lambda do
  Picture.includes(:imageable).order(:id).map { |pic| [pic.url, pic.imageable_type, pic.imageable.is_a?(Post) ? pic.imageable.title : pic.imageable.name] }
end

# P09 has_many through: the join rows are read, then the targets.
STEPS["P09"] = lambda do
  Post.includes(:tags).order(:id).map { |p| [p.title, p.tags.map(&:name).sort] }
end

# P10 nested through under a hash.
STEPS["P10"] = lambda do
  Author.includes(posts: :tags).order(:id).map { |a| [a.name, a.posts.sort_by(&:id).map { |p| [p.title, p.tags.size] }] }
end

# P11 a scoped association, and a through read from the other side.
STEPS["P11"] = lambda do
  { good: Post.includes(:good_comments).order(:id).map { |p| [p.title, p.good_comments.map(&:score)] },
    tag_posts: Tag.includes(:posts).order(:id).map { |t| [t.name, titles(t.posts)] } }
end

# P12 includes of a polymorphic through a hash, with the owner's own associations: Post -> pictures, category.
STEPS["P12"] = lambda do
  Post.includes(:pictures, :category, :author).order(:id).map { |p| [p.title, p.pictures.map(&:url), p.category&.name, p.author.name] }
end

# P13 Preloader over rows in hand.
STEPS["P13"] = lambda do
  authors = Author.order(:id).to_a
  ActiveRecord::Associations::Preloader.new(records: authors, associations: :posts).call
  authors.map { |a| [a.name, titles(a.posts)] }
end

# P14 strict_loading on a relation reaches the preloaded rows; a lazy read of anything not preloaded is refused.
STEPS["P14"] = lambda do
  authors = Author.strict_loading.includes(posts: :comments).order(:id).to_a
  p1 = authors.first.posts.first
  { posts: authors.first.posts.size, comments: p1.comments.size, lazy_category: strict { p1.category },
    lazy_author_comments: strict { authors.first.comments.to_a }, marked: p1.strict_loading? }
end

# P15 strict_loading by default on a model.
STEPS["P15"] = lambda do
  sp = StrictPost.order(:id).first
  loaded = StrictPost.includes(:author).order(:id).first
  { lazy: strict { sp.author }, preloaded: loaded.author.name, lazy_has_many: strict { sp.comments.to_a }, flag: sp.strict_loading? }
end

# P16 strict_loading on one association: the lazy read of it is refused, a preload is not.
STEPS["P16"] = lambda do
  a = StrictAuthor.order(:id).first
  pre = StrictAuthor.includes(:posts).order(:id).first
  { lazy: strict { a.posts.to_a }, preload: pre.posts.size, marked: pre.posts.first.strict_loading? }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  QUERIES.clear
  v = f.call
  puts JSON.generate({ step: id, value: { v: v, q: QUERIES.size } })
end
