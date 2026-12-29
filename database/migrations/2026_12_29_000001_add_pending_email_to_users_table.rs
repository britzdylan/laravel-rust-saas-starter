use laravel::db::Transaction;

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .alter("users", |table| {
            table.string("pending_email").nullable();
            table.string("pending_email_token").nullable();
        })
        .await
}
