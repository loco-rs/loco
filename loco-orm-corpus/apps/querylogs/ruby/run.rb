# Querylogs, ActiveRecord side (XF, D1871). `ruby run.rb <sqlite-path|pg-url> [QL01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "erb"

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Note < ActiveRecord::Base; end

# The railtie turns query log tags on by adding QueryLogs as a query transformer.
ActiveRecord.query_transformers += [ActiveRecord::QueryLogs]

$sql = []
# schema reflection reads (name SCHEMA) are not part of the workload and Loco's are not reported to the statement hooks
ActiveSupport::Notifications.subscribe("sql.active_record") { |*, payload| $sql << payload[:sql] unless payload[:name] == "SCHEMA" }

# `$1` and `?` are the same placeholder; whitespace is one space.
def norm(s) = s.gsub(/\$\d+/, "?").split.join(" ")

KEYWORDS = %w[SELECT INSERT UPDATE DELETE BEGIN COMMIT ROLLBACK SAVEPOINT RELEASE].freeze
TXN = %w[BEGIN COMMIT ROLLBACK SAVEPOINT RELEASE].freeze

def describe(sql)
  comments = []
  rest = sql
  first_at = nil
  offset = 0
  while (start = rest.index("/*"))
    stop = rest[start..].index("*/")
    break unless stop

    comments << rest[start, stop + 2]
    first_at ||= offset + start
    offset += start + stop + 2
    rest = sql[offset..]
  end
  stripped = comments.reduce(sql.dup) { |s, c| s.sub(c, "") }
  stripped = norm(stripped)
  kind = stripped.split.first&.upcase
  return nil unless KEYWORDS.include?(kind)
  return nil unless sql.include?('"notes"') || TXN.include?(kind)

  position =
    if first_at.nil? then "none"
    elsif first_at.zero? then "prefix"
    elsif sql.rstrip.end_with?("*/") && first_at + comments.last.length >= sql.rstrip.length - 1 then "suffix"
    else
      before = norm(sql[0, first_at])
      after = norm(sql[(first_at + comments[0].length)..])
      { inner: [before[-24..] || before, after[0, 8]] }
    end
  { kind: kind, comments: comments, position: position }
end

# Rails wraps every save in BEGIN / COMMIT where a Loco single-statement write is autocommit, so transaction
# statements are compared only where a step asks for them (QL08).
def take(txn: false)
  all = $sql
  $sql = []
  all.filter_map { |s| describe(s) }.select { |d| txn || !TXN.include?(d[:kind]) }
end

def ops
  Note.find(1)
  n = Note.create!(body: "tmp")
  n.update!(body: "tmp2")
  n.destroy
end

def configure(application: nil, tags: [:application], format: :legacy, prepend: false, cache: false, context: {})
  ActiveRecord::QueryLogs.taggings = application ? { application: application } : {}
  ActiveRecord::QueryLogs.tags = tags
  ActiveRecord::QueryLogs.tags_formatter = format
  ActiveRecord::QueryLogs.prepend_comment = prepend
  ActiveRecord::QueryLogs.cache_query_log_tags = cache
  ActiveSupport::ExecutionContext.clear
  context.each { |k, v| ActiveSupport::ExecutionContext[k] = v }
  ActiveRecord::QueryLogs.clear_cache
end

def off
  ActiveRecord::QueryLogs.taggings = {}
  ActiveRecord::QueryLogs.tags = []
  ActiveRecord::QueryLogs.prepend_comment = false
  ActiveRecord::QueryLogs.cache_query_log_tags = false
  ActiveRecord::QueryLogs.tags_formatter = :legacy
  ActiveSupport::ExecutionContext.clear
  ActiveRecord::QueryLogs.clear_cache
end

def with(reads_only: false, **opts)
  configure(**opts)
  take
  reads_only ? [1, 2, 3, 1].each { |id| Note.find(id) } : ops
  out = take
  off
  out
end

STEPS = {}

STEPS["QL01"] = -> { with(application: "blog", tags: [:application]) }

STEPS["QL02"] = -> { with(application: "blog", tags: %i[controller action application], context: { controller: "posts", action: "show" }) }

STEPS["QL03"] = -> { with(application: "blog", tags: [:application], prepend: true) }

STEPS["QL04"] = -> { with(application: "my blog/1", tags: %i[application controller], format: :sqlcommenter, context: { controller: "posts", action: "show" }) }

STEPS["QL05"] = lambda do
  with(application: "blog", tags: [:application, { region: "eu", pid: -> { 4242 }, request_id: ->(ctx) { ctx[:request_id] }, nothing: -> {} }],
       context: { controller: "posts", action: "show", request_id: "9f2" })
end

STEPS["QL06"] = -> { with(application: "blog", tags: %i[application job controller], context: { job: "MailerJob" }) }

STEPS["QL07"] = lambda do
  n = 0
  counter = -> { n += 1 }
  uncached = with(tags: [{ counter: counter }], reads_only: true)
  n = 0
  cached = with(tags: [{ counter: counter }], cache: true, reads_only: true)
  { uncached: uncached, cached: cached }
end

STEPS["QL08"] = lambda do
  configure(application: "blog", tags: [:application])
  take
  out = nil
  Note.transaction do
    Note.find(1)
    Note.transaction(requires_new: true) { Note.find(2) }
    out = take(txn: true)
  end
  take
  off
  out
end

STEPS["QL09"] = lambda do
  off
  take
  Note.where(id: 1).annotate("select note").to_a
  Note.where(id: 99).annotate("update note").update_all(body: "x")
  Note.where(id: 99).annotate("delete note").delete_all
  take
end

STEPS["QL10"] = lambda do
  take
  Note.annotate("a */ b /* c").where(id: 1).to_a
  Note.annotate("/* wrapped */").annotate("second").where(id: 1).to_a
  Note.annotate("same").annotate("same").where(id: 1).to_a
  take
end

STEPS["QL11"] = lambda do
  take
  Note.optimizer_hints("SeqScan(notes)").where(id: 1).to_a
  Note.optimizer_hints("NoIndexScan(notes)").annotate("both").where(id: 1).to_a
  take
end

STEPS["QL12"] = lambda do
  configure(application: "blog", tags: [:application])
  take
  Note.where(id: 1).annotate("anno").to_a
  a = take
  configure(application: "blog", tags: [:application], prepend: true)
  Note.where(id: 1).annotate("anno").to_a
  b = take
  off
  { append: a, prepend: b }
end

STEPS["QL13"] = -> { with(application: "a */ b /* c", tags: [:application]) }

STEPS["QL14"] = -> { with(tags: [:controller, { nothing: -> {} }]) }

STEPS["QL16"] = lambda do
  configure(application: "blog", tags: [:application])
  take
  Note.transaction { Note.find(1) }
  out = take(txn: true)
  off
  out
end

STEPS["QL15"] = -> { { notes: Note.count } }

STEPS.sort_by { |id, _| id }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)

  puts JSON.generate({ step: id, value: f.call })
end
