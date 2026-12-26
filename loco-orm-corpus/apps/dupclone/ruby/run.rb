# dupclone, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [D01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "active_support/testing/time_helpers"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc
include ActiveSupport::Testing::TimeHelpers
NOW = Time.utc(2026, 3, 1, 12, 0, 0)
travel_to NOW

class Article < ActiveRecord::Base
  self.inheritance_column = "kind"
  has_many :comments
  validates :slug, uniqueness: true
  cattr_accessor :hook, default: false

  def initialize_dup(other)
    super
    if self.class.hook
      self.slug = "#{other.slug}-copy"
      self.title = "Copy of #{other.title}"
    end
  end
end

class FeaturedArticle < Article
end

class Comment < ActiveRecord::Base
  belongs_to :article
end

def iso(t) = t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
def view(a)
  { "id" => a.id, "kind" => a.kind, "title" => a.title, "slug" => a.slug, "body" => a.body, "views" => a.views,
    "lock" => a.lock_version, "created" => iso(a.created_at), "updated" => iso(a.updated_at), "persisted" => a.persisted? }
end
def na(why) = { "n_a" => why }
def raw(id) = Article.connection.select_rows("select kind, title, slug, views, lock_version from articles where id = #{id}").first

STEPS = {}

# D01 dup: a new record, no id, timestamps and lock version cleared, the rest copied.
STEPS["D01"] = lambda do
  orig = Article.find(1)
  d = orig.dup
  v = view(d)
  v["new_record"] = d.new_record?
  v["equal"] = d == orig
  v["class"] = d.class.name
  v["orig_untouched"] = view(orig)["id"]
  v
end

# D02 clone: the same record again, same id, persisted.
STEPS["D02"] = lambda do
  orig = Article.find(1)
  c = orig.clone
  v = view(c)
  v["equal"] = c == orig
  v["new_record"] = c.new_record?
  v["class"] = c.class.name
  v
end

# D03 clone shares its attributes with the original (a Ruby aliasing a typed value cannot have).
STEPS["D03"] = lambda do
  orig = Article.find(1)
  c = orig.clone
  c.title = "changed through the clone"
  aliased = orig.title == "changed through the clone"
  d = orig.dup
  d.title = "changed through the dup"
  dup_aliased = orig.title == "changed through the dup"
  aliased && !dup_aliased ? na("a clone shares its attribute hash with the original; Rust records are values, so a copy never aliases") : { "error" => "unexpected", "aliased" => aliased, "dup_aliased" => dup_aliased }
end

# D04 dup with unsaved changes: the dup holds them and is dirty against the column defaults.
STEPS["D04"] = lambda do
  orig = Article.find(1)
  orig.title = "unsaved"
  orig.views = 99
  d = orig.dup
  { "title" => d.title, "views" => d.views, "changed" => d.changed.sort, "title_change" => d.title_change,
    "views_change" => d.views_change, "orig_changed" => orig.changed.sort, "orig_title_was" => orig.title_was }
end

# D05 initialize_dup hooks.
STEPS["D05"] = lambda do
  Article.hook = true
  d = Article.find(1).dup
  v = { "slug" => d.slug, "title" => d.title, "changed" => d.changed.sort, "new_record" => d.new_record? }
  Article.hook = false
  v
end

# D06 saving a dup.
STEPS["D06"] = lambda do
  n0 = Article.count
  orig = Article.find(1)
  d = orig.dup
  plain_saved = d.save
  errors = d.errors.details.flat_map { |a, ds| ds.map { |x| [a.to_s, x[:error].to_s] } }
  count_after_fail = Article.count
  Article.hook = true
  h = orig.dup
  saved = h.save
  Article.hook = false
  { "plain_saved" => plain_saved, "errors" => errors, "count_after_fail" => count_after_fail - n0,
    "hook_saved" => saved, "saved_id_new" => h.id != orig.id, "created" => iso(h.created_at), "updated" => iso(h.updated_at),
    "lock" => h.lock_version, "new_record" => h.new_record?, "persisted" => h.persisted?, "count" => Article.count - n0,
    "comments_orig" => orig.comments.count, "comments_dup" => h.comments.count, "raw" => raw(h.id).map { |x| x.is_a?(String) ? x : x } }
end

# D07 an STI record dups as its own class and keeps its kind.
STEPS["D07"] = lambda do
  f = Article.find(2)
  d = f.dup
  d.slug = "beta-copy"
  d.save!
  { "orig_class" => f.class.name, "dup_class" => d.class.name, "kind" => d.kind, "raw" => raw(d.id) }
end

# D08 becomes: the same row as another class; becomes! also writes the kind.
STEPS["D08"] = lambda do
  f = Article.find(2)
  a = f.becomes(Article)
  v = { "class" => a.class.name, "id" => a.id, "persisted" => a.persisted?, "kind" => a.kind }
  nil_row = Article.find(1)
  as_featured = nil_row.becomes(FeaturedArticle)
  v["null_kind"] = as_featured.kind.nil? ? na("a FeaturedArticle holds a Kind, never NULL: becoming it from a row with no kind is an error in Rust") : as_featured.kind
  v["shared"] = begin
    as_featured.title = "via becomes"
    nil_row.title == "via becomes" ? na("becomes shares the attribute hash; a typed record has no shared state") : false
  end
  b = Article.find(1).becomes!(FeaturedArticle)
  v["bang_kind"] = b.kind
  v["bang_kind_change"] = b.kind_change
  b.save!
  v["raw_kind"] = raw(1)[0]
  v["after_save_lock"] = b.lock_version
  v
end

# D09 dup of a destroyed record, and of a dup.
STEPS["D09"] = lambda do
  x = Article.create!(title: "gone", slug: "gone")
  x.destroy
  d = x.dup
  dd = d.dup
  { "destroyed_dup_new" => d.new_record?, "destroyed_dup_frozen" => d.frozen?, "dup_of_dup_new" => dd.new_record?,
    "dup_id" => d.id, "orig_frozen" => x.frozen?, "title" => dd.title }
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
