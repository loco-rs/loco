# Storedproc, ActiveRecord side (D2000). `ruby run.rb <db> [S01 ..]` prints one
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

class Author < ActiveRecord::Base
  has_many :posts
end

class Post < ActiveRecord::Base
  belongs_to :author
end

class Category < ActiveRecord::Base; end

class PublishedPost < ActiveRecord::Base
  self.table_name = "published_posts"
  self.primary_key = "id"
end

class AuthorStat < ActiveRecord::Base
  self.table_name = "author_stats"
  self.primary_key = nil
end

class AuthorTotal < ActiveRecord::Base
  self.table_name = "reports.author_totals"
  self.primary_key = nil
end

class PopularPost < ActiveRecord::Base
  self.table_name = "reports.popular_posts"
  self.primary_key = "id"
end

STEPS = {}

STEPS["S01"] = -> { PublishedPost.order(:id).map { |p| [p.id, p.author_id, p.title, p.views] } }
STEPS["S02"] = lambda do
  {
    top: PublishedPost.where("views > 50").order(views: :desc).limit(3).pluck(:title, :views),
    count: PublishedPost.count,
    exists: PublishedPost.where("views > 1000").exists?,
    sum: PublishedPost.sum(:views)
  }
end
STEPS["S03"] = lambda do
  hit = PublishedPost.find(4)
  miss = begin
    PublishedPost.find(2)
    nil
  rescue ActiveRecord::RecordNotFound
    "not_found"
  end
  { hit: [hit.title, hit.views], miss: miss }
end
STEPS["S04"] = -> { AuthorStat.order(:author_id).map { |r| [r.author_id, r.posts_count, r.total_views] } }
STEPS["S05"] = lambda do
  before = PublishedPost.count
  post = Post.create!(author_id: 3, title: "tmp", status: "published", views: 5)
  during = PublishedPost.count
  stats = AuthorStat.where(author_id: 3).pluck(:posts_count, :total_views)
  post.destroy
  { before: before, during: during, stats: stats, after: PublishedPost.count }
end
STEPS["S06"] = lambda do
  next nil unless IS_PG
  stale = PopularPost.count
  ActiveRecord::Base.connection.execute("REFRESH MATERIALIZED VIEW reports.popular_posts")
  { stale: stale, fresh: PopularPost.count, titles: PopularPost.order(:id).pluck(:title) }
end
STEPS["S07"] = lambda do
  next nil unless IS_PG
  AuthorTotal.order(:name).map { |r| [r.name, r.n] }
end
STEPS["S08"] = lambda do
  Post.from(Post.where(status: "published"), :posts).where("views > 50").order(:id).pluck(:id)
end
STEPS["S09"] = lambda do
  Post.with(hot: Post.where("views >= 100").select(:id)).joins("INNER JOIN hot ON hot.id = posts.id").order("posts.id").pluck("posts.id")
end
STEPS["S10"] = lambda do
  anchor = Category.where(id: 2).select("id, 0 AS depth")
  step = Category.joins("INNER JOIN tree ON categories.parent_id = tree.id").select("categories.id, tree.depth + 1")
  Category.with_recursive(tree: [anchor, step]).from("tree")
          .order(Arel.sql("tree.depth, tree.id")).pluck(Arel.sql("tree.id"), Arel.sql("tree.depth"))
end
STEPS["S11"] = lambda do
  Post.joins("INNER JOIN published_posts ON published_posts.id = posts.id").joins(:author).order("posts.id").pluck("authors.name", "posts.title")
end
STEPS["S12"] = -> { { published: PublishedPost.column_names, stats: AuthorStat.column_names } }

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
