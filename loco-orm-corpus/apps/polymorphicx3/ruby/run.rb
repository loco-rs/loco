# Polymorphicx3 (XJ, D2907), ActiveRecord side. `ruby run.rb <db> [L01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "bigdecimal"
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


class User < ActiveRecord::Base
  has_many :comments
end
class Post < ActiveRecord::Base
  has_many :comments, as: :holder, foreign_type: :holder_kind, foreign_key: :holder_ref
  has_many :commenters, through: :comments, source: :user
end
class Page < ActiveRecord::Base
  def self.polymorphic_name = "Doc"
  has_many :comments, as: :holder, foreign_type: :holder_kind, foreign_key: :holder_ref
end
class Comment < ActiveRecord::Base
  belongs_to :holder, polymorphic: true, foreign_type: :holder_kind, foreign_key: :holder_ref
  belongs_to :user
end

# `Doc` is the stored name of a Page.
module DocLookup
  def self.included(base); end
end
ActiveSupport::Inflector.inflections { |i| }
Object.const_set(:Doc, Page) unless defined?(Doc)

def stored = Comment.order(:id).pluck(:id, :holder_kind, :holder_ref, :user_id)

STEPS = {}

STEPS["Q01"] = lambda do
  p = Post.find(1)
  { all: p.commenters.order("users.id").pluck("users.name"), distinct: p.commenters.distinct.order("users.name").pluck("users.name"),
    count: p.commenters.count }
end

STEPS["Q02"] = lambda do
  { per_post: Post.includes(:commenters).order(:id).map { |x| x.commenters.size }, stored: stored }
end

STEPS["Q03"] = lambda do
  { titles: Post.joins(:commenters).where(users: { name: "cy" }).order("posts.id").pluck("posts.title"),
    posts_with_commenters: Post.joins(:commenters).distinct.count }
end

STEPS["Q04"] = lambda do
  Comment.where.not(body: "again").includes(:holder).order(:id).map { |c| [c.holder_kind, c.holder.title] }
end

STEPS["Q05"] = lambda do
  any = Comment.where(holder: [Post.find(2), Page.find(1)]).order(:id).pluck(:id)
  { any: any, not_post1: Comment.where.not(holder: [Post.find(1)]).count }
end

STEPS["Q06"] = lambda do
  p = Post.find(2); u = User.find(1)
  made = begin
    p.commenters << u
    "ok"
  rescue => e
    e.class.name
  end
  { push: made, stored: stored }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
