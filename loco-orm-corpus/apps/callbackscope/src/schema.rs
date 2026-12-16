//! Callbackscope (D1925): callbacks with conditions and contexts, after_initialize / after_find per load path.

use std::sync::Mutex;

use loco_orm::migrate::prelude::*;
use loco_orm::migrate::Migrator;
use loco_orm::prelude::*;
use loco_orm::Point;

pub struct CreateCallbackscope;

impl Change for CreateCallbackscope {
    fn change(&self, s: &mut Schema) {
        s.create_table("widgets", |t| {
            t.id();
            t.string("name").limit(40);
            t.integer("qty");
            t.string("status").limit(8);
            t.string("kind").limit(8).null();
        });
        s.create_table("parts", |t| {
            t.id();
            t.big_integer("widget_id");
            t.string("label").limit(20);
            t.index(&["widget_id"][..]);
            t.foreign_key("widget_id", "widgets", "id");
        });
    }
}

pub async fn migrate(db: &Db) {
    Migrator::new(
        db,
        Migrations::new().add(20260402000045, "create_callbackscope", CreateCallbackscope),
    )
    .up()
    .await
    .expect("migrate");
}

pub static HISTORY: Mutex<Vec<String>> = Mutex::new(Vec::new());
pub fn log(event: &str) {
    HISTORY.lock().expect("history").push(event.to_owned());
}
pub fn take_history() -> Vec<String> {
    std::mem::take(&mut *HISTORY.lock().expect("history"))
}

#[db_enum(text)]
pub enum WidgetKind {
    #[stored("Gadget")]
    Gadget,
}

#[model(table_name = "widgets", sti(column = kind), callbacks)]
#[has_many(parts: Part, dependent = delete)]
pub struct Widget {
    pub id: Id<Widget>,
    pub name: String,
    pub qty: i32,
    pub status: String,
    pub kind: Option<WidgetKind>,
}

/// `class Gadget < Widget`: takes the callbacks of `Widget`, skips one by name, adds its own.
#[model(table_name = "widgets", sti(column = kind, kinds = [WidgetKind::Gadget]), callbacks)]
pub struct Gadget {
    pub id: Id<Gadget>,
    pub name: String,
    pub qty: i32,
    pub status: String,
    pub kind: WidgetKind,
}

impl Callbacks for Gadget {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .inherit::<Widget>()
            .skip_callback(Point::BeforeSave, "audit_loud")
            .before_save(|_| {
                log("gadget:bs");
                Ok(())
            })
            .after_find(|_| log("gadget:find"))
            .after_save_changes(|_, saved| {
                if saved.changed(Gadget::qty) {
                    log("gadget:as:qty");
                }
                Ok(())
            });
    }
}

#[model(callbacks)]
#[belongs_to(widget: Widget)]
pub struct Part {
    pub id: Id<Part>,
    pub widget_id: Id<Widget>,
    pub label: String,
}

impl Callbacks for Part {
    fn callbacks(chain: &mut Chain<Self>) {
        chain
            .after_initialize(|row| {
                log(if row.is_some() {
                    "part.init:loaded"
                } else {
                    "part.init:new"
                })
            })
            .after_find(|_| log("part.find"));
    }
}

/// Ruby's `inspect` of an optional integer.
fn show(v: Option<i32>) -> String {
    v.map_or_else(|| "nil".to_owned(), |n| n.to_string())
}

fn squish(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

impl Callbacks for Widget {
    fn callbacks(chain: &mut Chain<Self>) {
        // The stored qty of the row being updated, and what the write sets.
        let qty_changed = |d: &Draft<'_, Widget>| match (d.record(), d.current(Widget::qty)) {
            (Some(r), Some(q)) => r.qty != q,
            (None, Some(_)) => true,
            _ => false,
        };
        let name_of = |d: &Draft<'_, Widget>| d.current(Widget::name).unwrap_or_default();
        let qty_of = |d: &Draft<'_, Widget>| d.current(Widget::qty).unwrap_or(0);
        chain
            .after_initialize(|row| {
                log(if row.is_some() {
                    "init:loaded"
                } else {
                    "init:new"
                })
            })
            .after_find(|_| log("find"))
            .before_validation(|_| {
                log("bv");
                Ok(())
            })
            .before_validation_on(Op::Create, |_| {
                log("bv:create");
                Ok(())
            })
            .before_validation_on(Op::Update, |_| {
                log("bv:update");
                Ok(())
            })
            .before_validation(|_| {
                log("bv:both");
                Ok(())
            })
            .before_validation(move |d| {
                if !name_of(d).is_empty() {
                    log("squish");
                    let n = squish(&name_of(d));
                    d.set(Widget::name, n);
                }
                Ok(())
            })
            .before_save(|_| {
                log("bs");
                Ok(())
            })
            .before_save(move |d| {
                if qty_of(d) != 0 {
                    log("bs:loud");
                }
                Ok(())
            })
            .name(Point::BeforeSave, "audit_loud")
            .before_save(move |d| {
                if !name_of(d).is_empty() && qty_of(d) > 0 {
                    log("bs:named+positive");
                }
                Ok(())
            })
            .before_save(move |d| {
                if qty_changed(d) {
                    log("bs:qty_changed");
                }
                Ok(())
            })
            .before_save(move |d| {
                if !name_of(d).is_empty() && qty_of(d) != 0 {
                    log("bs:if+unless");
                }
                Ok(())
            })
            .before_create(|_| {
                log("bc");
                Ok(())
            })
            .before_update(|_| {
                log("bu");
                Ok(())
            })
            .after_create(|_| {
                log("ac");
                Ok(())
            })
            .after_update(|_| {
                log("au");
                Ok(())
            })
            .after_save(|_| {
                log("as");
                Ok(())
            })
            .after_save_changes(|_, saved| {
                if !saved.changed(Widget::qty) {
                    log("as:qty_same");
                }
                Ok(())
            })
            .after_save_changes(|_, saved| {
                if let Some((was, now)) = saved.change(Widget::qty) {
                    log(&format!("as:qty:{}->{}", show(was), show(now)));
                }
                Ok(())
            })
            .after_save_changes(|_, saved| {
                let mut keys = saved.columns();
                keys.sort_unstable();
                log(&format!("as:keys={}", keys.join(",")));
                Ok(())
            })
            .after_update_changes(|_, saved| {
                log(&format!(
                    "au:before_qty={}",
                    show(saved.before(Widget::qty))
                ));
                Ok(())
            })
            .before_destroy(|row| {
                log("bd");
                if row.status == "locked" {
                    return Err(Error::aborted::<Self>(Op::Delete));
                }
                Ok(())
            })
            .before_destroy(|row| {
                if row.qty > 100 {
                    log("bd:big");
                }
                Ok(())
            })
            .after_destroy(|_| {
                log("ad");
                Ok(())
            })
            .after_commit_on(&[Op::Create], |_, _| log("commit:create"))
            .after_commit_on(&[Op::Update, Op::Delete], |_, _| {
                log("commit:update_or_destroy")
            });
    }
}
