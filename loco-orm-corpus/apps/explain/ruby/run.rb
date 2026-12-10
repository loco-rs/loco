# explain, ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [X01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)
ActiveRecord.default_timezone = :utc

class Author < ActiveRecord::Base
  has_many :posts
end

class Post < ActiveRecord::Base
  belongs_to :author
end

PLAN_DROP = /\A(Planning|Execution) Time|\APlanning:|\ABuffers:|\ASort Method|\AHeap Fetches|\AJIT|\AStorage|\ASettings:|\A\s*\z/

def json_nodes(node, out)
  case node
  when Array then node.each { |n| json_nodes(n, out) }
  when Hash
    if node.key?("Node Type")
      out << [node["Node Type"], node["Relation Name"], node["Index Name"]].compact.join(" ")
    end
    node.each_value { |v| json_nodes(v, out) if v.is_a?(Array) || v.is_a?(Hash) }
  end
end

def norm_plan(lines)
  if DIALECT == :sqlite
    lines.reject(&:empty?).map { |l| l.split("|", 4)[3].to_s.sub(/ \(~\d+ rows\)\z/, "") }
  else
    lines = lines.dup
    lines.pop while lines.last == ""
    body = lines[2...-1] || []
    text = body.map { |l| l.sub(/\A /, "") }
    if text.first.to_s.start_with?("[")
      nodes = []
      json_nodes(JSON.parse(text.join("\n")), nodes)
      return nodes
    end
    text.reject { |l| l.strip =~ PLAN_DROP }
        .map { |l| l.sub(/\s+\(cost=.*\z/, "").sub(/\s+\(never executed\)\z/, "") }
  end
end

def norm_header(line)
  clause = line[/\AEXPLAIN(?: for:| \([^)]*\))?/]
  rest = line[(clause.size + 1)..]
  sql, sep, binds = rest.rpartition(" [[")
  if sep.empty?
    sql = rest
    values = []
  else
    values = ('[' + binds).scan(/\[(?:"[^"]*"|nil), ((?:"[^"]*")|[^\],]*)\]/).flatten
  end
  sql = sql.sub(/\ASELECT (DISTINCT )?.*? FROM /, 'SELECT \1* FROM ').gsub("LEFT OUTER JOIN", "LEFT JOIN")
  { "clause" => clause, "sql" => sql, "binds" => values }
end

def shape(text)
  entries = []
  text.each_line do |l|
    l = l.chomp
    if l.start_with?("EXPLAIN")
      entries << [l, []]
    elsif entries.last
      entries.last[1] << l
    end
  end
  entries.map { |h, body| norm_header(h).merge("plan" => norm_plan(body)) }
end

STEPS = {}

STEPS["X01"] = -> { shape(Author.where(id: 1).explain.inspect) }

STEPS["X02"] = lambda do
  shape(Author.joins(:posts).where(posts: { title: "a" }).order(:name).limit(2).explain.inspect)
end

STEPS["X03"] = -> { shape(Author.where(id: 1).includes(:posts).explain.inspect) }

STEPS["X04"] = -> { shape(Author.includes(:posts).order(:id).explain.inspect) }

STEPS["X05"] = -> { shape(Author.eager_load(:posts).where(id: 1).explain.inspect) }

# X06 explain on the read methods: the statements they run.
STEPS["X06"] = lambda do
  { "count" => shape(Post.where(author_id: 1).explain.count.inspect),
    "pluck" => shape(Post.order(:id).explain.pluck(:title).inspect),
    "first" => shape(Author.all.explain.first.inspect),
    "sum" => shape(Post.all.explain.sum(:likes).inspect),
    "maximum" => shape(Post.where(author_id: [1, 2]).explain.maximum(:id).inspect) }
end

# X07 PostgreSQL options; SQLite ignores them.
STEPS["X07"] = lambda do
  rel = -> { Post.where(author_id: 1).order(:id) }
  { "analyze" => shape(rel.call.explain(:analyze).inspect),
    "verbose" => shape(rel.call.explain(:verbose).inspect),
    "buffers" => shape(rel.call.explain(:analyze, :buffers).inspect),
    "strings" => shape(rel.call.explain("VERBOSE", "ANALYZE", "FORMAT JSON").inspect),
    "json" => shape(rel.call.explain("FORMAT JSON").inspect),
    "costs_off" => shape(rel.call.explain("COSTS OFF").inspect) }
end

STEPS["X08"] = lambda do
  shape(Author.where(id: 1).includes(:posts).explain(:analyze).inspect)
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  value = begin
    f.call
  rescue => e
    { "error" => "#{e.class}:#{e.message[0, 80]}" }
  end
  puts JSON.generate({ "step" => id, "value" => value })
end
