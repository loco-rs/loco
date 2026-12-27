include!("support/models.rs");

// Rails `transaction do .. end` with a plain closure.
#[allow(dead_code, unused_variables, unused_mut)]
async fn case(db: &Db) {
    let _ = db.transaction(|tx| { let _ = tx; Ok::<_, Error>(()) }).await;
}

fn main() {}
