# Legacy, ActiveRecord side. `ruby run.rb <sqlite-path> [L01 ..]` prints one {"step","value"} line
# per step. Loco's migrations own the schema: this file only declares models.
require "active_record"
require "json"
require "bigdecimal"

path, *wanted = ARGV
ActiveRecord::Base.establish_connection(adapter: "sqlite3", database: path)
ActiveRecord::Base.connection.execute("PRAGMA foreign_keys = ON")

class Customer < ActiveRecord::Base
  self.table_name = "CUSTMAST"
  self.primary_key = "CUSTNO"
end

def trim(s) = s.nil? ? nil : s.sub(/ +\z/, "")
def dec(v, scale) = v.nil? ? nil : format("%.#{scale}f", v.to_d.round(scale, :half_up)).sub(/\A-(0\.?0*)\z/, '\1')


class Order < ActiveRecord::Base
  self.table_name = "order"
  self.primary_key = "order_no"
  self.inheritance_column = nil
  belongs_to :cust_rel, class_name: "Customer", foreign_key: "CustNo", primary_key: "CUSTNO", optional: true
end
class OrdLine < ActiveRecord::Base
  self.table_name = "ORDLINE"
  self.primary_key = %w[order_no LINE_NO]
  belongs_to :item, foreign_key: "ITEMNO", primary_key: "ITEMNO"
end
class Item < ActiveRecord::Base
  self.table_name = "ITEM"
  self.primary_key = "ITEMNO"
end

class WhseStock < ActiveRecord::Base
  self.table_name = "WHSE_STOCK"
  self.primary_key = %w[ITEMNO WHSE BIN]
end
class Group < ActiveRecord::Base
  self.table_name = "group"
  self.primary_key = "code"
end
class SalesRep < ActiveRecord::Base
  self.table_name = "SalesRep"
  self.primary_key = "RepCode"
end
class PriceLevel < ActiveRecord::Base
  self.table_name = "PriceLevel"
  self.primary_key = "Level"
end
class Note < ActiveRecord::Base
  self.table_name = "NOTES"
  self.primary_key = %w[NOTE_TYPE NOTE_KEY SEQ]
end
class AuditLog < ActiveRecord::Base
  self.table_name = "AUDITLOG"
end
class CustOpen < ActiveRecord::Base
  self.table_name = "V_CUST_OPEN"
  self.primary_key = "CUSTNO"
end

STEPS = {}

# L01 find_customer_padded_key
STEPS["L01"] = lambda do
  c = Customer.find_by(CUSTNO: "ACME".ljust(8))
  return { error: "not_found" } unless c
  { CUSTNO: trim(c.CUSTNO), CUSTNAME: c.CUSTNAME, CITY: trim(c.CITY), CREDLIM: dec(c.CREDLIM, 2),
    REP: c.REP, OPENED: c.OPENED&.to_s }
end

# L02
STEPS["L02"] = lambda do
  c = Customer.find_by(CUSTNO: "ZZZZ".ljust(8))
  c ? { error: "unexpected" } : { error: "not_found" }
end

# L03
STEPS["L03"] = lambda do
  c = Customer.find("C0000001".ljust(8))
  {
    CUSTNO: trim(c.CUSTNO),
    CUSTNAME: trim(c.CUSTNAME),
    ADDR1: trim(c.ADDR1),
    ADDR2: trim(c.ADDR2),
    CITY: trim(c.CITY),
    STATE: trim(c.STATE),
    ZIP: trim(c.ZIP),
    COUNTRY: trim(c.COUNTRY),
    PHONE: trim(c.PHONE),
    FAX: trim(c.FAX),
    CONTACT: trim(c.CONTACT),
    EMAIL: trim(c.EMAIL),
    CREDLIM: dec(c.CREDLIM, 2),
    TERMS: trim(c.TERMS),
    STATUS: trim(c.STATUS),
    PRICELVL: c.PRICELVL,
    REP: trim(c.REP),
    OPENED: c.OPENED&.to_s,
    TAXEXEMPT: trim(c.TAXEXEMPT),
    TAXID: trim(c.TAXID),
    BAL01: dec(c.BAL01, 2),
    BAL02: dec(c.BAL02, 2),
    BAL03: dec(c.BAL03, 2),
    BAL04: dec(c.BAL04, 2),
    BAL05: dec(c.BAL05, 2),
    BAL06: dec(c.BAL06, 2),
    BAL07: dec(c.BAL07, 2),
    BAL08: dec(c.BAL08, 2),
    BAL09: dec(c.BAL09, 2),
    BAL10: dec(c.BAL10, 2),
    BAL11: dec(c.BAL11, 2),
    BAL12: dec(c.BAL12, 2),
    PBAL01: dec(c.PBAL01, 2),
    PBAL02: dec(c.PBAL02, 2),
    PBAL03: dec(c.PBAL03, 2),
    PBAL04: dec(c.PBAL04, 2),
    PBAL05: dec(c.PBAL05, 2),
    PBAL06: dec(c.PBAL06, 2),
    PBAL07: dec(c.PBAL07, 2),
    PBAL08: dec(c.PBAL08, 2),
    PBAL09: dec(c.PBAL09, 2),
    PBAL10: dec(c.PBAL10, 2),
    PBAL11: dec(c.PBAL11, 2),
    PBAL12: dec(c.PBAL12, 2),
    SLS01: dec(c.SLS01, 2),
    SLS02: dec(c.SLS02, 2),
    SLS03: dec(c.SLS03, 2),
    SLS04: dec(c.SLS04, 2),
    SLS05: dec(c.SLS05, 2),
    SLS06: dec(c.SLS06, 2),
    SLS07: dec(c.SLS07, 2),
    SLS08: dec(c.SLS08, 2),
    SLS09: dec(c.SLS09, 2),
    SLS10: dec(c.SLS10, 2),
    SLS11: dec(c.SLS11, 2),
    SLS12: dec(c.SLS12, 2),
    PSLS01: dec(c.PSLS01, 2),
    PSLS02: dec(c.PSLS02, 2),
    PSLS03: dec(c.PSLS03, 2),
    PSLS04: dec(c.PSLS04, 2),
    PSLS05: dec(c.PSLS05, 2),
    PSLS06: dec(c.PSLS06, 2),
    PSLS07: dec(c.PSLS07, 2),
    PSLS08: dec(c.PSLS08, 2),
    PSLS09: dec(c.PSLS09, 2),
    PSLS10: dec(c.PSLS10, 2),
    PSLS11: dec(c.PSLS11, 2),
    PSLS12: dec(c.PSLS12, 2),
    UDF01: trim(c.UDF01),
    UDF02: trim(c.UDF02),
    UDF03: trim(c.UDF03),
    UDF04: trim(c.UDF04),
    UDF05: trim(c.UDF05),
    UDF06: trim(c.UDF06),
    UDF07: trim(c.UDF07),
    UDF08: trim(c.UDF08),
    UDF09: trim(c.UDF09),
    UDF10: trim(c.UDF10),
    UDF11: trim(c.UDF11),
    UDF12: trim(c.UDF12),
    UDF13: trim(c.UDF13),
    UDF14: trim(c.UDF14),
    UDF15: trim(c.UDF15),
    UDF16: trim(c.UDF16),
    UDF17: trim(c.UDF17),
    UDF18: trim(c.UDF18),
    UDF19: trim(c.UDF19),
    UDF20: trim(c.UDF20),
    UDF21: trim(c.UDF21),
    UDF22: trim(c.UDF22),
    UDF23: trim(c.UDF23),
    UDF24: trim(c.UDF24),
    UDF25: trim(c.UDF25),
    UDF26: trim(c.UDF26),
    UDF27: trim(c.UDF27),
    UDF28: trim(c.UDF28),
    UDF29: trim(c.UDF29),
    UDF30: trim(c.UDF30),
    UDF31: trim(c.UDF31),
    UDF32: trim(c.UDF32),
    UDF33: trim(c.UDF33),
    UDF34: trim(c.UDF34),
    UDF35: trim(c.UDF35),
    UDF36: trim(c.UDF36),
    UDF37: trim(c.UDF37),
    UDF38: trim(c.UDF38),
    UDF39: trim(c.UDF39),
    UDF40: trim(c.UDF40),
    FLAG01: trim(c.FLAG01),
    FLAG02: trim(c.FLAG02),
    FLAG03: trim(c.FLAG03),
    FLAG04: trim(c.FLAG04),
    FLAG05: trim(c.FLAG05),
    FLAG06: trim(c.FLAG06),
    FLAG07: trim(c.FLAG07),
    FLAG08: trim(c.FLAG08),
    FLAG09: trim(c.FLAG09),
    FLAG10: trim(c.FLAG10),
    FLAG11: trim(c.FLAG11),
    FLAG12: trim(c.FLAG12)
  }
end

# L04
STEPS["L04"] = lambda do
  Customer.where(STATUS: "A").group(:STATE).order(:STATE).count.map { |s, n| { STATE: trim(s), count: n } }
end

# L05
STEPS["L05"] = lambda do
  Customer.where("rtrim(CITY) = ?", "SPRINGFIELD").order(:CUSTNO).pluck(:CUSTNO).map { |s| trim(s) }
end

# L06
STEPS["L06"] = lambda do
  o = Order.find(100001)
  lines = OrdLine.where(order_no: 100001).order(:LINE_NO).includes(:item).map do |l|
    { LINE_NO: l.LINE_NO, ITEMNO: l.ITEMNO, DESCR: l.item.DESCR, QTY: dec(l.QTY, 3), PRICE: dec(l.PRICE, 4),
      EXT: dec(l.EXT, 2), from: trim(l.from) }
  end
  { order_no: o.order_no, CustNo: trim(o.CustNo), OrderDate: o.OrderDate.to_s, type: trim(o[:type]), status: trim(o.status),
    desc: o[:desc], total: dec(o.total, 2), lines: lines }
end

# L07
STEPS["L07"] = lambda do
  q = Order.where(CustNo: nil).where(OrderDate: "2025-01-01".."2025-12-31")
  { count: q.count, total: dec(q.sum(:total), 2) }
end

# L08
STEPS["L08"] = lambda do
  Order.left_joins(:cust_rel).order(OrderDate: :desc, order_no: :desc).limit(20).includes(:cust_rel).map do |o|
    { order_no: o.order_no, OrderDate: o.OrderDate.to_s, CUSTNAME: o.cust_rel&.CUSTNAME }
  end
end

# L09
STEPS["L09"] = lambda do
  Order.group(:type, :status).order(:type, :status).count.map { |(t, s), n| { type: trim(t), status: trim(s), count: n } }
end

# L10
STEPS["L10"] = lambda do
  Order.where("\"desc\" LIKE ? ESCAPE '\\'", "%50\\%%").order(:order_no).pluck(:order_no)
end

def stock_json(s) = { ITEMNO: s.ITEMNO, WHSE: trim(s.WHSE), BIN: trim(s.BIN), QTY: dec(s.QTY, 3) }

# L11
STEPS["L11"] = lambda do
  s = WhseStock.find(["BOLT-M6x20", "MAI".ljust(3), "A01-03".ljust(6)])
  { ITEMNO: s.ITEMNO, WHSE: trim(s.WHSE), BIN: trim(s.BIN), QTY: dec(s.QTY, 3), LASTCOUNT: s.LASTCOUNT&.to_s }
end

# L12
STEPS["L12"] = lambda do
  keys = [["WIDGET-01", "MAI", "A01-01"], ["GADGET-10", "WST", "C04-02"], ["GADGET-10", "EST", "ZZZ-99"]]
  rows = keys.filter_map { |i, w, b| WhseStock.find_by(ITEMNO: i, WHSE: w.ljust(3), BIN: b.ljust(6)) }
  rows.sort_by { |r| [r.ITEMNO, r.WHSE, r.BIN] }.map { |r| stock_json(r) }
end

# L13
STEPS["L13"] = lambda do
  codes = ActiveRecord::Base.connection.select_values(
    'WITH RECURSIVE w(code) AS (SELECT code FROM "group" WHERE code = \'HARDWARE\' UNION SELECT g.code FROM "group" g JOIN w ON g.parent = w.code) SELECT code FROM w')
  q = Item.where(ACTIVE: "Y", group: codes)
  { count: q.count, first: q.order(:ITEMNO).limit(25).pluck(:ITEMNO) }
end

# L14
STEPS["L14"] = lambda do
  path = []
  cur = Group.find("BOLTM6")
  loop do
    path.unshift(cur.code)
    break if cur.parent.nil?
    cur = Group.find(cur.parent)
  end
  path
end

# L15
STEPS["L15"] = lambda do
  out = []
  frontier = ["JMS".ljust(3)]
  depth = 1
  until frontier.empty? || depth >= 50
    reps = SalesRep.where(Manager: frontier).order(:RepCode).pluck(:RepCode).reject { |r| trim(r) == "JMS" }
    reps.each { |r| out << { RepCode: trim(r), depth: depth } }
    frontier = reps
    depth += 1
  end
  out
end

# L16
STEPS["L16"] = lambda do
  q = Customer.where.not(CUSTNO: Order.where.not(CustNo: nil).select(:CustNo))
  { count: q.count, first: q.order(:CUSTNO).limit(10).pluck(:CUSTNO).map { |c| trim(c) } }
end

# L17
STEPS["L17"] = lambda do
  CustOpen.where("OPEN_TOTAL > CREDLIM").order(:CUSTNO).map do |r|
    { CUSTNO: trim(r.CUSTNO), OPEN_TOTAL: dec(r.OPEN_TOTAL, 2), CREDLIM: dec(r.CREDLIM, 2), OPEN_ORDERS: r.OPEN_ORDERS }
  end
end

# L18
STEPS["L18"] = lambda do
  r = CustOpen.find_by(CUSTNO: "ACME".ljust(8))
  { CUSTNO: trim(r.CUSTNO), CUSTNAME: r.CUSTNAME, OPEN_TOTAL: dec(r.OPEN_TOTAL, 2), OPEN_ORDERS: r.OPEN_ORDERS, STATUS: trim(r.STATUS) }
end

# L19
STEPS["L19"] = lambda do
  Note.where(NOTE_TYPE: "C", NOTE_KEY: "ACME").order(:SEQ).map { |n| { SEQ: n.SEQ, TEXT: n.TEXT, NoteDate: n.NoteDate.to_s } }
end

# L20
STEPS["L20"] = lambda do
  nos = Order.where(CustNo: "ACME".ljust(8)).order(:order_no).pluck(:order_no)
  notes = Note.where(NOTE_TYPE: "O", NOTE_KEY: nos.map(&:to_s)).order(:NOTE_KEY, :SEQ).to_a
  nos.filter_map do |o|
    ns = notes.select { |n| n.NOTE_KEY == o.to_s }.map { |n| { SEQ: n.SEQ, TEXT: n.TEXT } }
    { order_no: o, notes: ns } unless ns.empty?
  end
end

# L21
STEPS["L21"] = lambda do
  AuditLog.where(TABLE_NAME: "CUSTMAST", KEYVAL: "ACME").map do |r|
    { TS_DATE: r.TS_DATE.to_s, TS_TIME: trim(r.TS_TIME), UserID: r.UserID, ACTION: trim(r.ACTION) }
  end.sort_by { |h| JSON.generate(h) }
end

# L22
STEPS["L22"] = lambda do
  { null_weight: Item.where(WEIGHT: nil).count, zero: Item.where(WEIGHT: 0).count,
    light: Item.where("WEIGHT > 0 AND WEIGHT <= 10").count, heavy: Item.where("WEIGHT > 10").count }
end

# L23
STEPS["L23"] = lambda do
  c = Customer.find_by(CUSTNO: "ACME".ljust(8))
  disc = PriceLevel.find(c.PRICELVL).Discount.to_d
  ids = OrdLine.where(order_no: 100001).pluck(:ITEMNO)
  Item.where(ITEMNO: ids).order(:ITEMNO).map do |i|
    { ITEMNO: i.ITEMNO, LISTPRICE: dec(i.LISTPRICE, 4), net: dec(i.LISTPRICE.to_d * (1 - disc), 4) }
  end
end

# L24
STEPS["L24"] = lambda do
  Customer.distinct.order(:STATE).pluck(:STATE).map { |s| trim(s) }
end

# L25
STEPS["L25"] = lambda do
  Item.group(:group).order(Arel.sql('"group" IS NOT NULL, "group"')).count.map { |g, n| { group: g, count: n } }
end

# L26
STEPS["L26"] = lambda do
  rows = Order.where(OrderDate: "2025-01-01".."2025-12-31").where.not(ShipDate: nil).order(:order_no).to_a
  late = rows.select { |o| (Date.parse(o.ShipDate.to_s) - Date.parse(o.OrderDate.to_s)).to_i > 14 }.map(&:order_no)
  { count: late.size, first: late.first(10) }
end

# L27
STEPS["L27"] = lambda do
  SalesRep.where(Active: "Y").order(:RepCode).map do |r|
    y = Customer.where(REP: r.RepCode).sum("SLS01 + SLS02")
    { RepCode: trim(r.RepCode), ytd: dec(y, 2) }
  end
end

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
