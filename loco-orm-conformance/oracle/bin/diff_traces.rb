# frozen_string_literal: true

# Compares fresh recordings with the committed traces and sorts every difference into a class.
#
#   ruby bin/diff_traces.rb [--list] [--strict] OLD NEW [REL ...]
#
# OLD and NEW are trace roots (`traces/`), REL limits the comparison to `sqlite/enum_test.json` and so on.
#
# Classes:
#   volatile  the item is marked volatile where it differs (clock, random ids, order-dependent ids), or the test is in
#             varies.tsv with the field that differs
#   marks     the recorded values agree, only the volatile marks differ
#   detail    the same object, recorded with more (`__opaque` became `__struct`, `__object`, ..., or a line number)
#   order     the same members in another order, in a test named in unordered.tsv
#   answer    anything else: Rails gave another answer, or the test ran otherwise
#
# --list prints each `marks`, `detail` and `answer` difference (for `marks`, the marks of OLD and of NEW). --strict
# takes only the marks of OLD: a value that differs where the committed trace has no mark is an answer. That is what
# the rotating check uses (check_sample.sh), and with it the exit status is 1 when there is any `detail` or `answer`
# difference. --self-test checks the comparison itself.
require "json"
Encoding.default_external = Encoding::UTF_8

module TraceDiff
  MARKS = %w[volatile volatile_paths statements_volatile].freeze
  TAGS = %w[__opaque __struct __object __type __node __column __where_clause __pairs].freeze
  UNORDERED = File.readlines(File.join(__dir__, "../unordered.tsv"), chomp: true)
    .reject { |l| l.start_with?("#") }.to_h { |l| l.split("\t", 2) }.freeze
  VARIES = File.readlines(File.join(__dir__, "../varies.tsv"), chomp: true)
    .reject { |l| l.start_with?("#") }.to_h { |l| id, fields, = l.split("\t"); [id, fields.split] }.freeze
  LOG_LINE = /\A[A-Z], \[\S+ #\d+\]/
  module_function

  # What moves in any test. The fixtures switch the triggers of every table off and on, also of those that other tests
  # left behind; a logged statement has its time; and the position of a match in a log line depends on the number of
  # digits of the process id.
  def steady(value)
    case value
    when Array then value.map { |v| steady(v) }
    when Hash
      out = value.transform_values { |v| steady(v) }
      if out["kind"] == "assert_match" && LOG_LINE.match?(out["value"].to_s) && out["inner"].is_a?(Array)
        out["inner"] = out["inner"].map { |i| i["value"].is_a?(Integer) ? i.merge("value" => "position") : i }
      end
      out
    when String
      value.gsub(/(?:ALTER TABLE \S+ (DISABLE|ENABLE) TRIGGER ALL;?)+/, 'ALTER TABLE .. \1 TRIGGER ALL')
        .gsub(/\(\d+\.\d+ms\)/, "(..ms)")
    else value
    end
  end

  # A test of unordered.tsv with every list sorted, and its assertions sorted within one line.
  def sorted(value)
    case value
    when Array then value.map { |v| sorted(v) }.sort_by(&:to_json)
    when Hash then value.transform_values { |v| sorted(v) }
    else value
    end
  end

  def canonical(test)
    items = (test["assertions"] || []).group_by { |i| [i["line"], i["at"], i["kind"]] }.flat_map do |_, same|
      same.map { |i| sorted(i.except("occurrence")) }.sort_by(&:to_json).each_with_index.map { |i, n| i.merge("occurrence" => n) }
    end
    test.merge("assertions" => items)
  end

  # A difference of two monotonic clock readings is rounded by the size of the readings (the machine's uptime).
  def rounding?(x, y)
    x.is_a?(Float) && y.is_a?(Float) && (x - y).abs < 1e-9
  end

  # [path, old, new] wherever two values differ.
  def diff(x, y, path = "", out = [])
    if x.is_a?(Hash) && y.is_a?(Hash) && x.keys.sort == y.keys.sort
      x.each_key { |k| diff(x[k], y[k], path.empty? ? k.to_s : "#{path}.#{k}", out) }
    elsif x.is_a?(Array) && y.is_a?(Array) && x.size == y.size
      x.each_index { |i| diff(x[i], y[i], "#{path}[#{i}]", out) }
    elsif x != y && !rounding?(x, y)
      out << [path, x, y]
    end
    out
  end

  def covered?(path, marks)
    marks.any? { |m| path == m || path.start_with?("#{m}.", "#{m}[") || m.start_with?("#{path}.", "#{path}[") }
  end

  def item_marks(item)
    return [] unless item
    paths = item["volatile_paths"] || []
    # An item that only one pass recorded has no paths: the whole of it is volatile.
    paths = %w[value expected inner dialects own passed] if item["volatile"] && paths.empty?
    paths
  end

  def detail?(old, new)
    old.is_a?(Hash) && old.key?("__opaque") && !(new.is_a?(Hash) && new.key?("__opaque"))
  end

  def compare_item(old, new, strict)
    out = []
    marks = item_marks(old) | (strict ? [] : item_marks(new))
    st_volatile = old["statements_volatile"] || (!strict && new["statements_volatile"])
    a = old.except("statements", "opaque", *MARKS)
    b = new.except("statements", "opaque", *MARKS)
    (a.keys | b.keys).each do |k|
      diff(a[k], b[k], k).each do |path, x, y|
        # Two objects the old recorder could not tell apart had no `equal`; it comes with their detail.
        more = detail?(x, y) || (k == "equal" && old["opaque"] && !old.key?("equal"))
        out << [covered?(path, marks) ? :volatile : (more ? :detail : :answer), path, x, y]
      end
    end
    if old["statements"] != new["statements"]
      diff(old["statements"], new["statements"], "statements").each { |p, x, y| out << [st_volatile ? :volatile : :answer, p, x, y] }
    end
    out << [:marks, "", old.slice(*MARKS), new.slice(*MARKS)] if out.empty? && MARKS.any? { |m| old[m] != new[m] }
    out
  end

  # Yields [class, test id, item key, path, old, new].
  def compare(old, new, strict)
    out = []
    a = old["tests"].to_h { |t| [t["id"], t] }
    b = new["tests"].to_h { |t| [t["id"], t] }
    (a.keys | b.keys).each do |id|
      x, y = steady(a[id]), steady(b[id])
      varies = VARIES.fetch(id, [])
      next out << [:answer, id, "test", "present", !x.nil?, !y.nil?] unless x && y
      if UNORDERED.key?(id) && x != y
        x, y = canonical(x), canonical(y)
        out << [:order, id, "test", "", nil, nil] if x == y
      end
      loose = x["flaky"] || x["unstable"] || (!strict && (y["flaky"] || y["unstable"]))
      mark = "schema_queries_volatile"
      out << [:marks, id, "test", mark, x[mark], y[mark]] if x[mark] != y[mark]
      %w[line outcome message trailing_statements schema_queries flaky unstable].each do |k|
        next if x[k] == y[k]
        noisy = k == "schema_queries" && (varies.include?(k) || x["schema_queries_volatile"] || (!strict && y["schema_queries_volatile"]))
        out << [loose || noisy ? :volatile : :answer, id, "test", k, x[k], y[k]]
      end
      (x.keys | y.keys).select { |k| x[k].is_a?(Array) || y[k].is_a?(Array) }.each do |field|
        key = ->(i) { [i["line"], i["at"], i["occurrence"], i["kind"], i["node"]].join("/") }
        if field == "nested" && x[field].nil?
          # The old recorder did not say which assertions came from a test run inside this one.
          next out << [:detail, id, field, "", nil, y[field]]
        end
        if field == "subjects"
          diff(x[field], y[field], field).each { |p, v, w| out << [:answer, id, field, p, v, w] }
          next
        end
        i, j = [x, y].map { |t| n = Hash.new(0); (t[field] || []).to_h { |it| k = key.(it); ["#{k}##{n[k] += 1}", it] } }
        # An assertion in a shared test file once had no line: pair it, in order, with the one that has it now.
        lost = i.keys.select { |k| i[k]["line"].nil? && !j.key?(k) }
        fresh = j.keys.reject { |k| i.key?(k) }
        if lost.any? && lost.size == fresh.size && lost.zip(fresh).all? { |v, w| i[v]["kind"] == j[w]["kind"] }
          lost.zip(fresh).each do |v, w|
            out << [:detail, id, "#{field} L#{w}", "line", nil, j[w]["line"]]
            i[w] = i.delete(v).merge(j[w].slice("line", "at", "occurrence"))
          end
        end
        (i.keys | j.keys).each do |k|
          if i[k] && j[k]
            compare_item(i[k], j[k], strict).each do |c|
              kind = c[0] == :answer && varies.include?(c[1][/\A\w+/]) ? :volatile : c[0]
              out << [kind, id, "#{field} L#{k}", *c[1..]]
            end
          else
            vol = loose || varies.include?("present") || i[k]&.fetch("volatile", nil) || (!strict && j[k]&.fetch("volatile", nil))
            out << [vol ? :volatile : :answer, id, "#{field} L#{k}", "present", !i[k].nil?, !j[k].nil?]
          end
        end
      end
    end
    out
  end
end

if $PROGRAM_NAME == __FILE__
  if ARGV == ["--self-test"]
    trace = ->(test, item = {}) { { "tests" => [{ "id" => "T#a", "schema_queries" => 1, "assertions" => [{ "line" => 1, "value" => 2 }.merge(item)] }.merge(test)] } }
    {
      [{}, {}] => [],
      [{ "schema_queries_volatile" => true }, {}] => [[:marks, "schema_queries_volatile", nil, true]],
      [{ "schema_queries_volatile" => true, "schema_queries" => 3 }, {}] => [[:marks, "schema_queries_volatile", nil, true], [:answer, "schema_queries", 1, 3]],
      [{}, { "volatile" => true }] => [[:marks, "", {}, { "volatile" => true }]],
      [{}, { "value" => 3 }] => [[:answer, "value", 2, 3]],
    }.each do |fresh, want|
      got = TraceDiff.compare(trace.({}), trace.(*fresh), true).map { |c, _, _, *rest| [c, *rest] }
      abort "#{fresh}: #{got}, not #{want}" unless got == want
    end
    # A listed field may differ, the others may not.
    named = TraceDiff::VARIES.find { |_, fields| fields == ["statements"] }.first
    test = ->(item, id = named) { { "tests" => [{ "id" => id, "outcome" => "pass", "assertions" => [{ "line" => 1 }.merge(item)] }] } }
    one = ->(x, y, id = named) { TraceDiff.compare(test.(x, id), test.(y, id), true).map(&:first) }
    log = ->(pid, at) { { "kind" => "assert_match", "value" => "D, [2026-01-01T00:00:00.1 ##{pid}] DEBUG -- : x", "inner" => [{ "value" => at }] } }
    triggers = ->(*tables) { { "statements" => [{ "sql" => tables.map { |t| "ALTER TABLE \"#{t}\" DISABLE TRIGGER ALL" }.join(";") }] } }
    {
      [{ "statements" => [1] }, { "statements" => [2] }] => [:volatile],
      [{ "statements" => [1] }, { "statements" => [2] }, "T#a"] => [:answer],
      [{ "value" => 1 }, { "value" => 2 }] => [:answer],
      [triggers.("a"), triggers.("a", "b"), "T#a"] => [],
      [{ "value" => "Load (0.1ms)  SELECT 1" }, { "value" => "Load (12.3ms)  SELECT 1" }, "T#a"] => [],
      [{ "value" => "Load (0.1ms)  SELECT 1" }, { "value" => "Load (0.1ms)  SELECT 2" }, "T#a"] => [:answer],
      [log.(1234, 5), log.(1234, 6), "T#a"] => [],
      [log.(1234, 5), log.(1234, nil), "T#a"] => [:answer],
    }.each { |args, want| (got = one.(*args)) == want or abort "#{args}: #{got}, not #{want}" }
    ids = Dir[File.join(__dir__, "../traces/{sqlite,postgres}/**/*.json")].flat_map { |f| File.read(f).scan(/^      "id": (".*"),$/).map { |(id)| JSON.parse(id) } }
    gone = (TraceDiff::VARIES.keys | TraceDiff::UNORDERED.keys) - ids
    abort "not in any trace: #{gone}" if gone.any?
    puts "diff_traces.rb self-test: ok"
    exit
  end
  list = ARGV.delete("--list")
  strict = ARGV.delete("--strict")
  old_root, new_root, *rels = ARGV
  abort "usage: diff_traces.rb [--list] [--strict] OLD NEW [REL ...]" unless new_root
  if rels.empty?
    rels = [old_root, new_root].flat_map { |r| Dir.chdir(r) { Dir["{arel,sqlite,postgres,sqlite-rev}/**/*.json"] } }.uniq.sort
  end
  totals = Hash.new(0)
  files = Hash.new(0)
  rels.each do |rel|
    o, n = File.join(old_root, rel), File.join(new_root, rel)
    unless File.exist?(o) && File.exist?(n)
      puts "#{rel}: only in #{File.exist?(o) ? "OLD" : "NEW"}"
      files["missing"] += 1
      next
    end
    found = TraceDiff.compare(JSON.parse(File.read(o)), JSON.parse(File.read(n)), strict)
    classes = found.map(&:first).tally
    classes.each { |k, v| totals[k] += v; files[k] += 1 }
    files[:changed] += 1 unless File.binread(o) == File.binread(n)
    next unless list
    found.each do |c, id, item, path, x, y|
      next unless %i[marks detail answer].include?(c)
      puts "#{c}\t#{rel}\t#{id.split("::", 2).last}\t#{item}\t#{path}\t#{x.to_json[0, 160]}\t#{y.to_json[0, 160]}"
    end
  end
  puts "differences: #{totals.map { |k, v| "#{k} #{v}" }.join(", ")}#{"none" if totals.empty?}"
  puts "files: #{rels.size} compared, #{files.map { |k, v| "#{k} #{v}" }.join(", ")}"
  exit 1 if strict && (totals[:detail] + totals[:answer] + files["missing"]).positive?
end
