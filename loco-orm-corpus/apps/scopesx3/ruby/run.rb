# scopesx3, ActiveRecord side (D2112). `ruby run.rb <sqlite-path|postgres-url> [V01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc

class Author < ActiveRecord::Base
  has_many :posts
  has_many :comments, through: :posts
  has_many :approved_comments, -> { where(approved: true) }, through: :posts, source: :comments, class_name: "Comment"
end

class Post < ActiveRecord::Base
  belongs_to :author
  has_many :comments
  default_scope { where(archived: false) }
  default_scope { order(:id) }
end

class Comment < ActiveRecord::Base
  belongs_to :post
end

def na(why) = { "n_a" => why }
def titles(rel) = rel.to_a.map(&:title)
def bodies(rel) = rel.to_a.map(&:body).sort

STEPS = {}

# V01 two default scopes with blocks: both apply, in the order written.
STEPS["V01"] = lambda do
  { all: titles(Post.all), unscoped: titles(Post.unscoped.order(:id)), desc: titles(Post.order(id: :desc)), reorder: titles(Post.reorder(id: :desc)),
    unscope_where: titles(Post.unscope(where: :archived)), unscope_order: titles(Post.unscope(:order).order(:title)),
    count: Post.count, unscoped_count: Post.unscoped.count }
end

# V02 merge of scopes that name the same column: the merged one replaces.
STEPS["V02"] = lambda do
  { equality: titles(Post.where(status: "draft").merge(Post.where(status: "published"))),
    range: titles(Post.where(views: 10..30).merge(Post.where(views: 40..50))),
    other_column: titles(Post.where(status: "draft").merge(Post.where(views: 15..50))),
    mixed: titles(Post.where(status: "draft", views: 15).merge(Post.where(status: "published"))),
    not_equal: titles(Post.where(status: "draft").merge(Post.where.not(status: "draft"))),
    in_list: titles(Post.where(status: %w[draft]).merge(Post.where(status: %w[published draft]))),
    or: titles(Post.where(status: "draft").or(Post.where(views: 5))),
    reverse: titles(Post.where(status: "published").merge(Post.where(status: "draft"))) }
end

# V03 unscoped with a block: the default scopes are off inside, associations read unscoped too.
STEPS["V03"] = lambda do
  ann = Author.find(1)
  inside = Post.unscoped { [titles(Post.where(status: "published")), titles(ann.posts), Post.count] }
  outside = [titles(Post.where(status: "published")), titles(Author.find(1).posts), Post.count]
  nested = Post.unscoped { Post.unscoped { titles(Post.where(author_id: 1)) } }
  { inside: inside, outside: outside, nested: nested, after: titles(Post.where(author_id: 1)) }
end

# V04 has_many through: the source's default scope applies, and a scope on the through.
STEPS["V04"] = lambda do
  ann = Author.find(1)
  bob = Author.find(2)
  { ann: bodies(ann.comments), bob: bodies(bob.comments), ann_approved: bodies(ann.approved_comments), bob_approved: bodies(bob.approved_comments),
    filtered: bodies(ann.comments.where(approved: true)), count: [ann.comments.count, bob.comments.count],
    joined: Author.joins(:comments).distinct.order(:name).pluck(:name), merged: bodies(Comment.joins(:post).merge(Post.where(status: "published"))) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  value = begin
    f.call
  rescue => e
    { "error" => "#{e.class}:#{e.message[0, 100]}" }
  end
  puts JSON.generate({ "step" => id, "value" => value })
end
