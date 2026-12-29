use app::models::{LifecycleEmail, Scope, User};
use laravel::db;
use laravel::testing::prelude::*;

#[laravel::test]
async fn claim_is_unique_per_scope_kind_and_period(app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let team_id = user.id.wrapping_add(1_000_000);

    // US5.1: First claim for a user scope succeeds and inserts a row.
    assert!(LifecycleEmail::claim(Scope::User(user.id), "trial_ending", "2026-12").await?);

    let first_row = LifecycleEmail::query()
        .filter(LifecycleEmail::scope_type.eq("user"))
        .filter(LifecycleEmail::scope_id.eq(user.id))
        .filter(LifecycleEmail::kind.eq("trial_ending"))
        .filter(LifecycleEmail::period.eq("2026-12"))
        .first_or_fail()
        .await?;
    let original_claimed_at = first_row.claimed_at;

    // US5.5: Duplicate claim with same (scope, kind, period) returns false and preserves claimed_at.
    app.travel(5.minutes());
    assert!(!LifecycleEmail::claim(Scope::User(user.id), "trial_ending", "2026-12").await?);

    let rows = LifecycleEmail::query()
        .filter(LifecycleEmail::scope_type.eq("user"))
        .filter(LifecycleEmail::scope_id.eq(user.id))
        .filter(LifecycleEmail::kind.eq("trial_ending"))
        .filter(LifecycleEmail::period.eq("2026-12"))
        .get()
        .await?;
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].claimed_at, original_claimed_at);

    // US5.2: Claim for a team scope succeeds with scope_type = "team".
    assert!(LifecycleEmail::claim(Scope::Team(team_id), "usage_80", "2026-12").await?);
    let team_row = LifecycleEmail::query()
        .filter(LifecycleEmail::scope_type.eq("team"))
        .filter(LifecycleEmail::scope_id.eq(team_id))
        .filter(LifecycleEmail::kind.eq("usage_80"))
        .filter(LifecycleEmail::period.eq("2026-12"))
        .first_or_fail()
        .await?;
    assert_eq!(team_row.scope_type, "team");

    // US5.3: Same scope and kind, different period succeeds and creates two rows.
    assert!(LifecycleEmail::claim(Scope::Team(team_id), "usage_80", "2026-11").await?);
    let period_rows = LifecycleEmail::query()
        .filter(LifecycleEmail::scope_type.eq("team"))
        .filter(LifecycleEmail::scope_id.eq(team_id))
        .filter(LifecycleEmail::kind.eq("usage_80"))
        .get()
        .await?;
    assert_eq!(period_rows.len(), 2);

    // US5.4: Same scope and period, different kind succeeds and creates two rows.
    assert!(LifecycleEmail::claim(Scope::Team(team_id), "usage_100", "2026-12").await?);
    let kind_rows = LifecycleEmail::query()
        .filter(LifecycleEmail::scope_type.eq("team"))
        .filter(LifecycleEmail::scope_id.eq(team_id))
        .filter(LifecycleEmail::period.eq("2026-12"))
        .get()
        .await?;
    assert_eq!(kind_rows.len(), 2);

    Ok(())
}

#[laravel::test]
async fn concurrent_claims_have_exactly_one_winner(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;

    let (first, second) = tokio::join!(
        LifecycleEmail::claim(Scope::User(user.id), "usage_80", "2026-12"),
        LifecycleEmail::claim(Scope::User(user.id), "usage_80", "2026-12"),
    );

    let first = first?;
    let second = second?;
    assert!(
        matches!((first, second), (true, false) | (false, true)),
        "expected exactly one winner, got ({first}, {second})"
    );

    let rows = LifecycleEmail::query()
        .filter(LifecycleEmail::scope_type.eq("user"))
        .filter(LifecycleEmail::scope_id.eq(user.id))
        .filter(LifecycleEmail::kind.eq("usage_80"))
        .filter(LifecycleEmail::period.eq("2026-12"))
        .get()
        .await?;
    assert_eq!(rows.len(), 1);

    Ok(())
}

#[laravel::test]
async fn database_enforces_scope_type_and_uniqueness(_app: Application) -> laravel::Result<()> {
    let user = User::factory().create().await?;
    let scope_id = i64::try_from(user.id).unwrap();

    // Invalid scope_type must be rejected by CHECK constraint.
    let invalid_scope = db::transaction(async |_| {
        db::query!(
            "INSERT INTO lifecycle_emails (scope_type, scope_id, kind, period) \
             VALUES ('organization', {scope_id}, 'trial_ending', '2026-12')"
        )
        .insert()
        .await
    })
    .await;
    assert!(
        invalid_scope.is_err(),
        "expected DB check constraint to reject invalid scope_type"
    );

    // Seed a valid row.
    db::query!(
        "INSERT INTO lifecycle_emails (scope_type, scope_id, kind, period) \
         VALUES ('user', {scope_id}, 'trial_ending', '2026-12')"
    )
    .insert()
    .await?;

    // Duplicate (scope_type, scope_id, kind, period) must be rejected by unique constraint.
    let duplicate = db::transaction(async |_| {
        db::query!(
            "INSERT INTO lifecycle_emails (scope_type, scope_id, kind, period) \
             VALUES ('user', {scope_id}, 'trial_ending', '2026-12')"
        )
        .insert()
        .await
    })
    .await;
    assert!(
        duplicate.is_err(),
        "expected DB unique constraint to reject duplicate lifecycle_emails row"
    );

    Ok(())
}
