use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("subscriptions", |table| {
            table
                .enumeration(
                    "status",
                    [
                        "active",
                        "trialing",
                        "paid",
                        "past_due",
                        "unpaid",
                        "paused",
                        "expired",
                        "canceled",
                        "scheduled_cancel",
                    ],
                )
                .change();
            table.string("last_event_id").nullable();
            table.big_integer("last_event_at").nullable();
        })
        .await
}
