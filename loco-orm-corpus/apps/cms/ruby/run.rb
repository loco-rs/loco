# Cms, ActiveRecord side. `ruby run.rb <sqlite-path> [cms.01 ..]` prints one {"step","value"} line
# per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "digest"
require "set"
require "monitor"

path, *wanted = ARGV

# D900: AR writes whole-second timestamps without a fraction ("2024-10-27 01:30:00"); gen.rs and
# Loco write six digits. Pin the adapter to the six-digit text form so table dumps compare.
module SixDigitTimes
  def quoted_date(value)
    if value.respond_to?(:usec)
      "#{value.getutc.strftime("%Y-%m-%d %H:%M:%S")}.#{format("%06d", value.usec)}"
    else
      super
    end
  end
end
require "active_record/connection_adapters/sqlite3_adapter"
ActiveRecord::ConnectionAdapters::SQLite3Adapter.prepend(SixDigitTimes)
ActiveRecord::Base.record_timestamps = false # the workload clock is NOW, never the process clock

ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: path, pool: 40, timeout: 5000)
ActiveRecord::Base.connection.execute("PRAGMA foreign_keys = ON")

NOW = Time.utc(2024, 10, 27, 1, 30, 0)

class Site < ActiveRecord::Base; end
class Author < ActiveRecord::Base; end
class Page < ActiveRecord::Base
  self.locking_column = :lock_version
  has_many :versions, class_name: "PageVersion", foreign_key: :page_id
end
class PageVersion < ActiveRecord::Base; end
class Post < ActiveRecord::Base
  self.locking_column = :lock_version
end
class Comment < ActiveRecord::Base; end
class Tag < ActiveRecord::Base; end
class Tagging < ActiveRecord::Base; end
class Attachment < ActiveRecord::Base; end
class Redirect < ActiveRecord::Base; end

STEPS = {}

def fmt(t)
  t&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

def nfc(s)
  s.unicode_normalize(:nfc)
end

def digest(s)
  Digest::SHA256.hexdigest(nfc(s))
end

def like_escape(s)
  s.gsub("\\", "\\\\\\\\").gsub("%", "\\%").gsub("_", "\\_")
end

def page_json(p)
  { id: p.id, path: p.path, title: p.title }
end

def text_digest(s)
  { chars: s.length, sha256: Digest::SHA256.hexdigest(s) }
end

def rows(sql, *binds)
  ActiveRecord::Base.connection.select_rows(ActiveRecord::Base.sanitize_sql_array([sql, *binds]))
end

def parse_json(s)
  JSON.parse(s, allow_nan: false)
rescue StandardError
  nil
end

# cms.01 page_by_path.
STEPS["cms.01"] = lambda do
  ["/about/team", "/café", "/café", "/About/Team", "/about/team/", "/nope"].map do |input|
    p = Page.where(site_id: 1, path_digest: digest(input), status: "published").first
    p ? page_json(p) : { error: "not_found" }
  end
end

def breadcrumb(id)
  Page.find_by_sql([<<~SQL, id]).map { |p| page_json(p) }
    WITH RECURSIVE anc(id, parent_id, path, title, depth) AS (
      SELECT id, parent_id, path, title, depth FROM pages WHERE id = ?
      UNION ALL
      SELECT p.id, p.parent_id, p.path, p.title, p.depth FROM pages p JOIN anc a ON p.id = a.parent_id)
    SELECT id, path, title FROM anc ORDER BY depth ASC, id ASC
  SQL
end

# cms.02 breadcrumbs.
STEPS["cms.02"] = lambda do
  p5 = breadcrumb(5)
  p149 = breadcrumb(149)
  {
    p5: p5,
    p149: p149.empty? ? { error: "not_found" } : { count: p149.size, first: p149.first, last: p149.last }
  }
end

# cms.03 subtree.
STEPS["cms.03"] = lambda do
  page = Page.find(2)
  Page.where(site_id: page.site_id).where("path LIKE ? ESCAPE '\\'", "#{like_escape(page.path)}/%")
      .order(:path, :id).map { |p| { path: p.path, depth: p.depth, status: p.status } }
end

# cms.04 navigation_tree.
STEPS["cms.04"] = lambda do
  nav = ->(p) { parse_json(p.metadata.is_a?(String) ? p.metadata : p.metadata.to_json).then { |m| !(m.is_a?(Hash) && m["nav"] == false) } }
  levels = []
  levels << Page.where(site_id: 1, parent_id: nil, status: "published").order(:position, :id).to_a.select(&nav)
  2.times do
    ids = levels.last.map(&:id)
    levels << (ids.empty? ? [] : Page.where(site_id: 1, parent_id: ids, status: "published").order(:position, :id).to_a.select(&nav))
  end
  build = lambda do |depth, parent|
    levels[depth].select { |p| p.parent_id == parent }.map do |p|
      { title: p.title, path: p.path, children: depth + 1 < levels.size ? build.call(depth + 1, p.id) : [] }
    end
  end
  build.call(0, nil)
end

# cms.05 post_index_with_tags.
STEPS["cms.05"] = lambda do
  scope = Post.where(site_id: 1, status: "published")
  total = scope.count
  posts = scope.order(published_at: :desc, id: :desc).limit(10).offset(0).to_a
  names = Author.where(id: posts.map(&:author_id).compact).pluck(:id, :display_name).to_h
  tags = Hash.new { |h, k| h[k] = [] }
  Tagging.joins("JOIN tags t ON t.id = taggings.tag_id")
         .where(taggable_type: "Post", context: "tags", taggable_id: posts.map(&:id))
         .order("t.slug", "t.id").pluck(:taggable_id, "t.slug").each { |pid, slug| tags[pid] << slug }
  {
    total: total,
    items: posts.map do |p|
      { slug: p.slug, title: p.title, author: p.author_id && names[p.author_id],
        published_at: fmt(p.published_at), tags: tags[p.id] }
    end
  }
end

# cms.06 comment_thread.
STEPS["cms.06"] = lambda do
  list = Comment.where(commentable_type: "Post", commentable_id: 1, status: 1).order(:created_at, :id).to_a
  build = lambda do |parent|
    list.select { |c| c.parent_id == parent }.map do |c|
      { id: c.id, author_name: c.author_name, replies: build.call(c.id) }
    end
  end
  build.call(nil)
end

# cms.07 tagged_items.
STEPS["cms.07"] = lambda do
  tag = Tag.find_by!(site_id: 1, slug: "rust")
  ids = ->(type) { Tagging.where(tag_id: tag.id, taggable_type: type).pluck(:taggable_id) }
  {
    posts: Post.where(id: ids.call("Post")).order(:id).pluck(:slug),
    pages: Page.where(id: ids.call("Page")).order(:id).pluck(:path),
    attachments: Attachment.where(id: ids.call("Attachment")).order(:id).pluck(:filename)
  }
end

# cms.08 tag_cloud.
STEPS["cms.08"] = lambda do
  Tag.where(site_id: 1).where("taggings_count > 0").order(taggings_count: :desc, slug: :asc, id: :asc)
     .map { |t| { slug: t.slug, count: t.taggings_count } }
end

# cms.09 featured_posts_json.
STEPS["cms.09"] = lambda do
  Post.where(site_id: 1).where("json_extract(metadata, '$.featured') = 1").order(:id).pluck(:slug)
end

# cms.10 json_null_vs_sql_null.
STEPS["cms.10"] = lambda do
  {
    sql_null: Post.where("metadata IS NULL").count,
    json_null: Post.where("metadata IS NOT NULL AND json_type(metadata) = 'null'").count,
    other: Post.where("metadata IS NOT NULL AND json_type(metadata) <> 'null'").count
  }
end

# cms.11 series_lookup_json.
STEPS["cms.11"] = lambda do
  Post.where("json_extract(metadata, '$.series.name') = ?", "Counters").order(:id)
      .pluck(:slug, Arel.sql("json_extract(metadata, '$.series.part')")).map { |s, p| { slug: s, part: p } }
end

# cms.12 version_history_digest.
STEPS["cms.12"] = lambda do
  PageVersion.where(page_id: 12).order(:version_number).map do |v|
    { version_number: v.version_number, title: v.title, body: text_digest(v.body) }
  end
end

# cms.13 moderation_queue.
STEPS["cms.13"] = lambda do
  rows(<<~SQL, 1, 1).map { |id, on, title, name| { id: id, on: on, title: title, author_name: name } }
    SELECT c.id, c.commentable_type, COALESCE(p.title, pg.title), c.author_name FROM comments c
    LEFT JOIN posts p ON c.commentable_type = 'Post' AND p.id = c.commentable_id AND p.site_id = ?
    LEFT JOIN pages pg ON c.commentable_type = 'Page' AND pg.id = c.commentable_id AND pg.site_id = ?
    WHERE c.status = 0 AND (p.id IS NOT NULL OR pg.id IS NOT NULL)
    ORDER BY c.created_at, c.id LIMIT 20
  SQL
end

# cms.14 attachment_search_like.
STEPS["cms.14"] = lambda do
  Attachment.where(site_id: 1).where("filename LIKE ? ESCAPE '\\'", "%#{like_escape("100%_")}%").order(:id).pluck(:filename)
end

# cms.15 attachment_blobs.
STEPS["cms.15"] = lambda do
  Attachment.where(id: [1, 2, 3, 4, 5]).order(:id).map { |a| { id: a.id, thumbnail: a.thumbnail&.unpack1("H*") } }
end

# cms.16 orphan_attachment_bytes.
STEPS["cms.16"] = lambda do
  orphans = Attachment.where(attachable_type: nil)
  {
    by_site: orphans.group(:site_id).order(:site_id).pluck(:site_id, Arel.sql("COUNT(*)"), Arel.sql("COALESCE(SUM(byte_size), 0)"))
                    .map { |s, c, b| { site_id: s, count: c, bytes: b } },
    total_bytes: orphans.sum(:byte_size)
  }
end

# cms.17 resolve_redirects.
STEPS["cms.17"] = lambda do
  ["/a", "/old-about", "/loop1", "/none"].map do |input|
    cur = nfc(input)
    seen = Set[cur]
    codes = []
    result = nil
    while codes.size < 5
      hit = Redirect.where(site_id: 1, from_path_digest: digest(cur)).first
      if hit.nil?
        result = { error: "not_found" } if codes.empty?
        break
      end
      codes << hit.status_code
      cur = nfc(hit.to_path)
      unless seen.add?(cur)
        result = { error: "conflict" }
        break
      end
    end
    result || { final: cur, hops: codes.size, status_codes: codes }
  end
end

# cms.18 top_posts_per_author.
STEPS["cms.18"] = lambda do
  rows(<<~SQL, 1).map { |a, s, v, r| { author_id: a, slug: s, view_count: v, rank: r } }
    SELECT author_id, slug, view_count, rn FROM (
      SELECT author_id, slug, view_count, id,
             ROW_NUMBER() OVER (PARTITION BY author_id ORDER BY view_count DESC, id) AS rn
      FROM posts WHERE site_id = ? AND status = 'published' AND author_id IS NOT NULL)
    WHERE rn <= 2 ORDER BY author_id, rn
  SQL
end

# cms.19 due_for_publishing.
STEPS["cms.19"] = lambda do
  {
    pages: Page.where(status: "scheduled").where("publish_at <= ?", NOW).order(:publish_at, :id).pluck(:id),
    posts: Post.where(status: "scheduled").where("publish_at <= ?", NOW).order(:publish_at, :id).pluck(:id)
  }
end

# cms.20 page_children_counts.
STEPS["cms.20"] = lambda do
  Page.where(site_id: 1).joins("LEFT JOIN pages c ON c.parent_id = pages.id").group("pages.id", "pages.path")
      .having("COUNT(c.id) > 0").order(Arel.sql("COUNT(c.id) DESC"), "pages.path", "pages.id")
      .pluck("pages.path", Arel.sql("COUNT(c.id)")).map { |p, c| { path: p, children: c } }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
