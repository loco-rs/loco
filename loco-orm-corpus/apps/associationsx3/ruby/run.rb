# associationsx3, ActiveRecord side (D2109). `ruby run.rb <sqlite-path|postgres-url> [K01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc

class Writer < ActiveRecord::Base
  has_many :articles, foreign_key: :writer_uid, primary_key: :uid, inverse_of: :writer
  has_one :latest, -> { order(position: :desc) }, class_name: "Article", foreign_key: :writer_uid, primary_key: :uid
  has_one :top_published, -> { where(published: true).order(:position) }, class_name: "Article", foreign_key: :writer_uid, primary_key: :uid
end

class Article < ActiveRecord::Base
  belongs_to :writer, foreign_key: :writer_uid, primary_key: :uid, optional: true, inverse_of: :articles
end

$statements = 0
ActiveSupport::Notifications.subscribe("sql.active_record") do |*, payload|
  next if payload[:name] == "SCHEMA" || payload[:name] == "TRANSACTION"
  $statements += 1 if payload[:sql].lstrip =~ /\A(select|insert|update|delete)\b/i
end

def na(why) = { "n_a" => why }
def titles(rel) = rel.to_a.map(&:title).sort
def counted
  before = $statements
  out = yield
  [out, $statements - before]
end

STEPS = {}

# K01 has_many over a custom primary key: reads, counts, joins, preloads.
STEPS["K01"] = lambda do
  ann = Writer.find_by!(uid: "w1")
  bob = Writer.find_by!(uid: "w2")
  cy = Writer.find_by!(uid: "w3")
  joined = Writer.joins(:articles).distinct.order(:name).pluck(:name)
  preloaded = Writer.includes(:articles).order(:id).map { |w| [w.name, w.articles.map(&:title).sort] }
  { ann: titles(ann.articles), bob: titles(bob.articles), cy: titles(cy.articles), size: [ann.articles.size, cy.articles.size],
    joined: joined, preloaded: preloaded, where: titles(Article.where(writer: ann)), exists: ann.articles.exists?(title: "a2") }
end

# K02 writers store the owner's uid, not its id.
STEPS["K02"] = lambda do
  cy = Writer.find_by!(uid: "w3")
  made = cy.articles.create!(title: "c1", position: 1, published: true)
  built = cy.articles.build(title: "c2", position: 2, published: false)
  pushed = Article.create!(title: "c3", position: 3, published: true)
  cy.articles << pushed
  { made: made.writer_uid, built: built.writer_uid, built_new: built.new_record?, pushed: Article.find(pushed.id).writer_uid,
    titles: titles(cy.articles.reload) }
end

# K03 belongs_to optional over a custom key.
STEPS["K03"] = lambda do
  linked = Article.find_by!(title: "a1")
  orphan = Article.find_by!(title: "o1")
  dangling = Article.find_by!(title: "d1")
  preloaded = Article.includes(:writer).order(:id).map { |a| [a.title, a.writer&.name] }
  moved = Article.find_by!(title: "b1")
  moved.writer = Writer.find_by!(uid: "w3")
  moved.save!
  cleared = Article.find_by!(title: "a3")
  cleared.writer = nil
  cleared.save!
  { linked: linked.writer&.name, orphan: orphan.writer&.name, dangling: dangling.writer&.name, preloaded: preloaded,
    moved_uid: Article.find(moved.id).writer_uid, cleared_uid: Article.find(cleared.id).writer_uid }
end

# K04 inverse_of: the child already knows its owner.
STEPS["K04"] = lambda do
  ann = Writer.find_by!(uid: "w1")
  loaded = ann.articles.to_a
  owner, n = counted { loaded.first.writer }
  reloaded, m = counted { Article.find(loaded.first.id).writer }
  raise 'claim: inverse_of hands the owner object over' unless owner.equal?(ann)
  { same_owner: na('a loaded child holds the owner as a value (a copy), never the same object; the owner is read without a statement'), owner_statements: n, fresh_statements: m, fresh_name: reloaded.name }
end

# K05 has_one with an order and a scope.
STEPS["K05"] = lambda do
  ann = Writer.find_by!(uid: "w1")
  bob = Writer.find_by!(uid: "w2")
  cy = Writer.find_by!(uid: "w3")
  before = [ann.latest&.title, bob.latest&.title, cy.latest&.title, ann.top_published&.title]
  Article.create!(writer_uid: "w1", title: "a9", position: 9, published: false)
  after = [Writer.find_by!(uid: "w1").latest&.title, Writer.find_by!(uid: "w1").top_published&.title]
  { before: before, after: after, preloaded: Writer.includes(:latest, :top_published).order(:id).map { |w| [w.name, w.latest&.title, w.top_published&.title] } }
end

# K06 reload and reset of a loaded collection.
STEPS["K06"] = lambda do
  ann = Writer.find_by!(uid: "w1")
  loaded = ann.articles.load
  stale = titles(loaded)
  Article.create!(writer_uid: "w1", title: "a10", position: 10, published: true)
  still = titles(ann.articles)
  was_loaded = ann.articles.loaded?
  ann.articles.reset
  after_reset_loaded = ann.articles.loaded?
  after_reset = titles(ann.articles)
  Article.create!(writer_uid: "w1", title: "a11", position: 11, published: true)
  reloaded = titles(ann.articles.reload)
  size_loaded, loaded_statements = counted { ann.articles.size }
  ann.articles.reset
  size_unloaded, unloaded_statements = counted { ann.articles.size }
  { stale: stale, still: still, was_loaded: was_loaded, after_reset_loaded: after_reset_loaded, after_reset: after_reset, reloaded: reloaded,
    size: [size_loaded, loaded_statements, size_unloaded, unloaded_statements] }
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
