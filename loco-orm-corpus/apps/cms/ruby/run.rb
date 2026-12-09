# Cms, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [cms.01 ..]` prints one {"step","value"} line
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
if path.start_with?("postgres")
  require "active_record/connection_adapters/postgresql_adapter"
else
  require "active_record/connection_adapters/sqlite3_adapter"
  ActiveRecord::ConnectionAdapters::SQLite3Adapter.prepend(SixDigitTimes)
end
ActiveRecord::Base.record_timestamps = false # the workload clock is NOW, never the process clock

require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)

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
  Post.where(site_id: 1).where(DIALECT == :postgres ? "metadata->'featured' = 'true'::jsonb" : "json_extract(metadata, '$.featured') = 1").order(:id).pluck(:slug)
end

# cms.10 json_null_vs_sql_null.
STEPS["cms.10"] = lambda do
  jt = DIALECT == :postgres ? "jsonb_typeof(metadata)" : "json_type(metadata)"
  {
    sql_null: Post.where("metadata IS NULL").count,
    json_null: Post.where("metadata IS NOT NULL AND #{jt} = 'null'").count,
    other: Post.where("metadata IS NOT NULL AND #{jt} <> 'null'").count
  }
end

# cms.11 series_lookup_json.
STEPS["cms.11"] = lambda do
  name_sql, part_sql = if DIALECT == :postgres
    ["metadata->'series'->>'name' = ?", "metadata->'series'->'part'"]
  else
    ["json_extract(metadata, '$.series.name') = ?", "json_extract(metadata, '$.series.part')"]
  end
  Post.where(name_sql, "Counters").order(:id)
      .pluck(:slug, Arel.sql(part_sql)).map { |s, p| { slug: s, part: p } }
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
                    .map { |s, c, b| { site_id: s, count: c, bytes: b.to_i } },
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

# ---------------------------------------------------------------- writes

# Closed error labels for the AR exceptions a unit can raise.
def ar_err(e)
  case e
  when ActiveRecord::RecordNotUnique then { error: "unique_violation" }
  when ActiveRecord::InvalidForeignKey then { error: "foreign_key_violation" }
  when ActiveRecord::StaleObjectError then { error: "stale" }
  when ActiveRecord::NotNullViolation then { error: "not_null_violation" }
  when ActiveRecord::CheckViolation then { error: "check_violation" }
  else raise e
  end
end

# Insert a page, its version 1, and point current_version_id at it (cms.21/22/23/40).
def create_page(site, parent_id, slug, title, body, author)
  slug = nfc(slug)
  parent = parent_id && Page.find(parent_id)
  path = parent ? "#{parent.path}/#{slug}" : "/#{slug}"
  depth = parent ? parent.depth + 1 : 0
  position = (Page.where(site_id: site, parent_id: parent_id).maximum(:position) || 0) + 1
  page = Page.create!(site_id: site, parent_id: parent_id, slug: slug, path: path, path_digest: digest(path),
                      depth: depth, position: position, title: title, status: "draft", author_id: author,
                      template: "default", metadata: {}, created_at: NOW, updated_at: NOW)
  v = PageVersion.create!(page_id: page.id, version_number: 1, title: title, body: body, body_format: "markdown",
                          author_id: author, change_note: nil, created_at: NOW)
  page.update_columns(current_version_id: v.id)
  [page, v]
end

def create_page_unit(parent_id, slug)
  ActiveRecord::Base.transaction do
    page, v = create_page(1, parent_id, slug, "Careers", "# Careers\n", 2)
    { page: { id: page.id, path: page.path, depth: page.depth, position: page.position }, version_id: v.id }
  end
rescue ActiveRecord::ActiveRecordError => e
  ar_err(e)
end

# cms.21 create_page_with_version.
STEPS["cms.21"] = -> { create_page_unit(2, "careers") }
# cms.22 duplicate_child_slug.
STEPS["cms.22"] = -> { create_page_unit(2, "team") }
# cms.23 duplicate_root_slug.
STEPS["cms.23"] = -> { create_page_unit(nil, "home") }

# Edit a page loaded earlier: new version + optimistic update (cms.24/25).
def edit_page(page, title, body, author)
  ActiveRecord::Base.transaction do
    n = PageVersion.where(page_id: page.id).maximum(:version_number)
    v = PageVersion.create!(page_id: page.id, version_number: n + 1, title: title, body: body,
                            body_format: "markdown", author_id: author, change_note: nil, created_at: NOW)
    page.update!(title: title, current_version_id: v.id, updated_at: NOW)
    { version_number: n + 1, lock_version: page.lock_version }
  end
rescue ActiveRecord::ActiveRecordError => e
  ar_err(e)
end

# cms.24 edit_page_new_version.
STEPS["cms.24"] = -> { edit_page(Page.find(2), "About us", "About us, rewritten.\n", 1) }

# cms.25 edit_page_stale.
STEPS["cms.25"] = lambda do
  a = Page.find(2)
  b = Page.find(2)
  { a: edit_page(a, "About us", "About us, rewritten.\n", 1), b: edit_page(b, "About B", "About B.\n", 1) }
end

SUBTREE = <<~SQL
  WITH RECURSIVE t(id, path, depth) AS (
    SELECT id, path, depth FROM pages WHERE id = ?
    UNION ALL SELECT p.id, p.path, p.depth FROM pages p JOIN t ON p.parent_id = t.id)
  SELECT id, path, depth FROM t ORDER BY depth, id
SQL

# Re-parent and/or rename a page; rewrite path, digest and depth of its subtree (cms.26/43).
def relocate(root, new_parent, new_slug, new_position)
  tree = rows(SUBTREE, root)
  _, old_root, old_depth = tree[0]
  page = Page.find(root)
  parent_id = new_parent || page.parent_id
  raise ConflictError if new_parent && tree.any? { |id, _, _| id == new_parent }
  slug = nfc(new_slug || page.slug)
  if parent_id
    pp = Page.find(parent_id)
    new_root = "#{pp.path}/#{slug}"
    new_depth = pp.depth + 1
  else
    new_root = "/#{slug}"
    new_depth = 0
  end
  tree.map do |id, path, depth|
    new = new_root + path[old_root.length..]
    d = depth - old_depth + new_depth
    attrs = { path: new, path_digest: digest(new), depth: d, updated_at: NOW }
    attrs.merge!(parent_id: parent_id, slug: slug, position: new_position || page.position) if id == root
    Page.where(id: id).update_all(attrs)
    { id: id, old: path, new: new, depth: d }
  end
end

class ConflictError < StandardError; end

def add_redirect(from, to)
  Redirect.create!(site_id: 1, from_path: from, from_path_digest: digest(from), to_path: to, status_code: 301,
                   hits: 0, last_hit_at: nil, created_at: NOW, updated_at: NOW)
end

def app_err(e)
  case e
  when ConflictError then { error: "conflict" }
  else raise e
  end
end

# cms.26 move_subtree.
STEPS["cms.26"] = lambda do
  ActiveRecord::Base.transaction do
    moved = relocate(3, 1, nil, 1)
    moved.each { |m| add_redirect(m[:old], m[:new]) }
    { moved: moved.sort_by { |m| m[:new] }.map { |m| { id: m[:id], path: m[:new], depth: m[:depth] } },
      redirects: moved.size }
  end
rescue ConflictError, ActiveRecord::ActiveRecordError => e
  e.is_a?(ConflictError) ? app_err(e) : ar_err(e)
end

# cms.27 move_into_own_subtree.
STEPS["cms.27"] = lambda do
  ActiveRecord::Base.transaction do
    relocate(2, 5, nil, nil)
    nil
  end
rescue ConflictError => e
  app_err(e)
end

# cms.28 delete_page_with_children.
STEPS["cms.28"] = lambda do
  Page.where(id: 2).delete_all
  { deleted: true }
rescue ActiveRecord::ActiveRecordError => e
  ar_err(e)
end

# cms.29 delete_leaf_page_cleanup.
STEPS["cms.29"] = lambda do
  ActiveRecord::Base.transaction do
    taggings = Tagging.where(taggable_type: "Page", taggable_id: 4)
    comments = Comment.where(commentable_type: "Page", commentable_id: 4)
    attachments = Attachment.where(attachable_type: "Page", attachable_id: 4)
    out = { taggings: taggings.count, comments: comments.count, attachments_detached: attachments.count,
            versions: PageVersion.where(page_id: 4).count }
    taggings.order(:id).pluck(:tag_id).each { |t| Tag.where(id: t).update_all("taggings_count = taggings_count - 1") }
    taggings.delete_all
    comments.delete_all
    attachments.update_all(attachable_type: nil, attachable_id: nil, updated_at: NOW)
    Page.where(id: 4).delete_all
    out
  end
end

# One publish pass over due pages and posts (cms.30/31).
def publish_due
  ActiveRecord::Base.transaction do
    [Page, Post].map do |m|
      ids = m.where(status: "scheduled").where("publish_at <= ?", NOW).order(:id).pluck(:id)
      ids.each do |id|
        m.where(id: id).update_all(["status = 'published', published_at = publish_at, publish_at = NULL, updated_at = ?", NOW])
      end
      ids
    end
  end
end

# cms.30 publish_due.
STEPS["cms.30"] = lambda do
  pages, posts = publish_due
  { pages: pages, posts: posts }
end

# cms.43 rename_slug_with_redirects.
STEPS["cms.43"] = lambda do
  ActiveRecord::Base.transaction do
    moved = relocate(2, nil, "about-us", nil)
    repointed = 0
    moved.each do |m|
      repointed += Redirect.where(to_path: m[:old]).update_all(to_path: m[:new], updated_at: NOW)
    end
    moved.each { |m| add_redirect(m[:old], m[:new]) }
    { pages_updated: moved.size, redirects_created: moved.size, redirects_repointed: repointed }
  end
end

# cms.32 schedule_local_time.
STEPS["cms.32"] = lambda do
  require "tzinfo"
  tz = TZInfo::Timezone.get("Europe/Berlin")
  ["2024-10-27T02:30:00", "2025-03-30T02:30:00", "2024-12-24T18:00:00"].map do |local|
    naive = Time.utc(*local.scan(/\d+/).map(&:to_i))
    utc = begin
      tz.local_to_utc(naive, true) # ambiguous: the first (DST) occurrence
    rescue TZInfo::PeriodNotFound
      tz.local_to_utc(naive + 3600) # gap: shifted forward by its length
    end
    Post.where(id: 3).update_all(["status = 'scheduled', publish_at = ?, updated_at = ?", utc, NOW])
    fmt(Post.find(3).publish_at)
  end
end

# cms.33 approve_comment.
STEPS["cms.33"] = lambda do
  ActiveRecord::Base.transaction do
    c = Comment.find(5)
    c.update_columns(status: 1, updated_at: NOW)
    Post.where(id: c.commentable_id).update_all("comments_count = comments_count + 1") if c.commentable_type == "Post"
    { status: Comment.find(5).status, comments_count: Post.find(c.commentable_id).comments_count }
  end
end

# cms.34 mark_spam_bulk.
STEPS["cms.34"] = lambda do
  ActiveRecord::Base.transaction do
    per_post = Comment.where(ip_address: "203.0.113.7", status: 1, commentable_type: "Post").group(:commentable_id)
                      .order(:commentable_id).count
    updated = Comment.where(ip_address: "203.0.113.7", status: [0, 1]).update_all(status: 2, updated_at: NOW)
    per_post.each { |post, n| Post.where(id: post).update_all(["comments_count = comments_count - ?", n]) }
    { updated: updated, posts_touched: per_post.size }
  end
end

# cms.35 delete_comment_thread.
STEPS["cms.35"] = lambda do
  ActiveRecord::Base.transaction do
    post = Comment.find(1).commentable_id
    n = Comment.connection.select_value(
      "WITH RECURSIVE t(id) AS (SELECT id FROM comments WHERE id = 1 " \
      "UNION ALL SELECT c.id FROM comments c JOIN t ON c.parent_id = t.id) SELECT COUNT(*) FROM t"
    )
    Comment.where(id: 1).delete_all
    cnt = Comment.where(commentable_type: "Post", commentable_id: post, status: 1).count
    Post.where(id: post).update_all(["comments_count = ?", cnt])
    { deleted: n, comments_count: Post.find(post).comments_count }
  end
end

def tag_slug(name)
  nfc(nfc(name).downcase).gsub(/\A[[:space:]]+|[[:space:]]+\z/, "").gsub(/[[:space:]]+/, "-")
end

def attach_tag(tag_id, type, id)
  return if Tagging.where(tag_id: tag_id, taggable_type: type, taggable_id: id, context: "tags").exists?
  Tagging.create!(tag_id: tag_id, taggable_type: type, taggable_id: id, context: "tags", created_at: NOW)
  Tag.where(id: tag_id).update_all("taggings_count = taggings_count + 1")
end

# cms.36 tag_find_or_create.
STEPS["cms.36"] = lambda do
  ActiveRecord::Base.transaction do
    ["Rust", "STRASSE", "Straße", "  New   Tag ", "🦀", "İstanbul"].map do |name|
      slug = tag_slug(name)
      tag = Tag.find_by(site_id: 1, slug: slug)
      created = tag.nil?
      tag ||= Tag.create!(site_id: 1, name: nfc(name), slug: slug, taggings_count: 0, created_at: NOW, updated_at: NOW)
      attach_tag(tag.id, "Post", 3)
      { slug: slug, created: created }
    end
  end
end

# cms.38 upload_attachments.
STEPS["cms.38"] = lambda do
  png = Attachment.find(1).thumbnail
  empty_sum = Digest::SHA256.hexdigest("")
  ActiveRecord::Base.transaction do
    [["a.png", "image/png", png, 1], ["empty.txt", "text/plain", "".b, 0], ["none.txt", "text/plain", nil, 0]].map do |name, ct, thumb, size|
      a = Attachment.create!(site_id: 1, attachable_type: "Post", attachable_id: 2, filename: name, content_type: ct,
                             byte_size: size, checksum: empty_sum, thumbnail: thumb, alt_text: nil,
                             created_at: NOW, updated_at: NOW)
      { id: a.id, thumbnail: Attachment.find(a.id).thumbnail&.unpack1("H*") }
    end
  end
end

def sorted_json(v)
  case v
  when Hash then v.keys.sort.to_h { |k| [k, sorted_json(v[k])] }
  when Array then v.map { |e| sorted_json(e) }
  else v
  end
end

# cms.39 update_json_metadata.
STEPS["cms.39"] = lambda do
  ActiveRecord::Base.transaction do
    text = Page.connection.select_value("SELECT metadata FROM pages WHERE id = 1")
    raise ActiveRecord::RecordNotFound, "Couldn't find Page with 'id'=1" if text.nil?
    doc = JSON.parse(text)
    doc["seo"] ||= {}
    doc["seo"]["description"] = "Café & more"
    doc["big"] = 9007199254740993
    doc.delete("nav")
    Page.where(id: 1).update_all(["metadata = ?, updated_at = ?", JSON.generate(sorted_json(doc)), NOW])
    { metadata: JSON.parse(Page.connection.select_value("SELECT metadata FROM pages WHERE id = 1")) }
  end
end

class ValidationError < StandardError; end

# cms.40 savepoint_import_pages.
STEPS["cms.40"] = lambda do
  items = [["intro", "Intro"], ["setup", "Setup"], ["intro", "Intro again"], ["x", "x" * 300], ["faq", "FAQ"]]
  created = []
  errors = []
  ActiveRecord::Base.transaction do
    ActiveRecord::Base.transaction(requires_new: true) do
      items.each_with_index do |(slug, title), i|
        begin
          ActiveRecord::Base.transaction(requires_new: true) do
            raise ValidationError if title.length > 255
            create_page(2, 11, slug, title, "imported\n", 4)
          end
          created << slug
        rescue ValidationError
          errors << { index: i, error: "validation" }
        rescue ActiveRecord::ActiveRecordError => e
          errors << { index: i, error: ar_err(e)[:error] }
        end
      end
    end
  end
  { created: created, errors: errors }
end

# cms.41 deep_savepoints.
STEPS["cms.41"] = lambda do
  mk = ->(k) { Tag.create!(site_id: 1, name: "sp-#{k}", slug: "sp-#{k}", taggings_count: 0, created_at: NOW, updated_at: NOW) }
  ActiveRecord::Base.transaction do
    ActiveRecord::Base.transaction(requires_new: true) do
      mk.(1)
      ActiveRecord::Base.transaction(requires_new: true) do
        mk.(2)
        ActiveRecord::Base.transaction(requires_new: true) do
          mk.(3)
          ActiveRecord::Base.transaction(requires_new: true) do
            mk.(4)
            ActiveRecord::Base.transaction(requires_new: true) do
              mk.(5)
              raise ActiveRecord::Rollback
            end
          end
          raise ActiveRecord::Rollback
        end
      end
    end
    { tags: Tag.where("slug LIKE 'sp-%'").order(:slug).pluck(:slug) }
  end
end

# cms.44 purge_old_versions.
STEPS["cms.44"] = lambda do
  lo = 0
  batches = 0
  deleted = 0
  loop do
    hi = Page.where("id > ?", lo).order(:id).limit(500).pluck(:id).last
    break unless hi
    ActiveRecord::Base.transaction do
      deleted += PageVersion.where("page_id > ? AND page_id <= ?", lo, hi)
                            .where("version_number <= (SELECT MAX(v.version_number) FROM page_versions v WHERE v.page_id = page_versions.page_id) - 2")
                            .where("id NOT IN (SELECT current_version_id FROM pages WHERE current_version_id IS NOT NULL)")
                            .delete_all
    end
    batches += 1
    lo = hi
  end
  { batches: batches, deleted: deleted }
end

# cms.45 export_posts_stream.
STEPS["cms.45"] = lambda do
  last = 0
  rows = 0
  sha = Digest::SHA256.new
  loop do
    batch = Post.where("id > ?", last).order(:id).limit(500).pluck(:id, :slug, :body)
    break if batch.empty?
    batch.each do |id, slug, body|
      sha << "#{id}\t#{slug}\t#{Digest::SHA256.hexdigest(body)}\n"
      rows += 1
    end
    last = batch.last[0]
  end
  { rows: rows, sha256: sha.hexdigest }
end

# Concurrency (CONVENTIONS section 9): N threads, one connection each, released by one barrier.
# D903: retries are generous on SQLite (busy / locked count as retryable), matching the Rust side.
def retryable?(e)
  case e
  when ActiveRecord::Deadlocked, ActiveRecord::SerializationFailure, ActiveRecord::LockWaitTimeout,
       ActiveRecord::StatementTimeout then true
  when ActiveRecord::StatementInvalid then e.message =~ /locked|busy/i ? true : false
  else false
  end
end

def retrying
  attempt = 0
  begin
    yield
  rescue ActiveRecord::ActiveRecordError => e
    raise unless retryable?(e) && attempt < 200
    attempt += 1
    sleep((2 + attempt % 7) / 1000.0)
    retry
  end
end

def together(n)
  mutex = Mutex.new
  cv = ConditionVariable.new
  ready = 0
  threads = (0...n).map do |i|
    Thread.new do
      ActiveRecord::Base.connection_pool.with_connection do
        mutex.synchronize do
          ready += 1
          cv.broadcast if ready == n
          cv.wait(mutex) while ready < n
        end
        yield i
      end
    end
  end
  threads.map(&:value)
end

# cms.31 concurrent_publish_due.
STEPS["cms.31"] = lambda do
  res = together(8) { |_| retrying { publish_due } }
  { published_pages: res.sum { |r| r[0].size }, published_posts: res.sum { |r| r[1].size } }
end

# cms.37 concurrent_tag_create.
STEPS["cms.37"] = lambda do
  targets = [["Post", 1], ["Post", 2], ["Post", 3], ["Post", 4], ["Post", 5], ["Post", 6], ["Post", 8], ["Page", 1]]
  together(8) do |i|
    ty, id = targets[i]
    retrying do
      ActiveRecord::Base.transaction do
        tag = Tag.find_by(site_id: 1, slug: "concurrency")
        unless tag
          begin
            tag = ActiveRecord::Base.transaction(requires_new: true) do
              Tag.create!(site_id: 1, name: "Concurrency", slug: "concurrency", taggings_count: 0, created_at: NOW, updated_at: NOW)
            end
          rescue ActiveRecord::RecordNotUnique
            tag = Tag.find_by!(site_id: 1, slug: "concurrency")
          end
        end
        attach_tag(tag.id, ty, id)
      end
    end
  end
  tag_ids = Tag.where(site_id: 1, slug: "concurrency").pluck(:id)
  { tags_with_slug: tag_ids.size, taggings: Tagging.where(tag_id: tag_ids).count,
    taggings_count: Tag.where(site_id: 1, slug: "concurrency").pick(:taggings_count) }
end

# cms.42 concurrent_redirect_hits.
STEPS["cms.42"] = lambda do
  together(32) do |_|
    10.times do
      retrying { Redirect.where(id: 7).update_all(["hits = hits + 1, last_hit_at = ?", NOW]) }
    end
  end
  { hits: Redirect.find(7).hits }
end

STEPS.sort_by { |id, _| id }.each do |id, f| # numeric order, as the Rust ALL table
  next unless wanted.empty? || wanted.include?(id)
  # A missing anchor (S.rows.empty) is the typed not-found value, as in the Rust runner.
  value = begin
    f.call
  rescue ActiveRecord::RecordNotFound
    { error: "not_found" }
  end
  puts JSON.generate({ step: id, value: value })
end
