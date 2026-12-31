use std::fs;
use std::path::PathBuf;

use app::models::{Subscription, SubscriptionStatus, Team, User};
use laravel::model::create;
use laravel::testing::prelude::*;
use serde_json::{Value, json};

fn directory() -> PathBuf {
    std::env::temp_dir().join(format!("app-plan-logs-{}", std::process::id()))
}

fn logging_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("LOG_CHANNEL", "daily"),
            ("LOG_FORMAT", "json"),
            ("LOG_LEVEL", "info"),
            ("CREEM_PRODUCT_ID_PRO_MONTHLY", "prod_pro_monthly"),
            ("CREEM_PRODUCT_ID_PRO_YEARLY", "prod_pro_yearly"),
            ("CREEM_PRODUCT_ID_BUSINESS_MONTHLY", "prod_business_monthly"),
            ("CREEM_PRODUCT_ID_BUSINESS_YEARLY", "prod_business_yearly"),
        ])
        .with_config(|config, _| config.logging.path = directory())
        .create()
}

/// The logger belongs to the whole process, so this file has one test.
#[laravel::test(app = logging_app)]
async fn an_unknown_product_id_logs_a_warning_and_uses_the_default_plan(app: Application) -> laravel::Result<()> {
    let _ = fs::remove_dir_all(directory());
    fs::create_dir_all(directory())?;
    let logger = app.init_logging()?;
    let ada = User::factory().create().await?;

    let unknown = Team::factory().named("Unknown").owner(&ada).create().await?;
    create!(Subscription {
        team_id: unknown.id,
        creem_subscription_id: "sub_unknown_product",
        product_id: "prod_unknown",
        status: SubscriptionStatus::Active,
    })
    .await?;

    let no_subscription = Team::factory().named("No subscription").owner(&ada).create().await?;
    let inactive = Team::factory().named("Inactive").owner(&ada).create().await?;
    create!(Subscription {
        team_id: inactive.id,
        creem_subscription_id: "sub_inactive_unknown_product",
        product_id: "prod_unknown",
        status: SubscriptionStatus::Canceled,
    })
    .await?;

    for team in [&unknown, &no_subscription, &inactive] {
        app.get(format!("/teams/{}/dashboard", team.id))
            .acting_as(&ada)
            .await
            .assert_ok()
            .assert_inertia()
            .component("Dashboard")
            .equals(
                "plan",
                json!({ "name": "Free", "features": [], "limits": { "members": 3 } }),
            );
    }

    let unknown_id = unknown.id;
    let no_subscription_id = no_subscription.id;
    let inactive_id = inactive.id;

    drop(logger);
    let mut lines = Vec::new();
    for file in fs::read_dir(directory())? {
        for line in fs::read_to_string(file?.path())?.lines() {
            lines.push(serde_json::from_str::<Value>(line)?);
        }
    }
    fs::remove_dir_all(directory())?;

    let warnings: Vec<&Value> = lines
        .iter()
        .filter(|line| {
            line["level"] == "warning" && line["message"] == "Unknown Creem product id; using the default plan"
        })
        .collect();
    let warning_for = |team_id: u64| {
        warnings
            .iter()
            .find(|line| line["fields"]["team_id"] == team_id)
            .copied()
    };

    let warning = warning_for(unknown_id).expect("a warning for the unknown product id");
    assert_eq!(warning["fields"]["product_id"], "prod_unknown");
    assert_eq!(warning["fields"]["team_id"], unknown_id);
    assert!(
        warning_for(no_subscription_id).is_none(),
        "a team without a subscription logged a warning"
    );
    assert!(
        warning_for(inactive_id).is_none(),
        "a team with an inactive subscription logged a warning"
    );

    Ok(())
}
