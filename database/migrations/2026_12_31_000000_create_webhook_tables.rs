use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("webhook_endpoints", |table| {
            table.id();
            table.foreign_id("team_id").constrained().cascade_on_delete();
            table.string("url").length(2048);
            table.jsonb("events").default("[]");
            table.text("secret");
            table.boolean("enabled").default(true);
            table.integer("failure_count").default(0);
            table.timestamps();
            table.index("team_id");
        })
        .await?;

    tx.schema()
        .create("webhook_deliveries", |table| {
            table.id();
            table
                .foreign_id("endpoint_id")
                .references("webhook_endpoints")
                .cascade_on_delete();
            table.string("event");
            table.jsonb("payload");
            table.enumeration("status", ["queued", "succeeded", "failed"]).default("queued");
            table.integer("attempts").default(0);
            table.integer("response_status").nullable();
            table.text("error").nullable();
            table.timestamp_tz("last_attempt_at").nullable();
            table.timestamps();
            table.index(["endpoint_id", "created_at"]);
        })
        .await
}
