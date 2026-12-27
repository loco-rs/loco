# frozen_string_literal: true

# Merges two fixture dumps (dump.sh runs bin/dump.rb twice) into OUT_DIR: rows
# are taken from run A; per table, columns whose values differ between the runs
# (fixture timestamps default to the load time) are listed in
# "volatile_columns". Usage: ruby bin/merge_fixtures.rb A_DIR B_DIR OUT_DIR
require "json"
require "fileutils"
a_dir, b_dir, out_dir = ARGV
FileUtils.mkdir_p(out_dir)
# An error message names the Rails checkout: it is written as /rails, as in the traces (merge_runs.rb).
RAILS = ENV["ORACLE_AR_ROOT"].to_s.delete_suffix("/activerecord")

def read_dump(path)
  text = File.read(path, encoding: "UTF-8")
  text = text.gsub(RAILS, "/rails") unless RAILS.empty?
  JSON.parse(text)
end

Dir[File.join(a_dir, "*.json")].sort.each do |pa|
  base = File.basename(pa)
  a = read_dump(pa)
  pb = File.join(b_dir, base)
  b = File.exist?(pb) ? read_dump(pb) : {}
  if a["tables"]
    bt = (b["tables"] || []).to_h { |t| [t["table"], t] }
    a["tables"].each do |t|
      o = bt[t["table"]]
      vol = []
      if o.nil? || o["rows"].size != t["rows"].size
        t["volatile_rows"] = true
      else
        t["rows"].zip(o["rows"]).each { |ra, rb| ra.each_key { |k| vol << k if ra[k] != rb[k] } }
      end
      t["volatile_columns"] = vol.uniq.sort
    end
  end
  File.write(File.join(out_dir, base), JSON.pretty_generate(a) + "\n")
end
