
impl User {
    /// Searches users whose name or email contains `term`, case-insensitively,
    /// one page at a time. `term` is matched literally: a `%` or `_` in it is
    /// not a wildcard.
    ///
    /// # Errors
    ///
    /// When the query fails.
    pub async fn search(
        db: &Db,
        term: &str,
        pagination: &PaginationQuery,
    ) -> orm::Result<orm::Page<Self>> {
        let pattern = || {
            orm::LikePattern::new(format!("%{}%", orm::sanitize_like(term, '!'))).escape('!')
        };
        Self::filter(Self::name.ilike(pattern()) | Self::email.ilike(pattern()))
            .order_by(Self::id.asc())
            .paginate(pagination.page, pagination.page_size, db)
            .await
    }
}
