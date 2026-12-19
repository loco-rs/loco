//! Unit QR (D449c): the models of `PreloaderTest#test_some_already_loaded_associations`
//! (`associations_test.rb` L1032): an invoice whose line items and shipping lines each carry
//! discount applications that point at a discount.
#![allow(missing_docs)]

use loco_orm::prelude::*;

/// `Discount`.
#[model(table_name = "discounts")]
pub struct PlDiscount {
    pub id: Id<PlDiscount>,
    pub amount: Option<i32>,
}
crate::ser_model!(PlDiscount);

/// `Invoice`: `has_many :line_items`, `has_many :shipping_lines`.
#[model(table_name = "invoices")]
#[has_many(line_items: PlLineItem, foreign_key = invoice_id)]
#[has_many(shipping_lines: PlShippingLine, foreign_key = invoice_id)]
pub struct PlInvoice {
    pub id: Id<PlInvoice>,
    #[column(default)]
    pub balance: Option<i32>,
}
crate::ser_model!(PlInvoice);

/// `LineItem`: `has_many :discount_applications, class_name: "LineItemDiscountApplication"`.
#[model(table_name = "line_items")]
#[has_many(discount_applications: PlLineItemDiscountApplication, foreign_key = line_item_id)]
pub struct PlLineItem {
    pub id: Id<PlLineItem>,
    pub invoice_id: Option<Id<PlInvoice>>,
    pub amount: Option<i32>,
}
crate::ser_model!(PlLineItem);

/// `LineItemDiscountApplication`: `belongs_to :discount`.
#[model(table_name = "line_item_discount_applications")]
#[belongs_to(discount: PlDiscount)]
pub struct PlLineItemDiscountApplication {
    pub id: Id<PlLineItemDiscountApplication>,
    pub line_item_id: Option<Id<PlLineItem>>,
    pub discount_id: Option<Id<PlDiscount>>,
}
crate::ser_model!(PlLineItemDiscountApplication);

/// `ShippingLine`: `has_many :discount_applications, class_name: "ShippingLineDiscountApplication"`.
#[model(table_name = "shipping_lines")]
#[has_many(discount_applications: PlShippingLineDiscountApplication, foreign_key = shipping_line_id)]
pub struct PlShippingLine {
    pub id: Id<PlShippingLine>,
    pub invoice_id: Option<Id<PlInvoice>>,
    pub amount: Option<i32>,
}
crate::ser_model!(PlShippingLine);

/// `ShippingLineDiscountApplication`: `belongs_to :discount`.
#[model(table_name = "shipping_line_discount_applications")]
#[belongs_to(discount: PlDiscount)]
pub struct PlShippingLineDiscountApplication {
    pub id: Id<PlShippingLineDiscountApplication>,
    pub shipping_line_id: Option<Id<PlShippingLine>>,
    pub discount_id: Option<Id<PlDiscount>>,
}
crate::ser_model!(PlShippingLineDiscountApplication);
