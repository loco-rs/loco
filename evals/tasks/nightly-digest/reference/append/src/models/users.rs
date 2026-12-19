
impl User {
    /// Counts users whose account was created at or after `since`.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn count_registered_since(db: &Db, since: Timestamp) -> orm::Result<i64> {
        Self::filter(Self::created_at.ge(since)).count(db).await
    }
}
