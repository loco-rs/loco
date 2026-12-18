# qgen, ActiveRecord side: same JSON trees as qgen/loco, one result per line.
# usage: ruby ar.rb <sqlite-path | postgres-url> < trees.jsonl
require "json"
require_relative "../scripts/ar_connect"
ar_connect(ARGV[0], pool: 2)

class Author < ActiveRecord::Base; self.table_name = "authors"; has_many :posts, class_name: "Post", foreign_key: :author_id; end
class Post < ActiveRecord::Base; self.table_name = "posts"; belongs_to :author, class_name: "Author", foreign_key: :author_id, optional: true; has_many :comments, class_name: "Comment", foreign_key: :post_id; end
class Comment < ActiveRecord::Base; self.table_name = "comments"; belongs_to :post, class_name: "Post", foreign_key: :post_id, optional: true; end
MODELS = { "authors" => Author, "posts" => Post, "comments" => Comment }.freeze
COLS = { "authors" => %w[id name age active city], "posts" => %w[id author_id title views rating status],
         "comments" => %w[id post_id body likes flagged] }.freeze
OPS = { "eq" => "=", "ne" => "<>", "lt" => "<", "le" => "<=", "gt" => ">", "ge" => ">=" }.freeze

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
    val = v["val"]
    case v["op"]
    when "eq" then c.eq(val) when "ne" then c.not_eq(val) when "lt" then c.lt(val)
    when "le" then c.lteq(val) when "gt" then c.gt(val) when "ge" then c.gteq(val)
    end
  when "in" then at[v["col"]].in(v["vals"])
  when "like" then Arel::Nodes::Matches.new(at[v["col"]], Arel::Nodes.build_quoted(v["pat"]), nil, true)
  when "null" then v["is"] ? at[v["col"]].eq(nil) : at[v["col"]].not_eq(nil)
  else raise "filter kind #{k}"
  end
end

def run(tree)
  t = MODELS.fetch(tree["table"])
  rel = t.all
  rel = rel.where(node(t, tree["where"])) if tree["where"]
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
  when "preload"
    reflection = t.reflect_on_association(tree["rel"].to_sym)
    return rel.includes(tree["rel"].to_sym).map { |r| a = r.public_send(tree["rel"]); { "id" => r.id, "ids" => (a.respond_to?(:map) ? a.map(&:id) : [a&.id].compact).sort } }
  when "rows" then rel.map { |r| COLS[tree["table"]].to_h { |c| [c, r[c].then { |x| x == true ? true : x == false ? false : x }] } }
  when "ids" then rel.map(&:id)
  when "count" then rel.except(:limit, :offset, :order).then { |r| tree["limit"] || tree["offset"] ? t.from(rel.except(:order).arel.as("q")).count : r.count }
  when "exists" then rel.exists?
  else raise "op #{tree["op"]}"
  end
end

$stdin.each_line do |line|
  next if line.strip.empty?
  begin
    puts JSON.generate({ "ok" => run(JSON.parse(line)) })
  rescue => e
    puts JSON.generate({ "err" => e.message })
  end
end
