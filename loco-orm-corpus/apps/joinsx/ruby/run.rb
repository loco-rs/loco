# Joinsx, ActiveRecord side (D1923). `ruby run.rb <db> [J01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require_relative "../../stats"

path, *wanted = ARGV
ActiveRecord.default_timezone = :utc
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end

class Country < ActiveRecord::Base
  has_many :authors
end

class Author < ActiveRecord::Base
  has_many :posts
  belongs_to :country, optional: true
end

class Post < ActiveRecord::Base
  belongs_to :author
  has_many :comments
  has_many :visible_comments, -> { where(spam: false) }, class_name: "Comment"
end

class Comment < ActiveRecord::Base
  belongs_to :post
  belongs_to :commenter, class_name: "Author"
  scope :spammy, -> { where(spam: true) }
end

def rows(rel, *cols) = rel.pluck(*cols).map { |r| r.is_a?(Array) ? r : [r] }

STEPS = {}

STEPS["J01"] = -> { Author.joins(posts: :comments).order("comments.id").pluck("authors.id", "posts.id", "comments.id") }
STEPS["J02"] = -> { Post.joins(:author, :comments).order("comments.id").pluck("posts.id", "authors.name", "comments.id") }
STEPS["J03"] = lambda do
  Author.joins(posts: { comments: :commenter }).order("comments.id")
        .pluck("authors.id", "posts.id", "comments.id", "commenters_comments.name")
end
STEPS["J04"] = lambda do
  {
    no_posts: Author.left_joins(:posts).where(posts: { id: nil }).order("authors.id").pluck("authors.id"),
    no_comments: Author.left_joins(posts: :comments).where(comments: { id: nil }).order("authors.id", "posts.id").pluck("authors.id", "posts.id")
  }
end
STEPS["J05"] = -> { Author.left_joins(:posts).group("authors.id").order("authors.id").count("posts.id").map { |k, v| [k, v] } }
STEPS["J06"] = lambda do
  {
    inner: Post.joins("INNER JOIN authors ON authors.id = posts.author_id").where("authors.name = ?", "Ann").order("posts.id").pluck("posts.id"),
    left: Post.joins("LEFT JOIN comments ON comments.post_id = posts.id AND comments.spam = #{IS_PG ? "false" : "0"}").order("posts.id", "comments.id").pluck("posts.id", "comments.id")
  }
end
STEPS["J07"] = lambda do
  Post.joins(:comments).joins("INNER JOIN authors ON authors.id = comments.commenter_id").order("comments.id").pluck("posts.id", "authors.name")
end
STEPS["J08"] = lambda do
  {
    inner: Post.joins(:visible_comments).order("comments.id").pluck("posts.id", "comments.id"),
    without_visible: Post.left_joins(:visible_comments).where(comments: { id: nil }).order("posts.id").pluck("posts.id")
  }
end
STEPS["J09"] = -> { Author.joins(posts: :visible_comments).order("comments.id").pluck("authors.id", "comments.id") }
STEPS["J10"] = -> { Post.joins(:comments).merge(Comment.spammy).order("comments.id").pluck("posts.id", "comments.id") }
STEPS["J11"] = -> { Post.left_joins(:comments).merge(Comment.spammy).order("posts.id").pluck("posts.id") }
STEPS["J12"] = lambda do
  q = -> { Post.joins(:comments) }
  { ids: q.call.distinct.order("posts.id").pluck("posts.id"), rows: q.call.count, distinct: q.call.distinct.count }
end
STEPS["J13"] = -> { Post.joins(:author).distinct.order("authors.name").pluck("authors.name") }
STEPS["J14"] = lambda do
  Comment.joins(:commenter, post: :author).where(authors: { name: "Bob" }).where(authors_posts: { name: "Ann" }).order("comments.id").pluck("comments.id")
end
STEPS["J15"] = lambda do
  Comment.joins(:commenter, post: :author).where("authors.id = authors_posts.id").order("comments.id").pluck("comments.id")
end
STEPS["J16"] = -> { Post.joins(:author).where(authors: { country_id: 1 }).order(id: :desc).limit(2).pluck("posts.id") }
STEPS["J17"] = lambda do
  { joined: Author.joins(:posts).count, distinct: Author.joins(:posts).distinct.count, left: Author.left_joins(:posts).count }
end
STEPS["J18"] = lambda do
  {
    inner: Post.joins(author: :country).order("posts.id").pluck("posts.id", "countries.name"),
    left: Post.joins(:author).left_joins(author: :country).order("posts.id").pluck("posts.id", "countries.name")
  }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
