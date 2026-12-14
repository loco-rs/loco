
impl User {
    /// Counts every registered user.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn count_all(db: &Db) -> orm::Result<i64> {
        Self::query().count(db).await
    }
}
