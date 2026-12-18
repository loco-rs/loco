# qgen, ActiveRecord side: same JSON trees as qgen/loco, one result per line.
# usage: ruby ar.rb <sqlite-path | postgres-url> < trees.jsonl
require "json"
require "time"
require_relative "../scripts/ar_connect"
ar_connect(ARGV[0], pool: 2)

class Author < ActiveRecord::Base; self.table_name = "authors"; has_many :posts, class_name: "Post", foreign_key: :author_id, dependent: :destroy, counter_cache: :posts_count; has_many :comments, through: :posts; end
class Post < ActiveRecord::Base; self.table_name = "posts"; belongs_to :author, class_name: "Author", foreign_key: :author_id, optional: true, counter_cache: :posts_count; has_many :comments, class_name: "Comment", foreign_key: :post_id, dependent: :destroy
  enum :status, %w[draft review published archived].index_by(&:itself)
end
class Comment < ActiveRecord::Base; self.table_name = "comments"; belongs_to :post, class_name: "Post", foreign_key: :post_id, optional: true; has_one :post_author, through: :post, source: :author; end
MODELS = { "authors" => Author, "posts" => Post, "comments" => Comment }.freeze
COLS = { "authors" => %w[id name age active city posts_count], "posts" => %w[id author_id title views rating status published_at],
         "comments" => %w[id post_id body likes flagged] }.freeze
OPS = { "eq" => "=", "ne" => "<>", "lt" => "<", "le" => "<=", "gt" => ">", "ge" => ">=" }.freeze

def jv(x)
  x.respond_to?(:utc) ? x.utc.strftime("%Y-%m-%dT%H:%M:%S.%6NZ") : x
end

# N7 (applied only when QGEN_N7=1, to classify a finding): Rails writes and queries a whole-second SQLite timestamp as "2024-06-15 12:00:00" while loco-orm
# stores and binds "2024-06-15 12:00:00.000000", so a string compare between the two misses. The oracle
# binds loco's format; see NORMALISE.md.
TS_COLS = %w[published_at].freeze
def tsv(c, v)
  return v unless ENV["QGEN_N7"] == "1" && TS_COLS.include?(c) && v.is_a?(String) && ActiveRecord::Base.connection.adapter_name =~ /sqlite/i
  Arel::Nodes::Quoted.new(Time.iso8601(v).utc.strftime("%Y-%m-%d %H:%M:%S.%6N"))  # Quoted: skip AR's own cast
end

# AR writes whole-second SQLite timestamps without the fraction; widen them to loco's text format so both
# sides hold and compare the same bytes (N7).
def ts_fixup
  return unless ENV["QGEN_N7"] == "1" && ActiveRecord::Base.connection.adapter_name =~ /sqlite/i
  TS_COLS.each do |c|
    ActiveRecord::Base.connection.execute("UPDATE posts SET #{c} = #{c} || '.000000' WHERE #{c} IS NOT NULL AND #{c} NOT LIKE '%.%'")
  end
end

# Arel node for a filter. Comparison nodes go through Arel so the quoting is AR's own.
def node(t, f)
  k, v = f.first
  at = t.arel_table
  case k
  when "and" then v.empty? ? Arel::Nodes::True.new : Arel::Nodes::Grouping.new(v.map { |x| node(t, x) }.reduce { |a, b| a.and(b) })
  when "or" then v.empty? ? Arel::Nodes::False.new : Arel::Nodes::Grouping.new(v.map { |x| node(t, x) }.reduce { |a, b| a.or(b) })
  when "not" then Arel::Nodes::Not.new(node(t, v))
  when "cmp"
    c = at[v["col"]]
    val = tsv(v["col"], v["val"])
    case v["op"]
    when "eq" then c.eq(val) when "ne" then c.not_eq(val) when "lt" then c.lt(val)
    when "le" then c.lteq(val) when "gt" then c.gt(val) when "ge" then c.gteq(val)
    end
  when "in" then at[v["col"]].in(v["vals"].map { |x| tsv(v["col"], x) })
  when "like" then Arel::Nodes::Matches.new(at[v["col"]], Arel::Nodes.build_quoted(v["pat"]), nil, true)
  when "null" then v["is"] ? at[v["col"]].eq(nil) : at[v["col"]].not_eq(nil)
  when "rel" then rel_node(t, v)
  when "insub" then insub_node(t, v)
  else raise "filter kind #{k}"
  end
end

REL = { ["authors", "posts"] => ["posts", :author_id, :id], ["posts", "author"] => ["authors", :id, :author_id],
        ["posts", "comments"] => ["comments", :post_id, :id], ["comments", "post"] => ["posts", :id, :post_id] }.freeze

# exists/missing/any over a relation: a correlated EXISTS subquery (any adds the target filter)
def rel_node(t, v)
  tn, fk_t, fk_s = REL.fetch([t.table_name, v["rel"]])
  tm = MODELS.fetch(tn)
  sub = (v["kind"] == "any" ? tm.where(node(tm, v["where"])) : tm.all).where(tm.arel_table[fk_t].eq(t.arel_table[fk_s]))
  ex = sub.arel.exists
  v["kind"] == "missing" ? Arel::Nodes::Not.new(ex) : ex
end

INSUB = { ["authors", nil] => ["posts", :author_id, :id], ["posts", "author_id"] => ["authors", :id, :author_id],
          ["posts", nil] => ["comments", :post_id, :id], ["comments", nil] => ["posts", :id, :post_id] }.freeze

def insub_node(t, v)
  tn, tcol, own = INSUB.fetch([t.table_name, v["via"]])
  tm = MODELS.fetch(tn)
  q = tm.where(node(tm, v["where"])).select(tm.arel_table[tcol])
  n = t.arel_table[own].in(q.arel)
  v["neg"] ? Arel::Nodes::Not.new(n) : n
end

LIFTABLE = %w[exists missing].freeze
def split_lifts(f)
  k, v = f.first
  return [nil, [v]] if k == "rel" && LIFTABLE.include?(v["kind"])
  return split_lifts(v[0]) if k == "or" && v.size == 1 # Loco: a one-operand `or` is its operand, lift included
  return [f, []] unless k == "and"
  parts = v.map { |x| split_lifts(x) }
  rest = parts.map(&:first).compact
  [rest.empty? ? nil : { "and" => rest }, parts.flat_map(&:last)]
end

def run(tree)
  t = MODELS.fetch(tree["table"])
  rel = t.all
  if tree["where"]
    rest, lifts = split_lifts(tree["where"])
    # Loco's top-level exists/missing is Rails' where.associated / where.missing: a join, so rows repeat per match
    lifts.each do |v|
      rel = v["kind"] == "missing" ? rel.where.missing(v["rel"].to_sym) : rel.where.associated(v["rel"].to_sym)
    end
    rel = rel.where(node(t, rest)) if rest
  end
  (tree["order"] || []).each { |o| rel = rel.order(t.arel_table[o["col"]].send(o["dir"] == "desc" ? :desc : :asc)) }
  rel = rel.limit(tree["limit"]) if tree["limit"]
  rel = rel.offset(tree["offset"]) if tree["offset"]
  rel = rel.distinct if tree["distinct"]
  if (j = tree["join"])
    rel = j["kind"] == "left" ? rel.left_joins(j["rel"].to_sym) : rel.joins(j["rel"].to_sym)
  end
  case tree["op"] || "rows"
  when "group"
    g = rel.group(t.arel_table[tree["group"]])
    g = g.having(Arel.sql("COUNT(*) >= #{tree["having"].to_i}")) if tree["having"]
    return g.count.map { |k, n| [k, n] }
  when "agg", "gagg"
    col = t.arel_table[tree["col"]]
    fn = {"sum" => :sum, "min" => :minimum, "max" => :maximum, "avg" => :average}.fetch(tree["fn"])
    norm = ->(v) { v.nil? ? nil : (tree["fn"] == "avg" ? (v.to_f * 1e6).round / 1e6 : v.to_i) }
    if tree["op"] == "agg"
      v = rel.except(:order).public_send(fn, tree["col"])
      return norm.(v)
    end
    g = rel.group(t.arel_table[tree["group"]])
    g = g.having(Arel.sql("COUNT(*) >= #{tree["having"].to_i}")) if tree["having"]
    return g.public_send(fn, tree["col"]).map { |k, v| [k, norm.(v)] }
  when "preload"
    reflection = t.reflect_on_association(tree["rel"].to_sym)
    return rel.includes(tree["rel"].to_sym).map { |r| a = r.public_send(tree["rel"]); { "id" => r.id, "ids" => (a.respond_to?(:map) ? a.map(&:id) : [a&.id].compact).sort } }
  when "rows" then rel.map { |r| COLS[tree["table"]].to_h { |c| [c, jv(r[c])] } }
  when "ids" then rel.map(&:id)
  when "count" then rel.except(:limit, :offset, :order).then { |r| tree["limit"] || tree["offset"] ? t.from(rel.except(:order).arel.as("q")).count : r.count }
  when "exists" then rel.exists?
  else raise "op #{tree["op"]}"
  end
end

def row_json(table, r)
  COLS[table].to_h { |c| [c, jv(r[c])] }
end

def refv(v, made)
  return v unless v.is_a?(Hash) && v.key?("ref")
  made[v["ref"]] or raise "ref #{v["ref"]} has no row"
end

# One write step. `made` maps a create step's `as` label to the id it got.
def step(s, made)
  t = MODELS.fetch(s["table"])
  case s["w"]
  when "create"
    attrs = (s["vals"] || {}).to_h { |c, v| [c, refv(v, made)] }
    r = t.create!(attrs)
    made[s["as"]] = r.id if s["as"]
    ts_fixup
    "created"
  when "update"
    sets, binds = [], []
    s["set"].each do |c, v|
      if v.is_a?(Hash) && v.key?("inc") then sets << "#{c} = #{c} + ?"; binds << v["inc"]
      # A timestamp string is cast as a typed attribute would be, so it is stored as Rails quotes a Time
      else sets << "#{c} = ?"; binds << (TS_COLS.include?(c) && v.is_a?(String) ? Time.iso8601(v) : v) end
    end
    n = t.where(node(t, s["where"])).update_all([sets.join(", "), *binds])
    ts_fixup
    n
  when "delete" then t.where(node(t, s["where"])).delete_all
  when "reassign"
    to = refv(s["to"], made)
    rows = t.where(node(t, s["where"])).order(:id).to_a
    rows.each { |r| r.update!(author_id: to) }
    rows.size
  when "destroy" then t.where(node(t, s["where"])).destroy_all.size
  when "assoc" then t.where(node(t, s["where"])).order(:id).map { |r| x = r.public_send(s["rel"]); x.respond_to?(:count) ? x.count : (x.nil? ? 0 : 1) }
  when "count" then t.where(node(t, s["where"])).count
  else raise "step #{s["w"]}"
  end
end

# A sequence runs inside one transaction that is rolled back at the end. Every top-level step is
# its own savepoint: a failing step undoes itself and the sequence goes on; a tx block ends in
# commit or rollback, and a failing sub-step rolls it back.
def run_seq(tree)
  made, out, dump = {}, [], nil
  ActiveRecord::Base.transaction do
    tree["seq"].each do |s|
      if s["w"] == "tx"
        res, failed = [], false
        ActiveRecord::Base.transaction(requires_new: true) do
          s["steps"].each do |sub|
            begin
              res << step(sub, made)
            rescue => e
              res << { "err" => e.message }; failed = true; break
            end
          end
          raise ActiveRecord::Rollback if failed || s["end"] == "rollback"
        end
        out << { "tx" => res, "failed" => failed }
      else
        begin
          out << ActiveRecord::Base.transaction(requires_new: true) { step(s, made) }
        rescue => e
          out << { "err" => e.message }
        end
      end
    end
    dump = MODELS.to_h { |name, m| [name, m.order(:id).map { |r| row_json(name, r) }] }
    raise ActiveRecord::Rollback
  end
  { "steps" => out, "dump" => dump }
end

$stdin.each_line do |line|
  next if line.strip.empty?
  begin
    tree = JSON.parse(line)
    puts JSON.generate({ "ok" => tree.key?("seq") ? run_seq(tree) : run(tree) })
  rescue => e
    puts JSON.generate({ "err" => e.message })
  end
end
