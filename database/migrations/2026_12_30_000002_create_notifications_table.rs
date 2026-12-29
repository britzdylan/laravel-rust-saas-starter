use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("notifications", |table| {
            table.id();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.string("type");
            table.jsonb("data").default("{}");
            table.timestamp_tz("read_at").nullable();
            table.timestamp("created_at").use_current();
            table.timestamp("updated_at").use_current();

            table.index(["user_id", "read_at"]);
            table.index(["user_id", "created_at", "id"]);
        })
        .await
}
