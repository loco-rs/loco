# Library (ILS), ActiveRecord side. `ruby run.rb <sqlite-path|postgres-url> [L01 ..]` prints one
# {"step","value"} line per step. Loco's migrations own the schema: this file only declares models.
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
IS_PG = DIALECT == :postgres

class Branch < ActiveRecord::Base; end
class Patron < ActiveRecord::Base
  has_many :loans
end
class Author < ActiveRecord::Base; end
class Title < ActiveRecord::Base; end
class Authorship < ActiveRecord::Base
  self.primary_key = %i[title_id author_id]
end
class BookCopy < ActiveRecord::Base
  self.table_name = "copies"
end
class Loan < ActiveRecord::Base
  belongs_to :patron, optional: true
  belongs_to :book_copy, foreign_key: :copy_id, optional: true
end
class Reservation < ActiveRecord::Base; end
class Fine < ActiveRecord::Base; end

def dec(x, scale)
  r = x.to_d.round(scale, :half_up)
  r = BigDecimal("0") if r.zero?
  int, frac = r.to_s("F").split(".")
  scale.zero? ? int : "#{int}.#{(frac || '').ljust(scale, '0')}"
end

def ts(t)
  t&.utc&.strftime("%Y-%m-%dT%H:%M:%S.%6NZ")
end

STEPS = {}

STEPS["L01"] = lambda do
  rows = Loan.where(returned_at: nil).joins(book_copy: nil)
             .joins("JOIN branches ON branches.id = copies.branch_id")
             .group("branches.code").order("branches.code").count
  rows.map { |c, n| { branch: c, open: n } }
end

STEPS["L02"] = lambda do
  overdue = Loan.where(returned_at: nil).where("due_on < ?", TODAY)
  oldest = overdue.joins(:patron).joins(book_copy: nil).joins("JOIN titles ON titles.id = copies.title_id")
                  .order("loans.due_on", "loans.id").limit(10)
                  .pluck("loans.id", "patrons.card_no", "titles.title", "loans.due_on")
  { total: overdue.count,
    oldest: oldest.map { |id, card, title, due| { loan: id, card: card, title: title, days: (TODAY - due.to_date).to_i } } }
end

def checkout(card, barcode)
  Loan.transaction do
    p = Patron.find_by(card_no: card)
    return { error: "patron_missing" } unless p
    return { error: "patron_not_active" } unless p.status == "active"
    c = BookCopy.find_by(barcode: barcode)
    return { error: "copy_missing" } unless c
    return { error: "conflict" } unless c.status == "available"
    loan = Loan.create!(copy_id: c.id, patron_id: p.id, loaned_at: NOW, due_on: TODAY + 21, renewals: 0)
    c.update!(status: "on_loan")
    { due: loan.due_on.to_s }
  end
rescue ActiveRecord::RecordNotUnique
  { error: "unique_violation" }
end

STEPS["L03"] = lambda do
  ok = checkout("P0001", "C-00002")
  again = checkout("P0002", "C-00002")
  suspended = checkout("P0013", "C-00003")
  missing = checkout("P9999", "C-00003")
  held = Loan.where(returned_at: nil).order(:id).first.copy_id
  dup = begin
    Loan.create!(copy_id: held, patron_id: 1, loaned_at: NOW, due_on: TODAY + 21, renewals: 0)
    "created"
  rescue ActiveRecord::RecordNotUnique
    { error: "unique_violation" }
  end
  { ok: ok, again: again, suspended: suspended, missing: missing, dup: dup,
    open: Loan.where(returned_at: nil).count }
end

def checkin(loan_id)
  Loan.transaction do
    loan = Loan.find_by(id: loan_id)
    return { error: "not_found" } unless loan
    return { error: "conflict" } if loan.returned_at
    copy = BookCopy.find(loan.copy_id)
    days = [(TODAY - loan.due_on.to_date).to_i, 0].max
    fine = [BigDecimal(days) * BigDecimal("0.25"), copy.price].min
    loan.update!(returned_at: NOW)
    copy.update!(status: "available")
    out = { days_late: days, fine: nil }
    if fine > 0
      Fine.create!(loan_id: loan_id, amount: fine, paid: false)
      p = Patron.find(loan.patron_id)
      total = p.fines + fine
      p.update!(fines: total)
      out = { days_late: days, fine: dec(fine, 2), patron_fines: dec(total, 2) }
    end
    out
  end
end

STEPS["L04"] = lambda do
  late = Loan.where(returned_at: nil).where("due_on < ?", TODAY).order(:id).first
  ontime = Loan.where(returned_at: nil).where("due_on >= ?", TODAY).order(:id).first
  back = Loan.where.not(returned_at: nil).order(:id).first
  { late: checkin(late.id), ontime: checkin(ontime.id), returned: checkin(back.id), missing: checkin(999_999) }
end

STEPS["L05"] = lambda do
  Loan.where(returned_at: nil).order(:id).limit(6).map do |l|
    result = Loan.transaction do
      if l.due_on.to_date < TODAY then "overdue"
      elsif l.renewals >= 2 then "limit"
      else
        copy = BookCopy.find(l.copy_id)
        if Reservation.where(title_id: copy.title_id, status: "pending").exists?
          "reserved"
        else
          l.update!(renewals: l.renewals + 1, due_on: l.due_on + 14)
          "renewed"
        end
      end
    end
    { loan: l.id, result: result }
  end
end

STEPS["L06"] = lambda do
  title, n = Reservation.where(status: "pending").group(:title_id)
                        .order(Arel.sql("COUNT(id) DESC"), :title_id).limit(1).count.first
  rows = Reservation.where(title_id: title, status: "pending").order(:placed_at, :id)
  { title: title, waiting: n,
    queue: rows.each_with_index.map { |r, i| { id: r.id, patron: r.patron_id, pos: i + 1 } } }
end

STEPS["L07"] = lambda do
  rows = Loan.joins(book_copy: nil).joins("JOIN titles ON titles.id = copies.title_id")
             .group("titles.id", "titles.title").having("COUNT(loans.id) >= 4")
             .order(Arel.sql("COUNT(loans.id) DESC"), "titles.id").limit(5)
             .pluck("titles.id", "titles.title", Arel.sql("COUNT(loans.id)"))
  rows.map { |id, t, n| { title: id, name: t, loans: n } }
end

STEPS["L08"] = lambda do
  p = Patron.includes(:loans).find_by!(card_no: "P0003")
  { loans: p.loans.size, open: p.loans.count { |l| l.returned_at.nil? }, renewals: p.loans.sum(&:renewals) }
end

STEPS["L09"] = lambda do
  rows = Author.joins("JOIN authorships ON authorships.author_id = authors.id")
               .group("authors.id", "authors.name").having("COUNT(authorships.title_id) >= 3")
               .order(Arel.sql("COUNT(authorships.title_id) DESC"), "authors.id").limit(8)
               .pluck("authors.id", "authors.name", Arel.sql("COUNT(authorships.title_id)"))
  rows.map { |id, n, c| { author: id, name: n, titles: c } }
end

STEPS["L10"] = lambda do
  Title.where("LOWER(title) LIKE ?", "%war%").order(:published_year, :id).pluck(:id, :title)
       .map { |id, t| { id: id, title: t } }
end

STEPS["L11"] = lambda do
  busy = Patron.find(Loan.order(:id).first.patron_id)
  blocked = begin
    busy.destroy!
    "deleted"
  rescue ActiveRecord::InvalidForeignKey
    { error: "foreign_key_violation" }
  end
  idle = Patron.create!(branch_id: 1, card_no: "P0900", name: "Idle Patron", email: nil,
                        status: "active", joined_on: TODAY, fines: 0)
  card = idle.card_no
  idle.destroy!
  { blocked: blocked, idle: card, gone: "deleted", patrons: Patron.count }
end

STEPS["L12"] = lambda do
  first = Fine.where(paid: false).order(:id).first
  pid = Loan.find(first.loan_id).patron_id
  mine = Fine.where(loan_id: Loan.where(patron_id: pid).select(:id), paid: false)
  before = mine.sum(:amount)
  paid = mine.update_all(paid: true)
  Patron.find(pid).update!(fines: 0)
  after = Fine.where(loan_id: Loan.where(patron_id: pid).select(:id), paid: false).count
  { patron: pid, paid: paid, before: dec(before, 2), unpaid_after: after }
end

STEPS["L13"] = lambda do
  [["P0005", "Renamed Five"], ["P0500", "Brand New"]].each do |card, name|
    Patron.upsert_all([{ branch_id: 1, card_no: card, name: name, email: nil, status: "active",
                         joined_on: TODAY, fines: 0, created_at: NOW, updated_at: NOW }],
                       unique_by: :card_no, update_only: %i[name updated_at], record_timestamps: false)
  end
  { names: Patron.where(card_no: %w[P0005 P0500]).order(:card_no).pluck(:name), patrons: Patron.count }
end

STEPS["L14"] = lambda do
  Title.where("id <= 6").order(:id).map { |t| { id: t.id, subjects: t.subjects } }
end

STEPS["L15"] = lambda do
  month = IS_PG ? "EXTRACT(MONTH FROM joined_on)::int" : "CAST(strftime('%m', joined_on) AS INTEGER)"
  Patron.group(Arel.sql(month)).order(Arel.sql(month)).count.map { |m, n| { month: m.to_i, patrons: n } }
end

STEPS["L16"] = lambda do
  Patron.order(:email, :id).limit(8).pluck(:card_no, :email).map { |c, e| { card: c, email: e } }
end

STEPS["L17"] = lambda do
  attempt = lambda do |&blk|
    ActiveRecord::Base.transaction(requires_new: true) { blk.call }
    "created"
  rescue ActiveRecord::NotNullViolation then { error: "not_null_violation" }
  rescue ActiveRecord::CheckViolation then { error: "check_violation" }
  rescue ActiveRecord::RecordNotUnique then { error: "unique_violation" }
  rescue ActiveRecord::InvalidForeignKey then { error: "foreign_key_violation" }
  end
  first = Reservation.order(:id).first
  {
    bad_status: attempt.call { Patron.create!(branch_id: 1, card_no: "P0901", name: "Bad", email: nil, status: "bogus", joined_on: TODAY, fines: 0) },
    zero_fine: attempt.call { Fine.create!(loan_id: 1, amount: 0, paid: false) },
    dup_reservation: attempt.call { Reservation.create!(title_id: first.title_id, patron_id: first.patron_id, placed_at: NOW, status: "pending") },
    orphan_loan: attempt.call { Loan.create!(copy_id: 999_999, patron_id: 1, loaned_at: NOW, due_on: TODAY, renewals: 0) },
  }
end

STEPS["L18"] = lambda do
  BookCopy.joins("JOIN branches ON branches.id = copies.branch_id").group("branches.code").order("branches.code")
          .pluck("branches.code", Arel.sql("AVG(copies.price)"), Arel.sql("COUNT(copies.id)"))
          .map { |c, a, n| { branch: c, avg_price: a && dec(a.to_d, 2), copies: n } }
end

STEPS["L19"] = lambda do
  page = Title.order(:title, :id).limit(7).offset(14).pluck(:id, :title).map { |i, t| { id: i, title: t } }
  { total: Title.count, page: page, languages: Title.distinct.order(:language).pluck(:language) }
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  travel_to(NOW)
  puts JSON.generate({ step: id, value: f.call })
end
