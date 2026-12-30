use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("invitations", |table| {
            table.id();
            table.foreign_id("team_id").constrained().cascade_on_delete();
            table.string("email").length(254);
            table.enumeration("role", ["owner", "member"]);
            table.string("token_hash");
            table.timestamp("expires_at");
            table.timestamps();
            table.unique(["team_id", "email"]);
        })
        .await
}
