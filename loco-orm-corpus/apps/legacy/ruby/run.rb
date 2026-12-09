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

STEPS.each do |id, f|
  next unless wanted.empty? || wanted.include?(id)
  puts JSON.generate({ step: id, value: f.call })
end
