# Rentals, ActiveRecord side. `ruby run.rb <sqlite-path|pg-url> [rentals.01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "bigdecimal"
require "date"

ActiveRecord.default_timezone = :utc
path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path, timeout_ms: 5000)
IS_PG = DIALECT == :postgres

NOW = Time.utc(2025, 7, 1, 0, 0, 0)
unless IS_PG
  module ActiveRecord::ConnectionAdapters::Quoting
    def quoted_date(value)
      value = value.getutc if value.acts_like?(:time) && !value.utc?
      result = value.to_fs(:db)
      value.respond_to?(:usec) ? result << "." << format("%06d", value.usec) : result
    end
  end
end
class << Time
  def now(**) = NOW.dup
end

def dec(d, scale)
  d.nil? ? nil : format("%.#{scale}f", d.round(scale, half: :up))
end

class Host < ActiveRecord::Base
  self.locking_column = nil
  has_many :listings
end
class Amenity < ActiveRecord::Base
  self.locking_column = nil
  has_many :listing_amenities
  has_many :listings, through: :listing_amenities
end
class Guest < ActiveRecord::Base
  self.locking_column = nil
  has_many :bookings
end
class Listing < ActiveRecord::Base
  self.locking_column = nil
  belongs_to :host
  has_many :listing_amenities
  has_many :amenities, through: :listing_amenities
  has_many :availability_blocks
  has_many :bookings
  has_many :reviews
end
class ListingAmenity < ActiveRecord::Base
  self.table_name = "listing_amenities"
  self.primary_key = [:listing_id, :amenity_id]
  self.locking_column = nil
  belongs_to :listing
  belongs_to :amenity
end
class AvailabilityBlock < ActiveRecord::Base
  self.locking_column = nil
  belongs_to :listing
end
class Booking < ActiveRecord::Base
  self.locking_column = nil
  belongs_to :listing
  belongs_to :guest
  has_many :reviews
end
class Review < ActiveRecord::Base
  self.locking_column = nil
  belongs_to :booking
  belongs_to :listing
  belongs_to :guest
end

class Conflict < StandardError; end

def err_label(e)
  case e
  when Conflict then "conflict"
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::NotNullViolation then "not_null_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::CheckViolation then "check_violation"
  else raise e
  end
end

def guarded
  yield
rescue StandardError => e
  { error: err_label(e) }
end

def ids(rel) = rel.map(&:id)

# SQLite's LIKE ignores ASCII case, PostgreSQL's does not (Loco's guide: `.like` is case-sensitive
# on both). The case-sensitive reads below pin the SQLite side with the documented pragma.
def case_sensitive_like
  return yield if IS_PG
  conn = ActiveRecord::Base.connection
  conn.execute("PRAGMA case_sensitive_like = ON")
  yield
ensure
  conn.execute("PRAGMA case_sensitive_like = OFF") unless IS_PG
end

def matches(col, pat, sensitive)
  Listing.arel_table[col].matches(pat, nil, sensitive)
end

def like_esc(col, term, pre, post)
  Listing.where("#{col} LIKE ? ESCAPE '\\'", "#{pre}#{Listing.sanitize_sql_like(term)}#{post}")
end

STEPS = {}

STEPS["rentals.01"] = lambda do
  Listing.where(active: true).where(matches(:title, "%loft%", false))
         .order(city: :asc, nightly_rate: :desc, id: :asc)
         .map { |l| { id: l.id, city: l.city, rate: dec(l.nightly_rate, 2) } }
end

STEPS["rentals.02"] = lambda do
  {
    like: case_sensitive_like { ids(Listing.where(matches(:title, "%LOFT%", true)).order(:id)) },
    ilike: ids(Listing.where(matches(:title, "%LOFT%", false)).order(:id)),
    starts_san: case_sensitive_like { ids(like_esc(:city, "San", "", "%").order(:id)) },
    ends_view: case_sensitive_like { ids(like_esc(:title, "view", "%", "").order(:id)) }
  }
end

STEPS["rentals.03"] = lambda do
  {
    pct100: case_sensitive_like { ids(like_esc(:title, "100%", "%", "%").order(:id)) },
    pct50: case_sensitive_like { ids(like_esc(:title, "50%", "%", "%").order(:id)) },
    underscore: case_sensitive_like { ids(like_esc(:title, "_", "%", "%").order(:id)) }
  }
end

STEPS["rentals.04"] = lambda do
  [1, 2, 0, 3, 9].map do |asked|
    page = [asked, 1].max
    rel = Listing.where(active: true).order(bedrooms: :desc, nightly_rate: :asc, id: :asc)
    total = rel.count
    {
      asked: asked, page: page, page_size: 4, total_items: total, total_pages: (total + 3) / 4,
      ids: ids(rel.limit(4).offset((page - 1) * 4))
    }
  end
end

STEPS["rentals.05"] = lambda do
  both = Listing.where(id: ListingAmenity.where(amenity_id: 1).select(:listing_id))
                .where(id: ListingAmenity.where(amenity_id: 2).select(:listing_id)).order(:id)
  either = Listing.where(id: ListingAmenity.where(amenity_id: [3, 6]).select(:listing_id)).order(:id)
  { wifi_and_pool: ids(both), parking_or_hot_tub: ids(either) }
end

STEPS["rentals.06"] = lambda do
  of4 = Listing.find(4).amenities.order(:name).map(&:name)
  counts = Amenity.left_joins(:listing_amenities).group("amenities.id", "amenities.name")
                  .pluck("amenities.id", "amenities.name", Arel.sql("COUNT(listing_amenities.listing_id)"))
                  .sort_by { |i, _, c| [-c, i] }
  { listing_4: of4, counts: counts.map { |i, n, c| [i, n, c] } }
end

def unavailable(listing, from, to)
  blocks = AvailabilityBlock.where(listing_id: listing).where("starts_on < ? AND ends_on > ?", to, from).order(:id)
  books = Booking.where(listing_id: listing, status: %w[pending confirmed])
                 .where("check_in < ? AND check_out > ?", to, from).order(:id)
  [ids(blocks), ids(books)]
end

STEPS["rentals.07"] = lambda do
  [
    [1, "2025-08-03", "2025-08-12"], [1, "2025-08-05", "2025-08-10"], [1, "2025-07-06", "2025-07-07"],
    [1, "2025-07-08", "2025-07-09"], [4, "2025-07-15", "2025-07-16"], [4, "2025-07-16", "2025-07-17"],
    [5, "2025-09-30", "2025-10-02"]
  ].map do |l, f, t|
    b, k = unavailable(l, Date.parse(f), Date.parse(t))
    { listing: l, from: f, to: t, blocks: b, bookings: k, available: b.empty? && k.empty? }
  end
end

def book(listing, guest, from, to)
  Booking.transaction do
    ci, co = Date.parse(from), Date.parse(to)
    l = Listing.find(listing)
    b, k = unavailable(listing, ci, co)
    raise Conflict unless b.empty? && k.empty?
    nights = (co - ci).to_i
    deposit = (l.nightly_rate * nights * BigDecimal("0.15")).round(2, half: :up)
    bk = Booking.create!(listing_id: listing, guest_id: guest, check_in: ci, check_out: co, nights: nights,
                         nightly_rate: l.nightly_rate, deposit: deposit, status: "confirmed")
    { nights: bk.nights, deposit: dec(bk.deposit, 2), rate: dec(bk.nightly_rate, 2), status: bk.status }
  end
end

STEPS["rentals.08"] = lambda do
  out = [[7, 1, "2025-09-10", "2025-09-13"], [3, 2, "2025-09-10", "2025-09-14"], [6, 4, "2025-12-30", "2026-01-03"]]
        .map { |l, g, f, t| guarded { book(l, g, f, t) } }
  { results: out, bookings: Booking.count }
end

STEPS["rentals.09"] = lambda do
  [[1, 4, "2025-07-07", "2025-07-10"], [1, 4, "2025-07-08", "2025-07-10"], [1, 4, "2025-07-04", "2025-07-05"],
   [1, 4, "2025-08-04", "2025-08-06"], [1, 4, "2025-07-12", "2025-07-14"]]
    .map { |l, g, f, t| guarded { book(l, g, f, t) } }
end

STEPS["rentals.10"] = lambda do
  guarded do
    Booking.transaction do
      before = unavailable(4, Date.parse("2025-07-01"), Date.parse("2025-07-04"))
      b = Booking.find(6)
      b.update!(status: "cancelled")
      after = unavailable(4, Date.parse("2025-07-01"), Date.parse("2025-07-04"))
      { status: b.status, before: before[1], after: after[1] }
    end
  end
end

STEPS["rentals.11"] = lambda do
  guarded do
    Review.transaction do
      Review.create!(booking_id: 11, listing_id: 1, guest_id: 3, rating: 4, body: "Solid")
      l = Listing.find(1)
      cnt, tot = l.rating_count + 1, l.rating_sum + 4
      l.update!(rating_count: cnt, rating_sum: tot)
      n = Review.where(listing_id: 1).count
      total = Review.where(listing_id: 1).sum(:rating)
      { count: n, sum: total, avg: dec(BigDecimal(total) / n, 2), cached: [cnt, tot] }
    end
  end
end

STEPS["rentals.12"] = lambda do
  out = [[1, 1, 1, 5], [11, 1, 3, 6], [999, 1, 3, 3]].map do |bk, l, g, r|
    Review.create!(booking_id: bk, listing_id: l, guest_id: g, rating: r)
    "ok"
  rescue StandardError => e
    err_label(e)
  end
  { results: out, reviews: Review.count }
end

STEPS["rentals.13"] = lambda do
  Booking.joins(:listing).where(status: %w[confirmed completed]).group("listings.city")
         .pluck("listings.city", Arel.sql("SUM(bookings.deposit)"), Arel.sql("COUNT(*)"))
         .sort_by { |c, _, _| c }
         .map { |c, s, n| { city: c, deposits: dec(BigDecimal(s.to_s), 2), bookings: n } }
end

STEPS["rentals.14"] = lambda do
  months = Hash.new { |h, k| h[k] = [0, BigDecimal("0")] }
  Booking.where.not(status: "cancelled").pluck(:check_in, :deposit).each do |ci, dep|
    m = months[ci.to_s[0, 7]]
    m[0] += 1
    m[1] += dep
  end
  {
    months: months.sort.map { |k, (n, s)| [k, n, dec(s, 2)] },
    min_rate: dec(Listing.minimum(:nightly_rate), 2), max_rate: dec(Listing.maximum(:nightly_rate), 2),
    cleaning_total: dec(Listing.sum(:cleaning_fee), 2), active: Listing.where(active: true).count
  }
end

STEPS["rentals.15"] = lambda do
  Review.group(:listing_id).pluck(:listing_id, Arel.sql("COUNT(*)"), Arel.sql("SUM(rating)"))
        .map { |l, n, s| [l, n, s, BigDecimal(s) / n] }
        .sort_by { |l, _, _, a| [-a, l] }
        .map { |l, n, s, a| { listing: l, count: n, sum: s, avg: dec(a, 2) } }
end

STEPS.sort_by { |k, _| k }.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
