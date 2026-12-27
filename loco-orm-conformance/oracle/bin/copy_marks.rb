# frozen_string_literal: true

# Copies the `schema_queries_volatile` marks of a fresh recording into existing traces and leaves every other byte.
# Only adds marks: how many schema queries a test runs depends on the tests before it and on threads, so a recording in
# which the two passes agree does not show that the count is stable.
# Usage: ruby bin/copy_marks.rb OLD NEW   (two directories like traces/)
require "json"
Encoding.default_external = Encoding::UTF_8

MARK = "schema_queries_volatile"

old_root, new_root = ARGV
abort "usage: copy_marks.rb OLD NEW" unless new_root
Dir.chdir(new_root) { Dir["{sqlite,postgres,sqlite-rev}/**/*.json"] }.sort.each do |rel|
  path = File.join(old_root, rel)
  next puts("#{rel}: not in #{old_root}") unless File.exist?(path)
  text = File.read(path)
  old = JSON.parse(text)
  marked = JSON.parse(File.read(File.join(new_root, rel)))["tests"].select { |t| t[MARK] }.map { |t| t["id"] }
  tests = old["tests"].select { |t| marked.include?(t["id"]) && !t[MARK] }
  next if tests.empty?
  ids = tests.map { |t| t["id"] }
  tests.each { |t| t[MARK] = true }
  # A test is an object with four spaces before its braces; the mark goes after its last line, where the recorder puts it.
  text = text.gsub(/^    \{\n(.*?)\n    \}(,?)$/m) do |all|
    ids.include?(JSON.parse("{#{$1}}")["id"]) ? "    {\n#{$1},\n      \"#{MARK}\": true\n    }#{$2}" : all
  end
  abort "#{path}: the marks do not fit in" unless JSON.parse(text) == old
  File.write(path, text)
  puts "#{rel}: #{tests.size} marked"
end
