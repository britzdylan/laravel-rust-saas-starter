mod common;

use laravel::http::client;
use laravel_creem::{Creem, CreemError, SubscriptionStatus};
use serde_json::json;

#[laravel::test]
async fn subscription_status_reads_every_known_value() {
    let cases = [
        ("active", SubscriptionStatus::Active),
        ("trialing", SubscriptionStatus::Trialing),
        ("past_due", SubscriptionStatus::PastDue),
        ("unpaid", SubscriptionStatus::Unpaid),
        ("paused", SubscriptionStatus::Paused),
        ("scheduled_cancel", SubscriptionStatus::ScheduledCancel),
        ("canceled", SubscriptionStatus::Canceled),
    ];

    for (text, expected) in cases {
        let status = serde_json::from_value::<SubscriptionStatus>(json!(text)).expect("a known subscription status");
        assert_eq!(status, expected);
        assert_eq!(
            serde_json::to_value(&status).expect("a serialized subscription status"),
            json!(text)
        );
    }
}

#[laravel::test]
async fn subscription_response_keeps_unknown_status_text() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions?subscription_id=sub_123",
                json!({
                    "id": "sub_123",
                    "mode": "test",
                    "object": "subscription",
                    "status": "incomplete"
                }),
            )
            .prevent_stray_requests();

        let result = client.subscriptions().find("sub_123").await;

        let subscription = result.expect("a subscription with an unknown status");
        assert_eq!(
            subscription.status,
            SubscriptionStatus::Unknown("incomplete".to_owned())
        );
        assert_eq!(
            serde_json::to_value(&subscription.status).expect("a serialized subscription status"),
            json!("incomplete")
        );
        http.assert_sent_count(1);
    })
    .await;
}

#[laravel::test]
async fn subscription_status_unknown_round_trips() {
    let status =
        serde_json::from_value::<SubscriptionStatus>(json!("future_status")).expect("an unknown subscription status");
    assert_eq!(status, SubscriptionStatus::Unknown("future_status".to_owned()));
    assert_eq!(
        serde_json::to_value(&status).expect("a serialized subscription status"),
        json!("future_status")
    );
}

#[laravel::test]
async fn a_non_string_subscription_status_is_a_decode_error() {
    let app = common::configure()
        .with_envs([("CREEM_API_KEY", "creem_key_123")])
        .create();
    let creem = app.resolve::<Creem>().await;
    let client = creem.client().expect("a configured client");

    app.scope(async move || {
        let http = client::fake()
            .with(
                "https://test-api.creem.io/v1/subscriptions?subscription_id=sub_123",
                client::sequence()
                    .push(json!({
                        "id": "sub_123",
                        "mode": "test",
                        "object": "subscription",
                        "status": 123
                    }))
                    .push(json!({
                        "id": "sub_123",
                        "mode": "test",
                        "object": "subscription"
                    })),
            )
            .prevent_stray_requests();

        let non_string = client.subscriptions().find("sub_123").await;
        assert_eq!(non_string, Err(CreemError::Decode));

        let missing = client.subscriptions().find("sub_123").await;
        assert_eq!(missing, Err(CreemError::Decode));

        http.assert_sent_count(2);
    })
    .await;
}
