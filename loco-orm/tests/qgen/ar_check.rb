# ActiveRecord leg of the random query tests. usage: ruby ar_check.rb dump.json out.json
# Rebuilds each dumped predicate tree with Arel on the dumped rows and records AR's answers.
require "active_record"
require "json"

dump = JSON.parse(File.read(ARGV[0]))
targets = { "sqlite" => { adapter: "sqlite3", database: ":memory:" } }
targets["pg"] = { url: ENV["ORM_PG_URL"] } if ENV["ORM_PG_URL"]

class Item < ActiveRecord::Base
  self.table_name = "qg_ar"
  self.locking_column = nil
end

def node(t, p)
  case p["t"]
  when "acmp", "bcmp"
    c = t[p["t"] == "acmp" ? :a : :b]
    c.public_send(%i[eq not_eq gt gteq lt lteq][p["op"]], p["v"])
  when "ain" then t[:a].in(p["v"])
  when "bin" then t[:b].in(p["v"])
  when "abetween" then t[:a].between(p["lo"]..p["hi"])
  when "bnull" then p["v"] ? t[:b].eq(nil) : t[:b].not_eq(nil)
  when "snull" then p["v"] ? t[:s].eq(nil) : t[:s].not_eq(nil)
  when "seq" then t[:s].eq(p["v"])
  when "slike" then t[:s].matches(p["v"], nil, true)
  when "flag" then t[:f].eq(p["v"])
  when "and" then Arel::Nodes::Grouping.new(Arel::Nodes::And.new(p["v"].map { |k| node(t, k) }))
  when "or" then Arel::Nodes::Grouping.new(Arel::Nodes::Or.new(p["v"].map { |k| node(t, k) }))
  when "not" then Arel::Nodes::Not.new(node(t, p["v"]))
  else raise "unknown node #{p['t']}"
  end
end

out = {}
targets.each do |name, cfg|
  ActiveRecord::Base.establish_connection(cfg)
  c = ActiveRecord::Base.connection
  c.execute("DROP TABLE IF EXISTS qg_ar")
  pk = name == "pg" ? "bigserial PRIMARY KEY" : "INTEGER PRIMARY KEY AUTOINCREMENT"
  int, bool = name == "pg" ? ["bigint", "boolean"] : ["INTEGER", "INTEGER"]
  c.execute("CREATE TABLE qg_ar (id #{pk}, a #{int} NOT NULL, b #{int}, s text, f #{bool} NOT NULL)")
  Item.reset_column_information
  dump["rows"].each { |id, a, b, s, f| Item.create!(id: id, a: a, b: b, s: s, f: f) }
  t = Item.arel_table
  out[name] = dump["trees"].map do |tr|
    n = node(t, tr["p"])
    {
      "n" => tr["n"],
      "ids" => Item.where(n).order(:id).pluck(:id),
      "not" => Item.where(Arel::Nodes::Not.new(Arel::Nodes::Grouping.new(n))).order(:id).pluck(:id),
      "ord" => Item.where(n).order(:a, :id).pluck(:id),
      "count" => Item.where(n).count,
      "grouped" => Item.where(n).group(:a).order(:a).pluck(:a, Arel.sql("COUNT(*)"), Arel.sql("SUM(b)"), Arel.sql("MIN(b)"), Arel.sql("MAX(b)")).map { |r| r.map { |v| v.nil? ? nil : v.to_i } },
      "b_nl" => Item.where(n).order(Arel.sql("b ASC NULLS LAST"), :id).pluck(:id),
      "s_nf" => Item.where(n).order(Arel.sql("s DESC NULLS FIRST"), :id).pluck(:id),
    }
  end
  c.execute("DROP TABLE qg_ar")
end
File.write(ARGV[1], JSON.generate(out))
