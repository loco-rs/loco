use loco_rs::orm::migrate::prelude::*;

pub struct Migration;

/// `2024-03-05T09:07:08.5+03:00` and `2024-03-05 06:07:08.500` become
/// `2024-03-05 06:07:08.500000`: UTC, with a fraction only when it is not zero.
fn datetimes(s: &mut Schema, table: &str, columns: &[&str]) {
    for c in columns {
        s.execute(&format!(
            r#"UPDATE "{table}" SET "{c}" =
  strftime('%Y-%m-%d %H:%M:%S', substr("{c}", 1, 19) || ltrim(substr("{c}", 20), '.0123456789'))
  || CASE WHEN substr("{c}", 20, 1) = '.'
       AND substr(substr("{c}", 21, length(substr("{c}", 21)) - length(ltrim(substr("{c}", 21), '0123456789'))) || '000000', 1, 6) <> '000000'
     THEN '.' || substr(substr("{c}", 21, length(substr("{c}", 21)) - length(ltrim(substr("{c}", 21), '0123456789'))) || '000000', 1, 6)
     ELSE '' END
WHERE "{c}" GLOB '????-??-??[T ]??:??:??*'
  AND strftime('%s', substr("{c}", 1, 19) || ltrim(substr("{c}", 20), '.0123456789')) IS NOT NULL"#
        ));
    }
}

/// `06:07:08.5` becomes `2000-01-01 06:07:08.500000`.
fn times(s: &mut Schema, table: &str, columns: &[&str]) {
    for c in columns {
        s.execute(&format!(
            r#"UPDATE "{table}" SET "{c}" = '2000-01-01 ' || substr("{c}", 1, 8)
  || CASE WHEN substr(substr("{c}", 10) || '000000', 1, 6) <> '000000'
     THEN '.' || substr(substr("{c}", 10) || '000000', 1, 6) ELSE '' END
WHERE "{c}" GLOB '??:??:??*'"#
        ));
    }
}

/// The 16 bytes of a UUID become its text, `67e55044-10b1-426f-9247-bb680e5fe0c8`.
fn uuids(s: &mut Schema, table: &str, columns: &[&str]) {
    for c in columns {
        s.execute(&format!(
            r#"UPDATE "{table}" SET "{c}" = lower(
  substr(hex("{c}"), 1, 8) || '-' || substr(hex("{c}"), 9, 4) || '-' || substr(hex("{c}"), 13, 4)
  || '-' || substr(hex("{c}"), 17, 4) || '-' || substr(hex("{c}"), 21))
WHERE typeof("{c}") = 'blob' AND length("{c}") = 16"#
        ));
    }
}

impl Change for Migration {
    fn change(&self, s: &mut Schema) {
        s.on(Dialect::Sqlite, |s| {
            uuids(s, "users", &["pid"]);
            datetimes(s, "users", &["created_at", "updated_at", "reset_sent_at"]);
            datetimes(
                s,
                "users",
                &["email_verification_sent_at", "email_verified_at"],
            );
            datetimes(s, "users", &["magic_link_expiration"]);
            datetimes(s, "posts", &["created_at", "updated_at", "published_at"]);
            times(s, "shops", &["opens_at"]);
        });
    }
}
