use laravel::db;
use laravel::db::Transaction;

#[derive(db::FromRow)]
struct ExistingUser {
    id: u64,
    first_name: String,
    last_name: String,
}

#[derive(db::FromRow)]
struct TeamId {
    id: u64,
}

pub async fn migrate(tx: &mut Transaction<'_>) -> laravel::Result<()> {
    tx.schema()
        .create("teams", |table| {
            table.id();
            table.string("name").length(511);
            table.boolean("personal");
            table.timestamps();
        })
        .await?;

    tx.schema()
        .create("team_user", |table| {
            table.foreign_id("team_id").constrained().cascade_on_delete();
            table.foreign_id("user_id").constrained().cascade_on_delete();
            table.enumeration("role", ["owner", "member"]);
            table.unique(["team_id", "user_id"]);
        })
        .await?;

    tx.schema()
        .alter("users", |table| {
            table
                .foreign_id("current_team_id")
                .nullable()
                .references("teams")
                .null_on_delete();
        })
        .await?;

    let users: Vec<ExistingUser> = db::query!(tx, "SELECT id, first_name, last_name FROM users ORDER BY id")
        .select_as()
        .await?;

    for user in users {
        let name = format!("{} {}", user.first_name, user.last_name);
        let user_id = user.id;

        let team_id = db::query!(
            tx,
            "INSERT INTO teams (name, personal, created_at, updated_at) \
             VALUES ({name}, true, now(), now()) \
             RETURNING id"
        )
        .insert_returning_as::<TeamId>()
        .await?
        .ok_or_else(|| laravel::Error::msg("personal team insert returned no row"))?
        .id;

        db::query!(
            tx,
            "INSERT INTO team_user (team_id, user_id, role) VALUES ({team_id}, {user_id}, 'owner')"
        )
        .insert()
        .await?;

        db::query!(tx, "UPDATE users SET current_team_id = {team_id} WHERE id = {user_id}")
            .update()
            .await?;
    }

    Ok(())
}
