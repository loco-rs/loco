# Newsroom, ActiveRecord side (KPI 16 workload). Loco's migrations own the schema.
require "active_record"
require "json"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres

class Section < ActiveRecord::Base
  has_many :articles
end
class Author < ActiveRecord::Base
  has_many :articles
end
class Article < ActiveRecord::Base
  belongs_to :section
  belongs_to :author
  has_many :revisions
end
class Revision < ActiveRecord::Base
  belongs_to :article
end
class Tag < ActiveRecord::Base; end
class Tagging < ActiveRecord::Base
  self.primary_key = %i[article_id tag_id]
  belongs_to :article
  belongs_to :tag
end

# SQLite stores timestamps as text with 6 fractional digits; AR drops a zero usec when binding,
# so a bare Time compares wrongly at exactly NOW. Bind the stored text form.
NOW_S = NOW.strftime("%Y-%m-%d %H:%M:%S.%6N")

def ts(t)
  t.nil? ? nil : t.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::CheckViolation then "check_violation"
  when ActiveRecord::StaleObjectError then "stale"
  when ActiveRecord::RecordNotFound then "not_found"
  else "#{e.class}:#{e.message}"
  end
end

def published
  Article.where(status: "published").where("published_at <= ?", NOW_S)
end

STEPS = {}

STEPS["N01"] = lambda do
  counts = published.joins(:section).group("sections.name").count
  Section.order(:name).map { |s| { section: s.name, published: counts[s.name] || 0 } }
end

STEPS["N02"] = lambda do
  due = Article.where(status: "scheduled").where("publish_at <= ?", NOW_S).order(:publish_at, :id)
  later = Article.where(status: "scheduled").where("publish_at > ?", NOW_S).order(:id)
  { due: due.map { |a| [a.id, ts(a.publish_at)] }, waiting: later.map(&:id) }
end

def front_page
  published.joins(:author).order(Arel.sql("articles.published_at IS NULL"), Arel.sql("articles.published_at DESC"), "articles.id")
           .limit(5).pluck("articles.id", "articles.title", "authors.name", "articles.published_at")
           .map { |i, t, a, p| { id: i, title: t, by: a, at: ts(p) } }
end

STEPS["N03"] = -> { front_page }

def cloud(section)
  q = Tagging.joins(:tag, :article).where(articles: { status: "published" }).where("articles.published_at <= ?", NOW_S)
  q = q.where(articles: { section_id: section }) if section
  rows = q.group("tags.name").having("COUNT(*) >= 1").order(Arel.sql("COUNT(*) DESC"), "tags.name")
          .pluck("tags.name", Arel.sql("COUNT(*)"))
  counts = rows.map(&:last)
  min, max = counts.min || 0, counts.max || 0
  rows.map do |t, n|
    w = max == min ? 3 : 1 + (4 * (n - min)) / (max - min)
    { tag: t, n: n, weight: w }
  end
end

STEPS["N04"] = -> { cloud(nil) }
STEPS["N05"] = -> { cloud(3) }

STEPS["N06"] = lambda do
  rows = Article.joins(:author).where(status: "published").group("authors.name").count
  busy = rows.select { |_, n| n >= 2 }.sort_by { |name, n| [-n, name] }.map { |name, n| [name, n] }
  { all: Author.order(:name).map { |a| [a.name, rows[a.name] || 0] }, busy: busy }
end

STEPS["N07"] = lambda do
  q = Article.where(status: "published").order(Arel.sql("published_at IS NULL"), Arel.sql("published_at DESC"), :id)
  total = q.count
  { page2: q.offset(3).limit(3).map(&:id), total_items: total, total_pages: (total + 2) / 3,
    past_end: q.offset(24).limit(3).to_a.size, past_end_total: total }
end

def search(q)
  if IS_PG
    sql = "SELECT id, ts_rank(search_vector, query)::float8 AS rank " \
          "FROM articles, websearch_to_tsquery('english', #{ActiveRecord::Base.connection.quote(q)}) AS query " \
          "WHERE search_vector @@ query AND status = 'published' " \
          "ORDER BY ts_rank(search_vector, query) DESC, id"
    ActiveRecord::Base.connection.select_rows(sql).map { |i, r| [i.to_i, format("%.4f", r.to_f)] }
  else
    terms = q.start_with?('"') && q.end_with?('"') && q.length > 1 ? [q[1..-2]] : q.split
    rel = Article.where(status: "published")
    terms.each do |t|
      pat = "%#{Article.sanitize_sql_like(t, "\\")}%"
      rel = rel.where("title LIKE ? ESCAPE '\\' OR body LIKE ? ESCAPE '\\'", pat, pat)
    end
    rel.order(:id).map { |a| [a.id] }
  end
end

STEPS["N08"] = -> { { "election" => search("election"), "database" => search("database") } }
STEPS["N09"] = -> { { "database fast" => search("database fast"), "climate deal" => search("climate deal") } }
STEPS["N10"] = -> { { "phrase" => search('"full text"'), "none" => search("zeppelin") } }

STEPS["N11"] = lambda do
  Revision.where(article_id: 1).order(:number).map { |r| { n: r.number, diff: r.diff, at: ts(r.created_at) } }
end

STEPS["N12"] = lambda do
  expr = IS_PG ? "diff #>> '{status,to}'" : "json_extract(diff, '$.status.to')"
  has = Revision.where("#{expr} IS NOT NULL").order(:id).map(&:id)
  contains = if IS_PG
               Revision.where("diff @> ?::jsonb", { status: { to: "published" } }.to_json).order(:id).map(&:id)
             else
               "unsupported"
             end
  { has_status: has, contains: contains }
end

STEPS["N13"] = lambda do
  attempt = lambda do |attrs|
    ActiveRecord::Base.transaction(requires_new: true) { Article.create!(attrs) }
    nil
  rescue StandardError => e
    label(e)
  end
  base = { section_id: 1, author_id: 1, title: "x", body: "x", views: 0, revision_no: 0 }
  dup = attempt.call(base.merge(slug: "election-results", status: "draft"))
  bad = attempt.call(base.merge(slug: "bogus", status: "live"))
  fk = begin
    Section.find(1).destroy!
    nil
  rescue StandardError => e
    label(e)
  end
  { dup_slug: dup, bad_status: bad, delete_section: fk, articles: Article.count }
end

def diff_of(old, new)
  old.sort.each_with_object({}) { |(k, v), m| m[k] = { "from" => v, "to" => new[k] } if v != new[k] }
end

def edit(id, title, body)
  ActiveRecord::Base.transaction do
    a = Article.find(id)
    d = diff_of({ "title" => a.title, "body" => a.body }, { "title" => title, "body" => body })
    next({ revision: nil }) if d.empty?
    n = a.revision_no + 1
    Revision.create!(article_id: a.id, number: n, diff: d, created_at: NOW)
    a.update!(title: title, body: body, revision_no: n)
    { revision: n, diff: d }
  end
rescue StandardError => e
  { error: label(e) }
end

STEPS["N14"] = lambda do
  t = "A database written in Rust, benchmarked"
  b = "The new database engine is written in Rust; published benchmarks show fast queries and safe concurrency."
  first = edit(4, t, b)
  again = edit(4, t, b)
  { first: first, again: again, revisions: Revision.where(article_id: 4).count }
end

STEPS["N15"] = -> { { "benchmarks" => search("benchmarks"), "rust" => search("rust") } }

STEPS["N16"] = lambda do
  run = lambda do
    ActiveRecord::Base.transaction do
      Article.where(status: "scheduled").where("publish_at <= ?", NOW_S)
             .update_all(status: "published", published_at: Arel.sql("publish_at"))
    end
  end
  first = run.call
  second = run.call
  rows = Article.where(id: [9, 10, 11]).order(:id).map { |a| [a.id, a.status, ts(a.published_at)] }
  { first: first, second: second, rows: rows }
end

STEPS["N17"] = -> { { front: front_page, cloud: cloud(nil) } }

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
