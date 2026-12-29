use laravel::db::{Driver, Transaction};

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("notification_preferences", |table| {
            table
                .foreign_id("user_id")
                .primary()
                .constrained()
                .cascade_on_delete();
            table.boolean("marketing").default(false);
            table.boolean("product_updates").default(true);
            table.boolean("onboarding").default(true);
            table.timestamps();
        })
        .await?;

    tx.query(
        "INSERT INTO notification_preferences (user_id, marketing, product_updates, onboarding, created_at, updated_at) \
         SELECT id, false, true, true, now(), now() FROM users \
         ON CONFLICT (user_id) DO NOTHING",
    )
    .insert()
    .await?;

    if matches!(tx.driver(), Driver::Postgres) {
        tx.query(
            "CREATE OR REPLACE FUNCTION create_notification_preferences() RETURNS TRIGGER AS $$ \
             BEGIN \
                 INSERT INTO notification_preferences (user_id, marketing, product_updates, onboarding, created_at, updated_at) \
                 VALUES (NEW.id, false, true, true, now(), now()) \
                 ON CONFLICT (user_id) DO NOTHING; \
                 RETURN NEW; \
             END; $$ LANGUAGE plpgsql",
        )
        .statement()
        .await?;

        tx.query("DROP TRIGGER IF EXISTS create_notification_preferences ON users")
            .statement()
            .await?;

        tx.query(
            "CREATE TRIGGER create_notification_preferences AFTER INSERT ON users \
             FOR EACH ROW EXECUTE FUNCTION create_notification_preferences()",
        )
        .statement()
        .await?;
    }

    Ok(())
}
