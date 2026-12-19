# Library, ActiveRecord side (KPI 16 workload). Loco's migrations own the schema.
require "active_record"
require "json"
require "bigdecimal"
require "active_support/testing/time_helpers"
include ActiveSupport::Testing::TimeHelpers

NOW = Time.utc(2026, 3, 1, 12, 0, 0)
TODAY = Date.new(2026, 3, 1)

path, *wanted = ARGV
require_relative "../../../scripts/ar_connect"
DIALECT = ar_connect(path)

class Branch < ActiveRecord::Base; end
class Author < ActiveRecord::Base; end
class Book < ActiveRecord::Base
  has_many :copies
end
class Authorship < ActiveRecord::Base
  self.primary_key = %i[book_id author_id]
end
class Copy < ActiveRecord::Base
  self.table_name = "copies"
  belongs_to :book
end
class Member < ActiveRecord::Base
  has_many :loans
end
class Loan < ActiveRecord::Base
  belongs_to :member
  belongs_to :copy
end
class Hold < ActiveRecord::Base; end

def dec(x, scale)
  r = x.to_d.round(scale, :half_up)
  r = BigDecimal("0") if r.zero?
  int, frac = r.to_s("F").split(".")
  scale.zero? ? int : "#{int}.#{(frac || '').ljust(scale, '0')}"
end

def label(e)
  case e
  when ActiveRecord::RecordNotUnique then "unique_violation"
  when ActiveRecord::InvalidForeignKey then "foreign_key_violation"
  when ActiveRecord::StaleObjectError then "stale"
  when ActiveRecord::RecordNotFound then "not_found"
  else "#{e.class}:#{e.message}"
  end
end

STEPS = {}

STEPS["L01"] = lambda do
  Book.all.to_a.sort_by(&:title).map do |b|
    { title: b.title, copies: b.copies_count, published: b.published_on&.to_s }
  end
end

STEPS["L02"] = lambda do
  Copy.joins(:book).where(status: "shelf").group("books.title").having("COUNT(*) >= 1")
      .order(Arel.sql("COUNT(*) DESC"), "books.title").pluck("books.title", Arel.sql("COUNT(*)"))
      .map { |t, n| { title: t, n: n } }
end

STEPS["L03"] = lambda do
  Loan.joins(:member).where(returned_at: nil).where("loans.due_on < ?", TODAY)
      .order("loans.due_on", "loans.id").pluck("loans.id", "members.name", "loans.due_on")
      .map { |i, n, d| { loan: i, member: n, due: d.to_s } }
end

STEPS["L04"] = lambda do
  Member.order(Arel.sql("email IS NULL"), :email, :card_no).map { |m| [m.card_no, m.email] }
end

STEPS["L05"] = lambda do
  total = Loan.sum(:fine)
  max = Loan.maximum(:fine)
  { total: dec(total, 2), max: max && dec(max, 2), readers: Loan.distinct.count(:member_id),
    fined_sum: (s = Loan.where("fine > 0").sum(:fine)) && dec(s, 2) }
end

STEPS["L06"] = lambda do
  hit = Authorship.find_by(book_id: 2, author_id: 3)&.position
  miss = begin
    Authorship.find([2, 99])
    nil
  rescue ActiveRecord::RecordNotFound
    "not_found"
  end
  { hit: hit, miss: miss }
end

def checkout(copy, member)
  ActiveRecord::Base.transaction do
    open = Loan.where(member_id: member, returned_at: nil).count
    return { Err: "conflict" } if open >= 3
    c = Copy.find(copy)
    return { Err: "conflict" } unless c.status == "shelf"
    c.update!(status: "loaned")
    loan = Loan.create!(copy_id: copy, member_id: member, loaned_at: NOW, due_on: Date.new(2026, 3, 15), fine: 0)
    Book.where(id: c.book_id).update_all(loans_count: Arel.sql("loans_count + 1"))
    { Ok: loan.id }
  end
end

STEPS["L07"] = lambda do
  a = checkout(2, 1)
  b = checkout(5, 1)
  { first: a, second: b, loans_counts: Book.order(:id).pluck(:loans_count) }
end

STEPS["L08"] = lambda do
  ActiveRecord::Base.transaction do
    loan = Loan.find(1)
    late = [(TODAY - loan.due_on).to_i, 0].max
    fine = BigDecimal("0.25") * late
    loan.update!(returned_at: NOW, fine: fine)
    Copy.find(loan.copy_id).update!(status: "shelf")
    Member.where(id: loan.member_id).update_all(balance: Arel.sql("balance + #{fine.to_s("F")}"))
    m = Member.find(loan.member_id)
    { Ok: { fine: dec(fine, 2), balance: dec(m.balance, 2) } }
  end
end

STEPS["L09"] = lambda do
  dup = begin
    Hold.create!(book_id: 1, member_id: 3, placed_at: NOW)
    nil
  rescue ActiveRecord::RecordNotUnique => e
    label(e)
  end
  gone = Hold.where(book_id: 1, member_id: 3).delete_all
  again = Hold.create!(book_id: 1, member_id: 3, placed_at: NOW).persisted?
  { dup: dup, deleted: gone, again: again, holds_on_1: Hold.where(book_id: 1).count }
end

STEPS["L10"] = lambda do
  a = Member.find(2)
  b = Member.find(2)
  a.update!(name: "Bobby")
  lost = begin
    b.update!(name: "Rob")
    nil
  rescue ActiveRecord::StaleObjectError => e
    label(e)
  end
  m = Member.find(2)
  { lost: lost, name: m.name, version: m.lock_version }
end

STEPS["L11"] = lambda do
  mk = ->(card, name) { { card_no: card, name: name, email: nil, joined_on: TODAY, balance: 0, active: true } }
  Member.upsert(mk.("C-003", "Carol Renamed"), unique_by: :card_no, update_only: [:name])
  Member.upsert(mk.("C-100", "New Reader"), unique_by: :card_no)
  Member.insert(mk.("C-001", "Ignored"), unique_by: :card_no)
  Member.order(:card_no).map { |r| [r.card_no, r.name, r.email] }
end

STEPS["L12"] = lambda do
  book = begin
    Book.find(1).destroy
    nil
  rescue ActiveRecord::InvalidForeignKey => e
    label(e)
  end
  ann = Author.find(6).destroy.destroyed?
  n = Copy.where(status: "shelf").update_all(status: "lost")
  { book: book, ann_deleted: ann, unfiltered: "unfiltered_write", updated: n,
    lost: Copy.where(status: "lost").count }
end

STEPS["L13"] = lambda do
  pct = Book.where("title LIKE ? ESCAPE '\\'", "100\\%%").order(:title).map(&:title)
  under = Book.where("title LIKE ? ESCAPE '\\'", "%a\\_S%").map(&:title)
  uni = Book.where("title LIKE ?", "%Crème").map(&:title)
  { pct: pct, under: under, uni: uni, names: Member.all.map(&:name).sort_by { |n| n.b } }
end

STEPS["L14"] = lambda do
  sizes = []
  total = BigDecimal("0")
  Member.find_in_batches(batch_size: 2) do |batch|
    sizes << batch.size
    total += batch.sum(&:balance)
  end
  { sizes: sizes, total: dec(total, 2) }
end

STEPS["L15"] = lambda do
  Book.order(:id).includes(:copies).map { |b| [b.title, b.copies.map(&:barcode).sort] }
end

STEPS["L16"] = lambda do
  loaned = Book.where(id: Copy.where(status: "loaned").select(:book_id)).order(:title).map(&:title)
  busy = Member.where(id: Loan.where(returned_at: nil).select(:member_id)).count
  { loaned: loaned, busy_members: busy,
    any_overdue: Loan.where(returned_at: nil).where("due_on < ?", TODAY).exists? }
end

STEPS["L17"] = lambda do
  avg = Member.where("balance > 0").average(:balance)
  { avg: avg && dec(avg, 4), first_joined: Member.minimum(:joined_on)&.to_s }
end

STEPS["L18"] = lambda do
  nulls_first = DIALECT == :postgres ? "published_on DESC NULLS FIRST" : "published_on IS NOT NULL, published_on DESC"
  Book.order(Arel.sql(nulls_first), :title).offset(3).limit(3).map { |b| [b.title, b.published_on&.to_s] }
end

STEPS["L19"] = lambda do
  before = Member.count
  err = begin
    ActiveRecord::Base.transaction do
      Member.create!(card_no: "C-900", name: "Ghost", email: nil, joined_on: TODAY, balance: 0, active: true)
      Copy.find(9999)
    end
    nil
  rescue ActiveRecord::RecordNotFound
    "not_found"
  end
  { err: err, before: before, after: Member.count }
end

STEPS["L20"] = lambda do
  ci = ->(pat) { Member.where("LOWER(name) LIKE LOWER(?)", pat).count }
  { ascii: ci.("%CAROL%"), accent_lower: ci.("%élodie%"), accent_upper: ci.("%ÅNGSTRÖM%") }
end

STEPS["L21"] = lambda do
  { readers: Loan.where(returned_at: nil).distinct.order(:member_id).pluck(:member_id),
    none: Member.find_by(card_no: "nope").nil? }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
