# Scopes, ActiveRecord side (D1855). `ruby run.rb <db> [L01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require_relative "../../stats"
require "json"
require "time"
require "bigdecimal"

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

NOW = Time.utc(2025, 1, 1, 0, 30, 0)

NOW = Time.utc(2025, 1, 1, 0, 30, 0)
class << Time
  def now(**) = NOW.dup
end

module Pagination
  def page(number, per) = limit(per).offset((number - 1) * per)
end

class Author < ActiveRecord::Base
  has_many :articles
  has_many :all_articles, -> { unscope(where: :deleted) }, class_name: "Article"
end

class Article < ActiveRecord::Base
  belongs_to :author
  default_scope { where(deleted: false) }
  scope :published, -> { where(status: "published") }
  scope :popular, ->(n) { where(arel_table[:views].gteq(n)) }
  scope :titled, ->(prefix) { where(arel_table[:title].matches("#{prefix}%", nil, true)) }
end

def ids(rel) = rel.order(:id).pluck(:id)

STEPS = {}

# S01 default_scope on count; unscoped.
STEPS["S01"] = lambda do
  { scoped: Article.count, unscoped: Article.unscoped.count, deleted: Article.unscoped.where(deleted: true).count }
end

# S02 unscope of a column, of where, of order.
STEPS["S02"] = lambda do
  { where_deleted: Article.unscope(where: :deleted).count, all_where: Article.published.unscope(:where).count,
    order_kept: Article.order(:title).to_sql.include?("ORDER BY"), order_dropped: !Article.order(:title).unscope(:order).to_sql.include?("ORDER BY") }
end

# S03 default_scope values of a new row.
STEPS["S03"] = lambda do
  { new: Article.new.deleted, unscoped_new: Article.unscoped.new.deleted, published_new: Article.published.new.status,
    through_where: Article.where(status: "draft").new.status }
end

# S04 named scopes, with arguments, chained.
STEPS["S04"] = lambda do
  { published: ids(Article.published), popular: ids(Article.popular(100)), chained: ids(Article.published.popular(100)),
    titled: ids(Article.titled("A")) }
end

# S05 merge.
STEPS["S05"] = lambda do
  { merged: ids(Article.published.merge(Article.popular(200))), other: ids(Article.popular(100).merge(Article.titled("I"))),
    same_column: ids(Article.where(status: "draft").merge(Article.where(status: "published"))) }
end

# S06 merge of a joined model's scope.
STEPS["S06"] = lambda do
  { authors: Author.joins(:articles).merge(Article.published).distinct.order(:id).pluck(:id),
    popular: Author.joins(:articles).merge(Article.popular(300)).distinct.order(:id).pluck(:id) }
end

# S07 rewhere.
STEPS["S07"] = lambda do
  { replaced: ids(Article.published.rewhere(status: "draft")), views: ids(Article.where(views: 20).rewhere(views: 70)),
    kept_other: ids(Article.published.rewhere(views: 150)) }
end

# S08 reorder and reverse_order.
STEPS["S08"] = lambda do
  { first_by_views: Article.order(:title).reorder(views: :desc).first.id, reversed: Article.order(:id).reverse_order.pluck(:id),
    reordered: Article.order(:title).reorder(:views).pluck(:id) }
end

# S09 reselect.
STEPS["S09"] = lambda do
  { views: Article.select(:title).reselect(:views).order(:id).map(&:views) }
end

# S10 none.
STEPS["S10"] = lambda do
  { count: Article.none.count, all: Article.none.to_a.size, chained: Article.published.none.exists?,
    merged: Article.published.merge(Article.none).count, still: Article.published.count }
end

# S11 extending.
STEPS["S11"] = lambda do
  rel = Article.published.order(:id).extending(Pagination)
  { page1: rel.page(1, 2).pluck(:id), page2: rel.page(2, 2).pluck(:id), page3: rel.page(3, 2).pluck(:id) }
end

# S12 default_scope in associations.
STEPS["S12"] = lambda do
  a = Author.find(1)
  { articles: a.articles.count, all: a.all_articles.count, ids: ids(a.articles), all_ids: ids(a.all_articles) }
end

# S13 aggregates under the default scope.
STEPS["S13"] = lambda do
  { sum: Article.sum(:views), unscoped_sum: Article.unscoped.sum(:views), max: Article.maximum(:views),
    by_status: Article.group(:status).count.sort.to_h, exists_deleted: Article.exists?(3) }
end

# S14 joins and the default scope.
STEPS["S14"] = lambda do
  { joined: Author.joins(:articles).count, per_author: Author.joins(:articles).group("authors.id").count.sort.to_h }
end

# S15 scoping blocks.
STEPS["S15"] = lambda do
  Article.published.scoping do
    { count: Article.count, ids: ids(Article.all), unscoped: Article.unscoped.count }
  end
end

# S16 unscoped blocks.
STEPS["S16"] = lambda do
  Article.unscoped { { count: Article.count, ids: Article.order(:id).pluck(:id) } }
end

# S17 create applies the default scope, create_with wins over where.
STEPS["S17"] = lambda do
  a = Article.create!(author_id: 1, title: "Kilo", status: "draft", views: 0, created_at: NOW)
  b = Article.where(status: "draft").create_with(views: 7).create!(author_id: 2, title: "Lima", created_at: NOW)
  { plain: [a.deleted, a.status], with: [b.status, b.views, b.deleted], count: Article.count }
end

# S18 update_all and delete_all go through the default scope.
STEPS["S18"] = lambda do
  Article.where(status: "archived").update_all(views: 1)
  deleted_draft_views = Article.unscoped.where(deleted: true, status: "draft").sum(:views)
  removed = Article.where(status: "draft").delete_all
  { archived: ids(Article.where(views: 1)), deleted_draft_views: deleted_draft_views, removed: removed,
    drafts_left: Article.unscoped.where(status: "draft").order(:id).pluck(:id) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
