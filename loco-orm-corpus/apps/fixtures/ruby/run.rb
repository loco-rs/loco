# Fixtures, ActiveRecord side (D1878). `ruby run.rb <db> [L01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "time"
require "bigdecimal"
require "active_record/fixtures"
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


NOW = Time.utc(2025, 1, 1, 0, 30, 0)
class << Time
  def now(**) = NOW.dup
end

class Author < ActiveRecord::Base
  has_many :posts
end

class Post < ActiveRecord::Base
  belongs_to :author
  has_and_belongs_to_many :tags
end

class Tag < ActiveRecord::Base
  has_and_belongs_to_many :posts
end

class Comment < ActiveRecord::Base
  belongs_to :commentable, polymorphic: true
end

FIXTURE_DIR = File.expand_path("../fixtures", __dir__)
TABLES = %w[posts authors tags comments].freeze

def load_fixtures = ActiveRecord::FixtureSet.create_fixtures(FIXTURE_DIR, TABLES)
def identify(label) = ActiveRecord::FixtureSet.identify(label)
def join_rows = ActiveRecord::Base.connection.select_rows("SELECT post_id, tag_id FROM posts_tags ORDER BY post_id, tag_id").map { |r| r.map(&:to_i) }
def ts(t) = t&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")

STEPS = {}

# F01 loading: the rows of every table.
STEPS["F01"] = lambda do
  load_fixtures
  { authors: Author.count, posts: Post.count, tags: Tag.count, comments: Comment.count, join: join_rows.size }
end

# F02 identify: the exact integer for a label.
STEPS["F02"] = lambda do
  %w[david mary welcome rust orm].map { |l| [l, identify(l)] } + [["sym", identify(:david)], ["long", identify("a" * 200)], ["utf8", identify("é")]]
end

# F03 a label reference through the association.
STEPS["F03"] = lambda do
  Post.order(:id).map { |p| [p.id, p.title, p.author_id, p.author.name] }
end

# F04 $LABEL.
STEPS["F04"] = lambda { Post.where(id: identify("welcome")).pluck(:title) }

# F05 a polymorphic label.
STEPS["F05"] = lambda do
  Comment.order(:id).map { |c| [c.id, c.body, c.commentable_type, c.commentable_id, c.commentable.class.name] }
end

# F06 ERB tags.
STEPS["F06"] = lambda do
  { views: Post.order(:id).pluck(:views), erb_author: Author.find(42).name, erb_fk: Post.find_by(title: "Erb id").author_id == identify("mary") }
end

# F07 DEFAULTS and the ignored template.
STEPS["F07"] = lambda do
  { active: Author.order(:id).pluck(:name, :active), template: Author.where(name: "Template").exists? }
end

# F08 timestamps filled with the load time.
STEPS["F08"] = lambda do
  { authors: Author.order(:id).pluck(:created_at, :updated_at).map { |a| a.map { |t| ts(t) } }.uniq,
    posts: Post.order(:id).pluck(:created_at).map { |t| ts(t) }.uniq, tags_have_none: Tag.column_names.include?("created_at") }
end

# F09 habtm labels: the join rows.
STEPS["F09"] = lambda do
  { join: join_rows, welcome_tags: Post.find(identify("welcome")).tags.order(:id).map(&:name).sort }
end

# F10 accessors by label.
STEPS["F10"] = lambda do
  david = Author.find(identify(:david))
  { david: [david.id, david.name], mary: Author.find(identify("mary")).name, welcome: Post.find(identify(:welcome)).title,
    by_labels: Author.find([identify(:mary), identify(:david)]).map(&:name) }
end

# F11 foreign keys: posts were loaded before their authors, and every reference resolves.
STEPS["F11"] = lambda do
  orphans = ActiveRecord::Base.connection.select_value("SELECT COUNT(*) FROM posts LEFT JOIN authors ON authors.id = posts.author_id WHERE authors.id IS NULL").to_i
  { orphans: orphans, posts: Post.count }
end

# F12 loading again replaces the rows.
STEPS["F12"] = lambda do
  Post.where(id: identify("welcome")).update_all(title: "changed")
  ActiveRecord::FixtureSet.reset_cache
  load_fixtures
  { title: Post.find(identify("welcome")).title, counts: [Author.count, Post.count, Tag.count, Comment.count], join: join_rows.size }
end

# F13 explicit ids and label ids sit together.
STEPS["F13"] = lambda do
  { ids: Post.order(:id).pluck(:id), explicit: Post.find(7).title, erb_id: Author.pluck(:id).sort }
end

# F14 identify is stable and fits the id range.
STEPS["F14"] = lambda do
  ids = %w[a b c david mary welcome].map { |l| identify(l) }
  { in_range: ids.all? { |i| i.positive? && i < 2**30 - 1 }, distinct: ids.uniq.size == ids.size, same: identify(:a) == identify("a") }
end

# F15 rows read back as typed values.
STEPS["F15"] = lambda do
  p = Post.find(identify("welcome"))
  { views: p.views, created: ts(p.created_at), active: Author.find(identify("mary")).active, comments_of_welcome: Comment.where(commentable_type: "Post", commentable_id: p.id).count }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: with_stats(id) { f.call } })
end
