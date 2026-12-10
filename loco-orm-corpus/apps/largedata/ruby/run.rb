# Largedata corpus app, ActiveRecord side. Loco's migrations own the schema.
require "active_record"
require "json"
require "digest"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Doc < ActiveRecord::Base; end

def text_digest(s) = { chars: s.length, sha256: Digest::SHA256.hexdigest(s) }
def blob_digest(b) = { bytes: b.bytesize, sha256: Digest::SHA256.hexdigest(b) }
def text_of(n) = "aé日😀".chars.cycle.take(n).join
def blob_of(n) = (0...n).map { |i| (i * 7 + i / 251) % 256 }.pack("C*")

STEPS = {}

STEPS["D01"] = lambda do
  [0, 1, 255, 65_535, 65_536, 1_000_000].map do |n|
    text = text_of(n)
    doc = Doc.create!(title: "text #{n}", body: text)
    back = Doc.find(doc.id)
    { n: n, same: back.body == text, digest: text_digest(back.body) }
  end
end

STEPS["D02"] = lambda do
  cases = [["all bytes", (0..255).to_a.pack("C*")], ["nuls", "\0".b * 16],
           ["nul inside", "ab\0cd\0\0ef".b], ["empty", "".b], ["large", blob_of(1_000_000)]]
  out = cases.map do |name, bytes|
    doc = Doc.create!(title: name, body: "", data: bytes)
    back = Doc.find(doc.id)
    { case: name, same: back.data == bytes, digest: blob_digest(back.data.to_s.b),
      found: Doc.where(data: bytes).count }
  end
  null = Doc.create!(title: "null", body: "")
  { cases: out, null_is_none: Doc.find(null.id).data.nil? }
end

STEPS["D03"] = lambda do
  long = text_of(200_000)
  doc_text = long + "NEEDLE-xyz"
  doc = Doc.create!(title: "long", body: doc_text)
  like = ->(pat) { Doc.where("body LIKE ? ESCAPE '\\'", pat).count }
  { eq: Doc.where(body: doc_text).count, eq_miss: Doc.where(body: long).count,
    like_end: like.call("%NEEDLE-xyz"), like_start: like.call("#{long[0, 40]}%"),
    length: Doc.where(id: doc.id).pick(Arel.sql("LENGTH(body)")) }
end

STEPS["D04"] = lambda do
  needles = ["😀", "é", "é", "日本", "ÄÖÜ", "ß", "​", "🇵🇹", "zèbre"]
  out = needles.map do |n|
    { needle: n, eq: Doc.where(title: n).order(:id).pluck(:id),
      like: Doc.where("title LIKE ? ESCAPE '\\'", "%#{n}%").order(:id).pluck(:id) }
  end
  lengths = Doc.where("id <= 14").order(:id).pluck(:id, Arel.sql("LENGTH(title)"))
  { needles: out, lengths: lengths }
end

STEPS["D05"] = lambda do
  { default: Doc.where("id <= 14").order(:title, :id).pluck(:id),
    lower: Doc.where("id <= 14").order(Arel.sql("LOWER(title)"), :id).pluck(:id) }
end

STEPS["D06"] = lambda do
  ["alpha", "ALPHA", "%lPh%", "STRASSE", "straSSe"].map do |n|
    { needle: n,
      like: Doc.where(Doc.arel_table[:title].matches("%#{n}%", "\\", true)).order(:id).pluck(:id) }
  end
end

STEPS["D07"] = lambda do
  ["alpha", "ALPHA", "lPh", "STRASSE", "straSSe", "é", "É", "ä", "Ä"].map do |n|
    { needle: n, ilike: Doc.where(Doc.arel_table[:title].matches("%#{Doc.sanitize_sql_like(n)}%", "\\")).order(:id).pluck(:id) }
  end
end

# The hand-written LIKE string: adapter-defined (case-insensitive for ASCII on SQLite).
STEPS["D08"] = lambda do
  ["alpha", "ALPHA", "%lPh%", "STRASSE", "straSSe", "é", "É"].map do |n|
    { needle: n, like: Doc.where("title LIKE ?", "%#{n}%").order(:id).pluck(:id) }
  end
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
