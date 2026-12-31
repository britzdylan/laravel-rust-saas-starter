use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("api_keys", |table| {
            table.id();
            table.foreign_id("team_id").constrained().cascade_on_delete();
            table.foreign_id("created_by").references("users").cascade_on_delete();
            table.string("name").length(255);
            table.string("key_hash").length(64).unique();
            table.jsonb("scopes");
            table.timestamp("last_used_at").nullable();
            table.timestamps();
            table.index(["team_id"]);
        })
        .await
}
