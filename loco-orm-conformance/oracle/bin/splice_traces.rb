# frozen_string_literal: true

# D402: copies the "typed" assertion entries of a fresh recording into an
# existing trace, leaving every other test and assertion byte-identical.
# Usage: ruby bin/splice_traces.rb FRESH.json EXISTING.json
# Prints one line per replaced entry: test-id line occurrence kind.
require "json"

# Empty lists and objects are printed as the existing trace has them: `[]`, or over several lines (older JSON versions).
def normalize(h, compact)
  text = JSON.pretty_generate(h).gsub(/\[\s*\n\s*\]/, "[]").gsub(/\{\s*\n\s*\}/, "{}")
  return "#{text}\n" if compact
  text.gsub(/^(\s*)(.*)\[\](,?)$/) { "#{$1}#{$2}[\n\n#{$1}]#{$3}" }
      .gsub(/^(\s*)(.*)\{\}(,?)$/) { "#{$1}#{$2}{\n#{$1}}#{$3}" } + "\n"
end

fresh_path, old_path = ARGV
abort "usage: splice_traces.rb FRESH EXISTING" unless old_path
fresh = JSON.parse(File.read(fresh_path))
old = JSON.parse(File.read(old_path))
by_id = old["tests"].to_h { |t| [t["id"], t] }
key = ->(a) { [a["line"], a["occurrence"], a["kind"]] }
n = 0
fresh["tests"].each do |ft|
  typed = (ft["assertions"] || []).select { |a| a["typed"] }
  next if typed.empty?
  ot = by_id[ft["id"]] or abort "#{ft["id"]}: not in #{old_path}"
  idx = ot["assertions"].each_with_index.to_h { |a, i| [key.(a), i] }
  typed.each do |a|
    i = idx[key.(a)] or abort "#{ft["id"]} #{key.(a).inspect}: no such assertion in #{old_path}"
    ot["assertions"][i] = a
    puts "#{File.basename(old_path)} #{ft["id"].split("::", 2).last} L#{a["line"]} ##{a["occurrence"]} #{a["kind"]}#{a["volatile"] ? " VOLATILE" : ""}#{a["opaque"] ? " OPAQUE" : ""}"
    n += 1
  end
end
File.write(old_path, normalize(old, File.binread(old_path).match?(/\[\],?$/n)))
warn "#{old_path}: #{n} entries spliced"
