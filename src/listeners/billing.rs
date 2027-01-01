use laravel::event::{Event, listener};
use laravel_creem::{
    CreemEvent, RefundCreated, SubscriptionActive, SubscriptionCanceled, SubscriptionExpired, SubscriptionPaid,
    SubscriptionPastDue, SubscriptionPaused, SubscriptionScheduledCancel, SubscriptionTrialing, SubscriptionUnpaid,
    SubscriptionUpdate,
};

use crate::actions;
use crate::models::SubscriptionStatus;

async fn apply(event: &CreemEvent, status: SubscriptionStatus) -> laravel::Result<()> {
    if let Some(changed) = actions::billing::apply_subscription_event(event, status).await? {
        changed.dispatch().await?;
    }

    Ok(())
}

#[listener]
pub async fn apply_subscription_active(event: Event<SubscriptionActive>) -> laravel::Result<()> {
    apply(&event, SubscriptionStatus::Active).await
}

#[listener]
pub async fn apply_subscription_trialing(event: Event<SubscriptionTrialing>) -> laravel::Result<()> {
    apply(&event, SubscriptionStatus::Trialing).await
}

#[listener]
pub async fn apply_subscription_paid(event: Event<SubscriptionPaid>) -> laravel::Result<()> {
    apply(&event, SubscriptionStatus::Paid).await
}

#[listener]
pub async fn apply_subscription_past_due(event: Event<SubscriptionPastDue>) -> laravel::Result<()> {
    apply(&event, SubscriptionStatus::PastDue).await
}

#[listener]
pub async fn apply_subscription_unpaid(event: Event<SubscriptionUnpaid>) -> laravel::Result<()> {
    apply(&event, SubscriptionStatus::Unpaid).await
}

#[listener]
pub async fn apply_subscription_paused(event: Event<SubscriptionPaused>) -> laravel::Result<()> {
    apply(&event, SubscriptionStatus::Paused).await
}

#[listener]
pub async fn apply_subscription_expired(event: Event<SubscriptionExpired>) -> laravel::Result<()> {
    apply(&event, SubscriptionStatus::Expired).await
}

#[listener]
pub async fn apply_subscription_canceled(event: Event<SubscriptionCanceled>) -> laravel::Result<()> {
    apply(&event, SubscriptionStatus::Canceled).await
}

#[listener]
pub async fn apply_subscription_scheduled_cancel(event: Event<SubscriptionScheduledCancel>) -> laravel::Result<()> {
    apply(&event, SubscriptionStatus::ScheduledCancel).await
}

#[listener]
pub async fn apply_subscription_update(event: Event<SubscriptionUpdate>) -> laravel::Result<()> {
    let Some(status) = actions::billing::parse_status(&event.object) else {
        actions::billing::log_ignored_event(&event, "unknown subscription status");
        return Ok(());
    };

    apply(&event, status).await
}

#[listener]
pub async fn log_refund_created(event: Event<RefundCreated>) -> laravel::Result<()> {
    tracing::info!(
        event_id = event.event_id.as_str(),
        event_type = event.event_type.as_str(),
        "Creem refund created"
    );

    Ok(())
}
