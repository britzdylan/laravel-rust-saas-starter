use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("subscriptions", |table| {
            table.id();
            table.foreign_id("team_id").constrained().cascade_on_delete();
            table.string("creem_subscription_id").unique();
            table.string("product_id");
            table.enumeration(
                "status",
                [
                    "active",
                    "trialing",
                    "paid",
                    "paused",
                    "expired",
                    "canceled",
                    "scheduled_cancel",
                ],
            );
            table.timestamps();
            table.index(["team_id"]);
        })
        .await
}
