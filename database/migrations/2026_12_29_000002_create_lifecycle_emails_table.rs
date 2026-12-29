use laravel::db::{Transaction, col};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("lifecycle_emails", |table| {
            table.id();
            table.string("scope_type").length(16);
            table.big_integer("scope_id");
            table.string("kind").length(100);
            table.string("period").length(64);
            table.timestamp_tz("claimed_at").use_current();

            table.unique(["scope_type", "scope_id", "kind", "period"]);
            table.check(
                "lifecycle_emails_scope_type_check",
                col("scope_type").is_in(["user", "team"]),
            );
        })
        .await
}
