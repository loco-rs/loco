# Social, Rails side. `ruby run.rb <sqlite-path> [steps..]` prints one {"step","value"} line per step.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
IS_PG = DIALECT == :postgres
ActiveRecord::Base.connection.execute("PRAGMA busy_timeout = 5000") unless IS_PG

class User < ActiveRecord::Base; end

VIEWER = 1
STEPS = {}

STEPS["01"] = lambda do
  %w[bob_99 BOB_99 Bob_99 bob_9 nobody].map do |input|
    u = User.where("lower(username) = lower(?)", input).first
    if u.nil?
      { "error" => "not_found" }
    else
      n = ActiveRecord::Base.connection.select_value(
        "SELECT COUNT(*) FROM follows WHERE follower_id = #{VIEWER} AND followee_id = #{u.id} AND status = 'accepted'"
      )
      { "username" => u.username, "followers_count" => u.followers_count,
        "following_count" => u.following_count, "posts_count" => u.posts_count,
        "followed_by_viewer" => n.to_i > 0 }
    end
  end
end


NOW = "2025-07-01 00:00:00.000000"
ISO = IS_PG ? "to_char(p.created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD\"T\"HH24:MI:SS.US\"Z\"')" : "replace(p.created_at, ' ', 'T') || 'Z'"

PT = IS_PG ? 'true' : '1'
PF = IS_PG ? 'false' : '0'

def tfix(rows)
  rows.map { |r| r.map { |x| x.is_a?(Time) ? x.utc.strftime("%Y-%m-%d %H:%M:%S.%6N") : x } }
end

def q(sql, *binds)
  tfix(ActiveRecord::Base.connection.select_rows(ActiveRecord::Base.sanitize_sql_array([sql, *binds])))
end

def vis(p, v)
  "(#{p}.deleted_at IS NULL " \
  "AND NOT EXISTS (SELECT 1 FROM users a WHERE a.id = #{p}.author_id AND a.suspended_at IS NOT NULL) " \
  "AND NOT EXISTS (SELECT 1 FROM blocks b WHERE (b.blocker_id = #{v} AND b.blocked_id = #{p}.author_id) " \
  "OR (b.blocker_id = #{p}.author_id AND b.blocked_id = #{v})) " \
  "AND ((#{p}.visibility = 0 AND NOT EXISTS (SELECT 1 FROM users a WHERE a.id = #{p}.author_id AND a.private = #{PT})) " \
  "OR #{p}.author_id = #{v} " \
  "OR (#{p}.visibility IN (0, 1) AND EXISTS (SELECT 1 FROM follows f WHERE f.follower_id = #{v} " \
  "AND f.followee_id = #{p}.author_id AND f.status = 'accepted')) " \
  "OR EXISTS (SELECT 1 FROM mentions m WHERE m.post_id = #{p}.id AND m.user_id = #{v})))"
end

def vis_full(p, v)
  "(#{vis(p, v)} AND (#{p}.repost_of_id IS NULL OR EXISTS (SELECT 1 FROM posts rq WHERE rq.id = #{p}.repost_of_id AND #{vis('rq', v)})))"
end

def not_muted(p, v)
  "NOT EXISTS (SELECT 1 FROM mutes mu WHERE mu.user_id = #{v} AND mu.muted_user_id = #{p}.author_id " \
  "AND (mu.expires_at IS NULL OR mu.expires_at > '#{NOW}'))"
end

def post_json(r)
  { "id" => r[0], "author" => r[1], "body" => r[2], "created_at" => r[3] }
end

def post_by_id(id)
  r = q("SELECT p.id, u.username, p.body, #{ISO} FROM posts p JOIN users u ON u.id = p.author_id WHERE p.id = ?", id).first
  r && post_json(r)
end

def home_page(v, limit, cursor)
  cur = cursor ? " AND (t.created_at < ? OR (t.created_at = ? AND t.post_id < ?))" : ""
  binds = cursor ? [cursor[0], cursor[0], cursor[1]] : []
  sql = "SELECT p.id, u.username, p.body, #{ISO}, p.repost_of_id, p.quote_of_id, p.likes_count, " \
        "(CASE WHEN EXISTS (SELECT 1 FROM likes l WHERE l.user_id = #{v} AND l.post_id = p.id) THEN 1 ELSE 0 END) " \
        "+ 2 * (CASE WHEN EXISTS (SELECT 1 FROM posts rp WHERE rp.author_id = #{v} AND rp.repost_of_id = p.id AND rp.deleted_at IS NULL) THEN 1 ELSE 0 END) " \
        "FROM timeline_entries t JOIN posts p ON p.id = t.post_id JOIN users u ON u.id = p.author_id " \
        "WHERE t.user_id = #{v} AND #{not_muted('p', v)} AND #{vis_full('p', v)}#{cur} " \
        "ORDER BY t.created_at DESC, t.post_id DESC LIMIT #{limit + 1}"
  rows = q(sql, *binds)
  more = rows.size > limit
  rows = rows.first(limit)
  items = rows.map do |r|
    { "post" => post_json(r[0..3]),
      "repost_of" => r[4] && post_by_id(r[4]),
      "quote_of" => r[5] && post_by_id(r[5]),
      "likes_count" => r[6],
      "liked_by_viewer" => (r[7] & 1) == 1,
      "reposted_by_viewer" => (r[7] & 2) == 2 }
  end
  nxt = more ? [rows.last[3].sub("T", " ").chomp("Z"), rows.last[0]] : nil
  [items, rows.map { |r| r[0] }, nxt]
end

def cursor_json(c)
  c && { "created_at" => "#{c[0].sub(' ', 'T')}Z", "post_id" => c[1] }
end

STEPS["02"] = lambda do
  items, _, nxt = home_page(VIEWER, 20, nil)
  { "items" => items, "next_cursor" => cursor_json(nxt) }
end

STEPS["03"] = lambda do
  pages = total = sum = 0
  firsts = []
  cursor = nil
  loop do
    items, ids, nxt = home_page(VIEWER, 7, cursor)
    break if items.empty?
    pages += 1
    total += ids.size
    sum += ids.sum
    firsts << ids[0]
    break unless nxt
    cursor = nxt
  end
  { "pages" => pages, "items" => total, "post_id_sum" => sum, "first_post_ids" => firsts }
end

STEPS["04"] = lambda do
  keyset = []
  cursor = nil
  loop do
    _, ids, nxt = home_page(VIEWER, 7, cursor)
    keyset.concat(ids)
    break unless nxt
    cursor = nxt
  end
  offset = []
  page = 0
  loop do
    rows = q("SELECT p.id FROM timeline_entries t JOIN posts p ON p.id = t.post_id " \
             "WHERE t.user_id = #{VIEWER} AND #{not_muted('p', VIEWER)} AND #{vis_full('p', VIEWER)} " \
             "ORDER BY t.created_at DESC, t.post_id DESC LIMIT 7 OFFSET #{page * 7}")
    break if rows.empty?
    offset.concat(rows.map(&:first))
    page += 1
  end
  { "equal" => keyset == offset, "items" => keyset.size }
end

STEPS["05"] = lambda do
  v = 2
  rows = q("SELECT p.id, u.username, p.body, #{ISO} FROM posts p JOIN users u ON u.id = p.author_id " \
           "WHERE (p.author_id = #{v} OR EXISTS (SELECT 1 FROM follows f WHERE f.follower_id = #{v} " \
           "AND f.followee_id = p.author_id AND f.status = 'accepted')) " \
           "AND #{not_muted('p', v)} AND #{vis_full('p', v)} ORDER BY p.created_at DESC, p.id DESC LIMIT 20")
  { "items" => rows.map { |r| post_json(r) } }
end

STEPS["06"] = lambda do
  total = q("SELECT COUNT(*) FROM follows WHERE followee_id = 1 AND status = 'accepted'").first[0]
  rows = q("SELECT u.username, EXISTS (SELECT 1 FROM follows b WHERE b.follower_id = 1 AND b.followee_id = u.id AND b.status = 'accepted') " \
           "FROM follows f JOIN users u ON u.id = f.follower_id " \
           "WHERE f.followee_id = 1 AND f.status = 'accepted' ORDER BY f.accepted_at DESC, f.id DESC LIMIT 20")
  { "total" => total, "items" => rows.map { |r| { "username" => r[0], "followed_back" => [1, true].include?(r[1]) } } }
end

STEPS["07"] = lambda do
  q("SELECT u.username FROM follows a JOIN follows b ON b.follower_id = a.followee_id AND b.followee_id = a.follower_id " \
    "JOIN users u ON u.id = a.followee_id " \
    "WHERE a.follower_id = 1 AND a.status = 'accepted' AND b.status = 'accepted' ORDER BY u.id").map(&:first)
end

STEPS["08"] = lambda do
  q("SELECT u.username, COUNT(*) AS via FROM follows f1 JOIN follows f2 ON f2.follower_id = f1.followee_id AND f2.status = 'accepted' " \
    "JOIN users u ON u.id = f2.followee_id " \
    "WHERE f1.follower_id = 1 AND f1.status = 'accepted' AND u.id <> 1 " \
    "AND NOT EXISTS (SELECT 1 FROM follows x WHERE x.follower_id = 1 AND x.followee_id = u.id) " \
    "AND NOT EXISTS (SELECT 1 FROM blocks b WHERE (b.blocker_id = 1 AND b.blocked_id = u.id) OR (b.blocker_id = u.id AND b.blocked_id = 1)) " \
    "GROUP BY u.id ORDER BY via DESC, u.id LIMIT 10").map { |r| { "username" => r[0], "via" => r[1] } }
end

def thread(root, v)
  rows = q("SELECT p.id, p.reply_to_id, #{vis('p', v)} AS vis, u.username, p.body, #{ISO} FROM posts p JOIN users u ON u.id = p.author_id " \
           "WHERE p.id = ? OR p.root_id = ? ORDER BY p.created_at, p.id", root, root)
  return nil unless rows.any? { |r| r[0] == root }
  ids = rows.map(&:first)
  rows.each { |r| r[1] = root if r[0] != root && (r[1].nil? || !ids.include?(r[1])) }
  count = 0
  maxd = 0
  build = nil
  build = lambda do |id, depth|
    r = rows.find { |x| x[0] == id }
    kids = rows.select { |c| c[0] != id && c[1] == id }.map { |c| build.call(c[0], depth + 1) }
    if [1, true].include?(r[2])
      count += 1
      maxd = [maxd, depth].max
      { "id" => r[0], "author" => r[3], "body" => r[4], "created_at" => r[5], "children" => kids }
    else
      { "id" => r[0], "hidden" => true, "children" => kids }
    end
  end
  tree = build.call(root, 0)
  [tree, count, maxd]
end

STEPS["09"] = lambda do
  t1 = thread(1, 4)
  t100 = thread(100, 1)
  { "p1" => t1 ? [t1[0]] : { "error" => "not_found" },
    "p100" => t100 ? { "count" => t100[1], "max_depth" => t100[2] } : { "error" => "not_found" } }
end

STEPS["10"] = lambda do
  rows = q("SELECT post_id, username FROM (SELECT l.post_id, u.username, " \
           "ROW_NUMBER() OVER (PARTITION BY l.post_id ORDER BY l.created_at DESC, l.id DESC) AS rn " \
           "FROM likes l JOIN users u ON u.id = l.user_id WHERE l.post_id IN (1, 2, 6)) WHERE rn <= 3 ORDER BY post_id, rn")
  [1, 2, 6].to_h { |id| [id.to_s, rows.select { |r| r[0] == id }.map { |r| r[1] }] }
end

STEPS["11"] = lambda do
  rows = q("SELECT p.id, u.username, p.body, #{ISO} FROM posts p JOIN users u ON u.id = p.author_id " \
           "JOIN post_hashtags ph ON ph.post_id = p.id JOIN hashtags h ON h.id = ph.hashtag_id " \
           "WHERE h.name = ? AND #{vis_full('p', 7)} ORDER BY p.created_at DESC, p.id DESC LIMIT 20", "rust")
  rows.map { |r| post_json(r) }
end

STEPS["12"] = lambda do
  q("SELECT h.name, COUNT(*) AS n FROM post_hashtags ph JOIN hashtags h ON h.id = ph.hashtag_id JOIN posts p ON p.id = ph.post_id " \
    "WHERE p.deleted_at IS NULL AND p.created_at >= '2025-06-30 00:00:00.000000' AND p.created_at < '2025-07-01 00:00:00.000000' " \
    "GROUP BY h.id ORDER BY n DESC, h.name LIMIT 10").map { |r| { "name" => r[0], "posts" => r[1] } }
end

STEPS["13"] = lambda do
  rows = q("SELECT recipient_id, COUNT(*) FROM notifications WHERE read_at IS NULL AND recipient_id IN (1, 2, 3) GROUP BY recipient_id")
  [1, 2, 3].to_h { |id| [id.to_s, (rows.find { |r| r[0] == id } || [0, 0])[1]] }
end

STEPS["14"] = lambda do
  q("SELECT n.kind, u.username, n.post_id, n.read_at IS NOT NULL FROM notifications n JOIN users u ON u.id = n.actor_id " \
    "WHERE n.recipient_id = 1 AND NOT EXISTS (SELECT 1 FROM mutes mu WHERE mu.user_id = 1 AND mu.muted_user_id = n.actor_id " \
    "AND (mu.expires_at IS NULL OR mu.expires_at > '#{NOW}')) ORDER BY n.created_at DESC, n.id DESC LIMIT 20")
    .map { |r| { "kind" => r[0], "actor" => r[1], "post_id" => r[2], "read" => [1, true].include?(r[3]) } }
end

STEPS["15"] = lambda do
  [1, 6, 10, 4, 8, 7, 9].to_h do |id|
    r = q("SELECT #{vis_full('p', 2)} FROM posts p WHERE p.id = ?", id).first
    [id.to_s, r ? [1, true].include?(r[0]) : false]
  end
end

STEPS["16"] = lambda do
  %w[bob_ BOB a_ zz].map do |prefix|
    esc = prefix.gsub("\\", "\\\\\\\\").gsub("%", "\\%").gsub("_", "\\_") + "%"
    q("SELECT username FROM users WHERE lower(username) LIKE lower(?) ESCAPE '\\' AND suspended_at IS NULL ORDER BY lower(username), id", esc).map(&:first)
  end
end

STEPS["17"] = lambda do
  q("SELECT day, n, LAG(n) OVER (ORDER BY day), CAST(SUM(n) OVER (ORDER BY day) AS BIGINT) FROM " \
    "(SELECT #{IS_PG ? "to_char(created_at AT TIME ZONE 'UTC', 'YYYY-MM-DD')" : "substr(created_at, 1, 10)"} AS day, COUNT(*) AS n FROM posts " \
    "WHERE author_id = 1 AND deleted_at IS NULL AND created_at >= '2025-06-01 00:00:00.000000' " \
    "AND created_at < '2025-07-01 00:00:00.000000' GROUP BY day) t ORDER BY day")
    .map { |r| { "day" => r[0], "posts" => r[1], "prev" => r[2], "running" => r[3] } }
end

STEPS["18"] = lambda do
  q("SELECT id, likes_count, rnk FROM (SELECT p.id, p.likes_count, DENSE_RANK() OVER (ORDER BY p.likes_count DESC) AS rnk " \
    "FROM posts p JOIN users u ON u.id = p.author_id " \
    "WHERE p.deleted_at IS NULL AND p.visibility = 0 AND u.private = #{PF} AND u.suspended_at IS NULL " \
    "AND p.created_at >= '2025-06-24 00:00:00.000000' AND p.created_at < '2025-07-01 00:00:00.000000') t " \
    "WHERE rnk <= 3 ORDER BY rnk, id").map { |r| { "post_id" => r[0], "likes_count" => r[1], "rank" => r[2] } }
end

STEPS["19"] = lambda do
  r = q("SELECT COUNT(*), COALESCE(SUM(CASE WHEN u.followers_count <> (SELECT COUNT(*) FROM follows f WHERE f.followee_id = u.id AND f.status = 'accepted') THEN 1 ELSE 0 END), 0) " \
        "FROM users u WHERE u.followers_count >= 100 AND u.suspended_at IS NULL").first
  { "users" => r[0], "mismatches" => r[1] }
end

STEPS["20"] = lambda do
  q("SELECT u.username, COUNT(*) AS n FROM posts p JOIN users u ON u.id = p.author_id " \
    "WHERE (p.id = 1 OR p.root_id = 1) AND p.deleted_at IS NULL GROUP BY u.id ORDER BY n DESC, u.id")
    .map { |r| { "username" => r[0], "posts" => r[1] } }
end

STEPS["21"] = lambda do
  count = lambda do |ids|
    ids.each_slice(30_000).sum { |c| User.where(id: c).count }
  end
  { "empty" => count.call([]), "one" => count.call([1]), "huge" => count.call((1..100_000).to_a) }
end


# ---- writes ----------------------------------------------------------------------------------
NOW1 = "2025-07-01 00:00:01.000000"

class Fail < StandardError; end

def c = ActiveRecord::Base.connection

def x(sql, *binds)
  c.exec_update(ActiveRecord::Base.sanitize_sql_array([sql, *binds]))
end

def xi(sql, *binds) # INSERT: returns affected rows
  c.exec_update(ActiveRecord::Base.sanitize_sql_array([sql, *binds]))
end

def v(sql, *binds)
  c.select_value(ActiveRecord::Base.sanitize_sql_array([sql, *binds]))
end

def in_tx
  ActiveRecord::Base.transaction { yield }
rescue Fail => e
  { "error" => e.message }
rescue ActiveRecord::RecordNotUnique
  { "error" => "unique_violation" }
rescue ActiveRecord::InvalidForeignKey
  { "error" => "foreign_key_violation" }
rescue ActiveRecord::CheckViolation
  { "error" => "check_violation" }
rescue ActiveRecord::StatementInvalid => e
  m = e.message
  label = if m.include?("CHECK constraint") then "check_violation"
          elsif m.include?("FOREIGN KEY") then "foreign_key_violation"
          else raise end
  { "error" => label }
end

def notify(to, actor, kind, post = nil)
  return if to == actor
  x("INSERT INTO notifications (recipient_id, actor_id, kind, post_id, read_at, created_at) VALUES (?,?,?,?,NULL,?)",
    to, actor, kind, post, NOW)
end

def fanout(post, author, vis)
  x("INSERT INTO timeline_entries (user_id, post_id, author_id, created_at) VALUES (#{author},#{post},#{author},'#{NOW}')")
  x("INSERT INTO timeline_entries (user_id, post_id, author_id, created_at) " \
    "SELECT f.follower_id, #{post}, #{author}, '#{NOW}' FROM follows f " \
    "WHERE f.followee_id = #{author} AND f.status = 'accepted' " \
    "AND NOT EXISTS (SELECT 1 FROM blocks b WHERE (b.blocker_id = f.follower_id AND b.blocked_id = #{author}) " \
    "OR (b.blocker_id = #{author} AND b.blocked_id = f.follower_id)) " \
    "AND (#{vis} <> 2 OR EXISTS (SELECT 1 FROM mentions m WHERE m.post_id = #{post} AND m.user_id = f.follower_id))")
end

def bump_follow_counters(a, b)
  [a, b].min.then { |_| [a < b ? a : b, a < b ? b : a] }.each do |id|
    col = id == a ? "following_count" : "followers_count"
    x("UPDATE users SET #{col} = #{col} + 1 WHERE id = #{id}")
  end
end

def follow(a, b)
  if v("SELECT COUNT(*) FROM blocks WHERE (blocker_id = #{a} AND blocked_id = #{b}) OR (blocker_id = #{b} AND blocked_id = #{a})").to_i > 0
    raise Fail, "forbidden"
  end
  if [true, 1, "1", "t"].include?(v("SELECT private FROM users WHERE id = #{b}"))
    x("INSERT INTO follows (follower_id, followee_id, status, accepted_at, created_at) VALUES (#{a},#{b},'pending',NULL,'#{NOW}')")
    notify(b, a, "follow_request")
    return ["pending", 0]
  end
  x("INSERT INTO follows (follower_id, followee_id, status, accepted_at, created_at) VALUES (#{a},#{b},'accepted','#{NOW}','#{NOW}')")
  bump_follow_counters(a, b)
  notify(b, a, "follow")
  added = x("INSERT #{IS_PG ? "" : "OR IGNORE "}INTO timeline_entries (user_id, post_id, author_id, created_at) " \
            "SELECT #{a}, p.id, p.author_id, p.created_at FROM posts p WHERE p.author_id = #{b} AND #{vis_full('p', a)} " \
            "ORDER BY p.created_at DESC, p.id DESC LIMIT 20#{IS_PG ? " ON CONFLICT DO NOTHING" : ""}")
  ["accepted", added]
end

def accept_follow(a, b)
  x("UPDATE follows SET status = 'accepted', accepted_at = '#{NOW1}' WHERE follower_id = #{a} AND followee_id = #{b} AND status = 'pending'")
  bump_follow_counters(a, b)
  notify(a, b, "follow")
end

def followers_of(id) = v("SELECT followers_count FROM users WHERE id = #{id}").to_i
def status_of(a, b) = v("SELECT status FROM follows WHERE follower_id = #{a} AND followee_id = #{b}")

def parse_text(body)
  word = ->(ch) { ch =~ /\A[A-Za-z0-9_]\z/ }
  cs = body.chars
  tags = []
  ments = []
  cs.each_with_index do |ch, i|
    next unless ch == "#" || ch == "@"
    next if i > 0 && word.call(cs[i - 1])
    max = ch == "#" ? 100 : 30
    run = +""
    cs[(i + 1)..].each do |d|
      break unless word.call(d) && run.length < max
      run << d
    end
    next if run.empty?
    low = run.downcase
    list = ch == "#" ? tags : ments
    list << low unless list.include?(low)
  end
  [tags, ments]
end

def create_post(author, body, reply_to, repost_of, vis)
  raise Fail, "validation" if body && body.length > 500
  root = parent_author = nil
  if reply_to
    row = tfix(c.select_rows("SELECT COALESCE(root_id, id), author_id FROM posts WHERE id = #{reply_to}")).first
    raise Fail, "not_found" unless row
    root, parent_author = row
  end
  lit = ->(o) { o.nil? ? "NULL" : o.to_s }
  x("INSERT INTO posts (author_id, body, reply_to_id, root_id, repost_of_id, quote_of_id, visibility, likes_count, replies_count, reposts_count, deleted_at, edited_at, created_at, updated_at) " \
    "VALUES (#{author}, #{body ? '?' : 'NULL'}, #{lit.call(reply_to)}, #{lit.call(root)}, #{lit.call(repost_of)}, NULL, #{vis}, 0, 0, 0, NULL, NULL, '#{NOW}', '#{NOW}')",
    *(body ? [body] : []))
  pid = v(IS_PG ? "SELECT lastval()" : "SELECT last_insert_rowid()").to_i
  tags, names = body ? parse_text(body) : [[], []]
  tags.each do |t|
    x("INSERT INTO hashtags (name, posts_count, created_at) VALUES (?, 0, '2025-07-01 00:00:00.000000') ON CONFLICT(name) DO NOTHING", t)
    x("UPDATE hashtags SET posts_count = posts_count + 1 WHERE name = ?", t)
    hid = v("SELECT id FROM hashtags WHERE name = ?", t)
    x("INSERT INTO post_hashtags (post_id, hashtag_id) VALUES (#{pid},#{hid})")
  end
  mentioned = []
  names.each do |n|
    u = tfix(c.select_rows(ActiveRecord::Base.sanitize_sql_array(["SELECT id, username FROM users WHERE lower(username) = ?", n]))).first
    next unless u
    next if u[0] == author
    x("INSERT INTO mentions (post_id, user_id, created_at) VALUES (#{pid},#{u[0]},'#{NOW}')")
    notify(u[0], author, "mention", pid)
    mentioned << u[1]
  end
  x("UPDATE users SET posts_count = posts_count + 1 WHERE id = #{author}")
  if reply_to
    x("UPDATE posts SET replies_count = replies_count + 1 WHERE id = #{reply_to}")
    notify(parent_author, author, "reply", pid)
  end
  if repost_of
    x("UPDATE posts SET reposts_count = reposts_count + 1 WHERE id = #{repost_of}")
    ra = v("SELECT author_id FROM posts WHERE id = #{repost_of}").to_i
    notify(ra, author, "repost", repost_of)
  end
  fan = fanout(pid, author, vis)
  { "post_id" => pid, "root_id" => root, "hashtags" => tags, "mentions" => mentioned, "fanout" => fan }
end

STEPS["22"] = lambda do
  r = in_tx do
    status, added = follow(5, 4)
    { "status" => status, "timeline_added" => added }
  end
  r["followers_count"] = followers_of(4)
  r
end

STEPS["23"] = lambda do
  in_tx { follow(7, 3); nil }
  after_request = { "status" => status_of(7, 3), "followers_count" => followers_of(3) }
  in_tx { accept_follow(7, 3); nil }
  { "after_request" => after_request,
    "after_accept" => { "status" => status_of(7, 3), "followers_count" => followers_of(3) } }
end

STEPS["24"] = lambda { in_tx { follow(5, 3); nil } || nil }

STEPS["25"] = lambda do
  in_tx do
    x("INSERT INTO follows (follower_id, followee_id, status, accepted_at, created_at) VALUES (1,1,'accepted','#{NOW}','#{NOW}')")
    nil
  end
end

STEPS["26"] = lambda do
  a, b = 1, 2
  in_tx do
    x("INSERT INTO blocks (blocker_id, blocked_id, created_at) VALUES (#{a},#{b},'#{NOW}')")
    pair = "((follower_id = #{a} AND followee_id = #{b}) OR (follower_id = #{b} AND followee_id = #{a}))"
    x("UPDATE users SET following_count = following_count - 1 WHERE id IN (SELECT follower_id FROM follows WHERE status = 'accepted' AND #{pair})")
    x("UPDATE users SET followers_count = followers_count - 1 WHERE id IN (SELECT followee_id FROM follows WHERE status = 'accepted' AND #{pair})")
    fr = x("DELETE FROM follows WHERE #{pair}")
    x("UPDATE posts SET likes_count = likes_count - (SELECT COUNT(*) FROM likes l WHERE l.post_id = posts.id AND ((l.user_id = #{a} AND posts.author_id = #{b}) OR (l.user_id = #{b} AND posts.author_id = #{a}))) WHERE author_id IN (#{a},#{b})")
    lr = x("DELETE FROM likes WHERE (user_id = #{a} AND post_id IN (SELECT id FROM posts WHERE author_id = #{b})) OR (user_id = #{b} AND post_id IN (SELECT id FROM posts WHERE author_id = #{a}))")
    tr = x("DELETE FROM timeline_entries WHERE (user_id = #{a} AND author_id = #{b}) OR (user_id = #{b} AND author_id = #{a})")
    { "follows_removed" => fr, "likes_removed" => lr, "timeline_removed" => tr }
  end
end

STEPS["27"] = lambda do
  in_tx do
    r = create_post(2, "Shipping #Rust today with @alice and @Dave #rust #NewTag", nil, nil, 0)
    { "post_id" => r["post_id"], "hashtags" => r["hashtags"], "mentions" => r["mentions"], "fanout" => r["fanout"] }
  end
end

STEPS["28"] = lambda do
  a = in_tx { { "post_id" => create_post(1, "é" * 501, nil, nil, 0)["post_id"] } }
  b = in_tx { { "post_id" => create_post(1, "🦀" * 500, nil, nil, 0)["post_id"] } }
  [a, b]
end

STEPS["29"] = lambda do
  r = in_tx do
    p = create_post(4, "Agreed @Bob_99", 2, nil, 0)
    { "post_id" => p["post_id"], "root_id" => p["root_id"] }
  end
  r["parent_replies_count"] = v("SELECT replies_count FROM posts WHERE id = 2").to_i
  r
end

STEPS["30"] = lambda do
  rc = -> { v("SELECT reposts_count FROM posts WHERE id = 1").to_i }
  first = in_tx { create_post(4, nil, nil, 1, 0); nil } || { "reposts_count" => rc.call }
  second = in_tx { create_post(4, nil, nil, 1, 0); nil } || { "reposts_count" => rc.call }
  in_tx do
    rid = v("SELECT id FROM posts WHERE author_id = 4 AND repost_of_id = 1")
    x("DELETE FROM posts WHERE id = #{rid}")
    x("UPDATE posts SET reposts_count = reposts_count - 1 WHERE id = 1")
    x("UPDATE users SET posts_count = posts_count - 1 WHERE id = 4")
    nil
  end
  { "first" => first, "second" => second,
    "after_undo" => { "reposts_count" => rc.call, "posts_count" => v("SELECT posts_count FROM users WHERE id = 4").to_i } }
end

STEPS["31"] = lambda do
  outs = 2.times.map do
    ActiveRecord::Base.transaction do
      begin
        ActiveRecord::Base.transaction(requires_new: true) do
          x("INSERT INTO likes (user_id, post_id, created_at) VALUES (7,6,'#{NOW}')")
        end
        x("UPDATE posts SET likes_count = likes_count + 1 WHERE id = 6")
        notify(v("SELECT author_id FROM posts WHERE id = 6").to_i, 7, "like", 6)
        "created"
      rescue ActiveRecord::RecordNotUnique
        "exists"
      end
    end
  end
  { "first" => outs[0], "second" => outs[1], "likes_count" => v("SELECT likes_count FROM posts WHERE id = 6").to_i }
end


STEPS["36"] = lambda do
  in_tx do
    author, parent = tfix(c.select_rows("SELECT author_id, reply_to_id FROM posts WHERE id = 1")).first
    detached = v("SELECT COUNT(*) FROM post_hashtags WHERE post_id = 1").to_i
    x("UPDATE hashtags SET posts_count = posts_count - 1 WHERE id IN (SELECT hashtag_id FROM post_hashtags WHERE post_id = 1)")
    x("DELETE FROM post_hashtags WHERE post_id = 1")
    x("DELETE FROM mentions WHERE post_id = 1")
    x("UPDATE posts SET body = NULL, deleted_at = '#{NOW}', updated_at = '#{NOW}' WHERE id = 1")
    x("UPDATE users SET posts_count = posts_count - 1 WHERE id = #{author}")
    x("UPDATE posts SET replies_count = replies_count - 1 WHERE id = #{parent}") if parent
    removed = x("DELETE FROM timeline_entries WHERE post_id = 1")
    { "hashtags_detached" => detached, "timeline_removed" => removed }
  end
end

STEPS["37"] = lambda do
  in_tx do
    pd = v("SELECT COUNT(*) FROM posts WHERE author_id = 2").to_i
    fd = v("SELECT COUNT(*) FROM follows WHERE follower_id = 2 OR followee_id = 2").to_i
    ld = v("SELECT COUNT(*) FROM likes WHERE user_id = 2").to_i
    x("UPDATE users SET followers_count = followers_count - 1 WHERE id IN (SELECT followee_id FROM follows WHERE follower_id = 2 AND status = 'accepted')")
    x("UPDATE users SET following_count = following_count - 1 WHERE id IN (SELECT follower_id FROM follows WHERE followee_id = 2 AND status = 'accepted')")
    x("UPDATE posts SET likes_count = likes_count - 1 WHERE id IN (SELECT post_id FROM likes WHERE user_id = 2)")
    x("UPDATE posts SET replies_count = replies_count - (SELECT COUNT(*) FROM posts r WHERE r.reply_to_id = posts.id AND r.author_id = 2 AND r.deleted_at IS NULL) WHERE id IN (SELECT reply_to_id FROM posts WHERE author_id = 2 AND reply_to_id IS NOT NULL)")
    x("UPDATE posts SET reposts_count = reposts_count - (SELECT COUNT(*) FROM posts r WHERE r.repost_of_id = posts.id AND r.author_id = 2) WHERE id IN (SELECT repost_of_id FROM posts WHERE author_id = 2 AND repost_of_id IS NOT NULL)")
    x("UPDATE hashtags SET posts_count = posts_count - (SELECT COUNT(*) FROM post_hashtags ph JOIN posts p ON p.id = ph.post_id WHERE ph.hashtag_id = hashtags.id AND p.author_id = 2) WHERE id IN (SELECT ph.hashtag_id FROM post_hashtags ph JOIN posts p ON p.id = ph.post_id WHERE p.author_id = 2)")
    x("UPDATE users SET posts_count = posts_count - (SELECT COUNT(*) FROM posts r JOIN posts o ON o.id = r.repost_of_id WHERE o.author_id = 2 AND r.author_id = users.id AND r.deleted_at IS NULL) WHERE id <> 2 AND id IN (SELECT r.author_id FROM posts r JOIN posts o ON o.id = r.repost_of_id WHERE o.author_id = 2 AND r.author_id <> 2)")
    x("DELETE FROM users WHERE id = 2")
    { "posts_deleted" => pd, "follows_deleted" => fd, "likes_deleted" => ld }
  end
end

STEPS["38"] = lambda do
  in_tx do
    top = v("SELECT COALESCE(MAX(id), 0) FROM notifications WHERE recipient_id = 1").to_i
    n = x("UPDATE notifications SET read_at = '#{NOW}' WHERE recipient_id = 1 AND read_at IS NULL AND id <= ?", top)
    { "updated" => n, "unread_after" => v("SELECT COUNT(*) FROM notifications WHERE recipient_id = 1 AND read_at IS NULL").to_i }
  end
end

STEPS["39"] = lambda do
  in_tx { { "deleted" => x("DELETE FROM mutes WHERE expires_at IS NOT NULL AND expires_at <= '#{NOW}'") } }
end

STEPS["40"] = lambda do
  us = "SELECT id, followers_count, following_count, posts_count FROM users ORDER BY id"
  ps = "SELECT id, likes_count, replies_count, reposts_count FROM posts ORDER BY id"
  u0 = tfix(c.select_rows(us))
  p0 = tfix(c.select_rows(ps))
  in_tx do
    x("UPDATE users SET followers_count = (SELECT COUNT(*) FROM follows f WHERE f.followee_id = users.id AND f.status = 'accepted'), following_count = (SELECT COUNT(*) FROM follows f WHERE f.follower_id = users.id AND f.status = 'accepted'), posts_count = (SELECT COUNT(*) FROM posts p WHERE p.author_id = users.id AND p.deleted_at IS NULL)")
    x("UPDATE posts SET likes_count = (SELECT COUNT(*) FROM likes l WHERE l.post_id = posts.id), replies_count = (SELECT COUNT(*) FROM posts r WHERE r.reply_to_id = posts.id AND r.deleted_at IS NULL), reposts_count = (SELECT COUNT(*) FROM posts r WHERE r.repost_of_id = posts.id)")
  end
  u1 = tfix(c.select_rows(us))
  p1 = tfix(c.select_rows(ps))
  { "users_changed" => u0.zip(u1).count { |a, b| a != b }, "posts_changed" => p0.zip(p1).count { |a, b| a != b } }
end

STEPS["41"] = lambda do
  in_tx do
    { "deleted" => x("DELETE FROM timeline_entries WHERE (user_id, post_id) IN (SELECT user_id, post_id FROM (SELECT user_id, post_id, ROW_NUMBER() OVER (PARTITION BY user_id ORDER BY created_at DESC, post_id DESC) AS rn FROM timeline_entries) t WHERE rn > 800)") }
  end
end

STEPS["42"] = lambda do
  in_tx do
    cleared = x("DELETE FROM timeline_entries WHERE user_id = 9")
    x("INSERT INTO timeline_entries (user_id, post_id, author_id, created_at) " \
      "SELECT 9, p.id, p.author_id, p.created_at FROM posts p " \
      "WHERE p.deleted_at IS NULL " \
      "AND (p.author_id = 9 OR (EXISTS (SELECT 1 FROM follows f WHERE f.follower_id = 9 AND f.followee_id = p.author_id AND f.status = 'accepted') " \
      "AND NOT EXISTS (SELECT 1 FROM blocks b WHERE (b.blocker_id = 9 AND b.blocked_id = p.author_id) OR (b.blocker_id = p.author_id AND b.blocked_id = 9)) " \
      "AND (p.visibility <> 2 OR EXISTS (SELECT 1 FROM mentions m WHERE m.post_id = p.id AND m.user_id = 9)))) " \
      "ORDER BY p.created_at DESC, p.id DESC LIMIT 800")
    { "cleared" => cleared, "inserted" => v("SELECT COUNT(*) FROM timeline_entries WHERE user_id = 9").to_i }
  end
end

def edit_post(editor, pid, body)
  author, created = tfix(c.select_rows("SELECT author_id, created_at FROM posts WHERE id = #{pid}")).first
  raise Fail, "not_found" unless author
  raise Fail, "forbidden" if created < "2025-06-30 00:00:00.000000"
  x("UPDATE posts SET body = ?, edited_at = '#{NOW}', updated_at = '#{NOW}' WHERE id = #{pid}", body)
  tags, names = parse_text(body)
  old_tags = c.select_values("SELECT h.name FROM post_hashtags ph JOIN hashtags h ON h.id = ph.hashtag_id WHERE ph.post_id = #{pid} ORDER BY h.name")
  old_tags.each do |t|
    next if tags.include?(t)
    x("UPDATE hashtags SET posts_count = posts_count - 1 WHERE name = ?", t)
    x("DELETE FROM post_hashtags WHERE post_id = #{pid} AND hashtag_id = (SELECT id FROM hashtags WHERE name = ?)", t)
  end
  tags.each do |t|
    next if old_tags.include?(t)
    x("INSERT INTO hashtags (name, posts_count, created_at) VALUES (?, 0, '2025-07-01 00:00:00.000000') ON CONFLICT(name) DO NOTHING", t)
    x("UPDATE hashtags SET posts_count = posts_count + 1 WHERE name = ?", t)
    hid = v("SELECT id FROM hashtags WHERE name = ?", t)
    x("INSERT INTO post_hashtags (post_id, hashtag_id) VALUES (#{pid},#{hid})")
  end
  keep = names.filter_map do |n|
    uid = v("SELECT id FROM users WHERE lower(username) = ?", n)
    uid if uid && uid != author
  end
  old = c.select_values("SELECT user_id FROM mentions WHERE post_id = #{pid}")
  old.each { |uid| x("DELETE FROM mentions WHERE post_id = #{pid} AND user_id = #{uid}") unless keep.include?(uid) }
  keep.each do |uid|
    next if old.include?(uid)
    x("INSERT INTO mentions (post_id, user_id, created_at) VALUES (#{pid},#{uid},'#{NOW}')")
    notify(uid, editor, "mention", pid)
  end
  { "mentions" => c.select_values("SELECT u.username FROM mentions m JOIN users u ON u.id = m.user_id WHERE m.post_id = #{pid} ORDER BY u.username") }
end

STEPS["43"] = lambda do
  body = "Only for @dave and @carol"
  p9 = in_tx { edit_post(1, 9, body) }
  p1 = in_tx { edit_post(1, 1, body) }
  { "post_9" => p9, "post_1" => p1 }
end

STEPS["44"] = lambda do
  in_tx do
    x("UPDATE users SET suspended_at = '#{NOW}', updated_at = '#{NOW}' WHERE id = 4")
    { "timeline_removed" => x("DELETE FROM timeline_entries WHERE author_id = 4 AND user_id <> 4") }
  end
end


# --- concurrency (32, 33, 34, 45): N threads, each on its own pool connection, one barrier ---
def race(n)
  ready = 0
  m = Mutex.new
  cv = ConditionVariable.new
  threads = n.times.map do |k|
    Thread.new do
      ActiveRecord::Base.connection_pool.with_connection do |conn|
        # A busy wait inside SQLite holds the GVL and would stall the writer; wait in Ruby.
        conn.raw_connection.busy_handler { |n| sleep 0.002; n < 5000 } unless IS_PG
        m.synchronize do
          ready += 1
          cv.broadcast if ready == n
          cv.wait(m) while ready < n
        end
        retries = 0
        begin
          yield k
        rescue ActiveRecord::StatementInvalid, ActiveRecord::Deadlocked => e
          raise unless (e.is_a?(ActiveRecord::Deadlocked) || e.message =~ /locked|busy/i) && (retries += 1) <= 3
          retry
        end
      end
    end
  end
  threads.map(&:value)
end

def like_once(user, post)
  ActiveRecord::Base.transaction do
    begin
      ActiveRecord::Base.transaction(requires_new: true) do
        x("INSERT INTO likes (user_id, post_id, created_at) VALUES (#{user},#{post},'#{NOW}')")
      end
      x("UPDATE posts SET likes_count = likes_count + 1 WHERE id = #{post}")
      notify(v("SELECT author_id FROM posts WHERE id = #{post}").to_i, user, "like", post)
      "created"
    rescue ActiveRecord::RecordNotUnique
      "exists"
    end
  end
end

STEPS["32"] = lambda do
  race(32) { |k| like_once(1000 + k, 1) }
  { "likes_count" => v("SELECT likes_count FROM posts WHERE id = 1").to_i,
    "likes_rows" => v("SELECT COUNT(*) FROM likes WHERE post_id = 1").to_i }
end

STEPS["33"] = lambda do
  outs = race(8) { |_| like_once(7, 1) }
  { "created" => outs.count("created"), "exists" => outs.count("exists"),
    "likes_count" => v("SELECT likes_count FROM posts WHERE id = 1").to_i }
end

STEPS["34"] = lambda do
  outs = race(2) do |k|
    a, b = k == 0 ? [5, 7] : [7, 5]
    ActiveRecord::Base.transaction do
      x("INSERT INTO follows (follower_id, followee_id, status, accepted_at, created_at) VALUES (#{a},#{b},'accepted','#{NOW}','#{NOW}')")
      bump_follow_counters(a, b)
      true
    end
  end
  { "committed" => outs.count(true),
    "followers" => { "5" => v("SELECT followers_count FROM users WHERE id = 5").to_i,
                     "7" => v("SELECT followers_count FROM users WHERE id = 7").to_i } }
end

STEPS["45"] = STEPS["02"]

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
