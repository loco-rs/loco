
impl User {
    /// Deletes unverified users registered more than `days` ago, returning how
    /// many went. `destroy_all` ends their sessions too.
    ///
    /// # Errors
    ///
    /// When the delete fails.
    pub async fn purge_unverified_older_than(days: i64) -> orm::Result<usize> {
        let cutoff = loco_rs::clock::now() - chrono::Duration::days(days);

        let removed = Self::filter(Self::email_verified_at.is_null())
            .filter(Self::created_at.lt(cutoff))
            .destroy_all()
            .await?;
        Ok(removed.len())
    }
}
