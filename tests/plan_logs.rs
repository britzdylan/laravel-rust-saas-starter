use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use app::models::{Subscription, SubscriptionStatus, Team, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

static SUBSCRIPTION_COUNTER: AtomicU64 = AtomicU64::new(1);

fn next_subscription_id() -> String {
    format!("sub_{}", SUBSCRIPTION_COUNTER.fetch_add(1, Ordering::SeqCst))
}

fn directory() -> PathBuf {
    std::env::temp_dir().join(format!("app-plan-logs-{}", std::process::id()))
}

fn logging_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("CREEM_PRODUCT_ID_PRO_MONTHLY", "prod_pro_monthly"),
            ("CREEM_PRODUCT_ID_PRO_YEARLY", "prod_pro_yearly"),
            ("CREEM_PRODUCT_ID_BUSINESS_MONTHLY", "prod_business_monthly"),
            ("CREEM_PRODUCT_ID_BUSINESS_YEARLY", "prod_business_yearly"),
            ("LOG_CHANNEL", "daily"),
            ("LOG_FORMAT", "json"),
            ("LOG_LEVEL", "info"),
            ("OTEL_SDK_DISABLED", "true"),
        ])
        .with_config(|config, _| config.logging.path = directory())
        .create()
}

fn read_log_lines() -> Vec<Value> {
    let Ok(entries) = fs::read_dir(directory()) else {
        return Vec::new();
    };

    let mut lines = Vec::new();
    for entry in entries.flatten() {
        let Ok(contents) = fs::read_to_string(entry.path()) else {
            continue;
        };
        for line in contents.lines() {
            if let Ok(value) = serde_json::from_str::<Value>(line) {
                lines.push(value);
            }
        }
    }
    lines
}

async fn create_subscription(
    team_id: u64,
    product_id: &str,
    status: SubscriptionStatus,
) -> laravel::Result<Subscription> {
    create!(Subscription {
        team_id: team_id,
        creem_subscription_id: next_subscription_id(),
        product_id: product_id,
        status: status,
    })
    .await
}

/// The logger belongs to the whole process, so this file has one test.
#[laravel::test(app = logging_app)]
async fn an_unknown_product_id_logs_a_warning_and_uses_the_free_plan(app: Application) -> laravel::Result<()> {
    let _ = fs::remove_dir_all(directory());
    fs::create_dir_all(directory())?;
    let logger = app.init_logging()?;
    let ada = User::factory()
        .state(|user, _| user.first_name("Ada").last_name("Lovelace").email("ada@example.com"))
        .create()
        .await?;

    let unknown = Team::factory().named("Unknown").owner(&ada).create().await?;
    create_subscription(unknown.id, "prod_unknown", SubscriptionStatus::Active).await?;
    let free = Team::factory().named("Free").owner(&ada).create().await?;
    let inactive = Team::factory().named("Inactive").owner(&ada).create().await?;
    create_subscription(inactive.id, "prod_unknown", SubscriptionStatus::Canceled).await?;

    let free_plan = json!({ "name": "Free", "features": [], "limits": { "members": 3 } });
    for team in [&unknown, &free, &inactive] {
        let response = app.get(format!("/teams/{}/dashboard", team.id)).acting_as(&ada).await;
        response.assert_ok();
        let page = response.assert_inertia();
        assert_eq!(page.prop("plan").cloned(), Some(free_plan.clone()), "team {}", team.id);
    }

    drop(logger);
    let lines = read_log_lines();
    let _ = fs::remove_dir_all(directory());

    let warnings: Vec<&Value> = lines
        .iter()
        .filter(|line| line["message"] == "Unknown Creem product id; using the default plan")
        .collect();
    assert_eq!(warnings.len(), 1, "expected one warning in {lines:?}");
    let warning = warnings[0];
    assert_eq!(warning["level"], "warning");
    assert_eq!(warning["fields"]["product_id"], "prod_unknown");
    assert_eq!(warning["fields"]["team_id"], unknown.id);
    assert_ne!(warning["fields"]["team_id"], free.id);
    assert_ne!(warning["fields"]["team_id"], inactive.id);

    Ok(())
}
