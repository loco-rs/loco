# schemadumpx, ActiveRecord side: `SchemaDumper.dump` reduced to the structure the Loco side builds from its dump text.
require "active_record"
require "json"
require "stringio"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

def dump_text
  io = StringIO.new
  ActiveRecord::SchemaDumper.dump(ActiveRecord::Base.connection_pool, io)
  io.string
end

TYPE = { "string" => "string", "text" => "text", "integer" => "integer", "bigint" => "bigint", "float" => "float",
         "decimal" => "decimal", "boolean" => "boolean", "date" => "date", "datetime" => "datetime", "time" => "time",
         "binary" => "binary", "json" => "json", "jsonb" => "json" }.freeze

def norm_default(raw)
  t = raw.to_s.strip.delete_prefix('"').delete_suffix('"').delete_prefix("'").delete_suffix("'")
  Float(t)
rescue ArgumentError, TypeError
  t
end

def opts(rest)
  h = {}
  rest.to_s.scan(/(\w+): ("(?:[^"\\]|\\.)*"|\[[^\]]*\]|[^,\s]+)/) { |k, v| h[k] = v }
  h
end

def parse(text)
  tables = {}
  cur = nil
  text.each_line do |line|
    l = line.strip
    if (m = l.match(/\Acreate_table "([^"]+)"/))
      cur = { "columns" => [{ "name" => "id", "type" => "bigint", "pk" => true }], "indexes" => [], "checks" => [], "fks" => [] }
      tables[m[1]] = cur
    elsif (m = l.match(/\Aadd_foreign_key "([^"]+)", "([^"]+)"(?:, (.*))?\z/))
      o = opts(m[3])
      fk = { "column" => nil, "to" => m[2] }
      fk["on_delete"] = o["on_delete"].delete_prefix(":") if o["on_delete"]
      fk["column"] = o["column"] ? o["column"].delete('"') : "#{m[2].delete_suffix("s")}_id"
      tables[m[1]]["fks"] << fk
    elsif cur && (m = l.match(/\At\.index (\[[^\]]*\]), (.*)\z/))
      o = opts(m[2])
      ix = { "columns" => JSON.parse(m[1]), "unique" => o["unique"] == "true" }
      ix["name"] = o["name"].delete('"') if o["name"]
      ix["where"] = o["where"].delete('"').downcase.delete(" ") if o["where"]
      cur["indexes"] << ix
    elsif cur && (m = l.match(/\At\.check_constraint "((?:[^"\\]|\\.)*)", name: "([^"]+)"/))
      cur["checks"] << { "name" => m[2], "expr" => m[1].delete(" ") }
    elsif cur && (m = l.match(/\At\.(\w+) "([^"]+)"(?:, (.*))?\z/))
      type = TYPE[m[1]] || "other"
      o = opts(m[3])
      type = "smallint" if type == "integer" && o["limit"] == "2"
      col = { "name" => m[2], "type" => type, "null" => o["null"] != "false" }
      col["limit"] = o["limit"].to_i if o["limit"] && type == "string"
      col["precision"] = o["precision"].to_i if o["precision"]
      col["scale"] = o["scale"].to_i if o["scale"]
      col["default"] = norm_default(o["default"]) if o.key?("default")
      col["comment"] = o["comment"].delete('"') if o["comment"]
      cur["columns"] << col
    end
  end
  tables
end

STEPS = {}
STEPS["D01"] = -> { parse(dump_text).transform_values { |t| t["columns"] } }
STEPS["D02"] = -> { parse(dump_text).transform_values { |t| t["indexes"] } }
STEPS["D03"] = -> { parse(dump_text).transform_values { |t| { "fks" => t["fks"], "checks" => t["checks"] } } }

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
