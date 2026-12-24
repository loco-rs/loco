# frozen_string_literal: true

# Counts over the recorded traces, per area (inscope.tsv) and adapter:
# files, tests ran, passed in Rails, assertions recorded, volatile, opaque.
# Usage: ruby bin/stats.rb   (prints a Markdown table)

require "json"
Encoding.default_external = Encoding::UTF_8

HERE = File.expand_path("..", __dir__)
areas = File.readlines(File.join(HERE, "inscope.tsv"), chomp: true).to_h { |l| l.split("\t").reverse }

def count(paths)
  c = Hash.new(0)
  paths.each do |p|
    d = JSON.parse(File.read(p))
    c[:files] += 1
    d["tests"].each do |t|
      c[:tests] += 1
      c[:passed] += 1 if t["outcome"] == "pass"
      c[:skipped] += 1 if t["outcome"] == "skip"
      c[:flaky] += 1 if t["flaky"] || t["unstable"]
      items = t["assertions"] || t["compiles"] || []
      c[:items] += items.size
      c[:volatile] += items.count { |i| i["volatile"] }
      c[:opaque] += items.count { |i| i["opaque"] }
      c[:with_sql] += 1 if t["compiles"]&.any?
    end
  end
  c
end

def row(label, c)
  "| #{label} | #{c[:files]} | #{c[:tests]} | #{c[:passed]} | #{c[:skipped]} | #{c[:flaky]} | #{c[:items]} | #{c[:volatile]} | #{c[:opaque]} |"
end

puts "| area | files | tests ran | passed in Rails | skipped | flaky/unstable | assertions | volatile | opaque |"
puts "|---|---:|---:|---:|---:|---:|---:|---:|---:|"
arel = Dir[File.join(HERE, "traces/arel/**/*.json")]
unless arel.empty?
  c = count(arel)
  puts row("arel (compiles; #{c[:with_sql]} tests produced SQL)", c)
end
am = Dir[File.join(HERE, "traces/am/**/*.json")]
puts row("activemodel", count(am)) unless am.empty?
%w[sqlite postgres mysql].each do |dir|
  files = Dir[File.join(HERE, "traces", dir, "**/*.json")]
  next if files.empty?
  by_area = files.group_by { |f|
    rel = f.delete_prefix(File.join(HERE, "traces", dir) + "/").sub(/\.json\z/, ".rb")
    areas.fetch(rel.start_with?("activejob/") ? "test/#{rel}" : "test/cases/#{rel}", "other")
  }
  by_area.sort.each { |area, fs| puts row("#{dir} / #{area}", count(fs)) }
  puts row("**#{dir} total**", count(files))
end
