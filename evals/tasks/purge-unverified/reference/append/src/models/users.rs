
impl User {
    /// Deletes unverified users registered more than `days` ago, returning how
    /// many rows went.
    ///
    /// # Errors
    ///
    /// When the delete fails.
    pub async fn purge_unverified_older_than(db: &Db, days: i64) -> orm::Result<u64> {
        let cutoff = loco_rs::clock::now() - Duration::days(days);

        Self::filter(Self::email_verified_at.is_null())
            .filter(Self::created_at.lt(cutoff))
            .delete_all(db)
            .await
    }
}
