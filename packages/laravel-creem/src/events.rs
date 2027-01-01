//! The events that the Creem webhook handler dispatches.

use std::collections::BTreeMap;
use std::ops::Deref;

use laravel::event::Event;
use laravel::queue::Queueable;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The normalized envelope of a Creem webhook, shared by every typed event and access event.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CreemEvent {
    pub event_id: String,
    pub event_type: String,
    pub created_at: i64,
    pub object: Value,
    pub payload: Value,
}

macro_rules! typed_event {
    ($(#[$meta:meta])* $name:ident) => {
        $(#[$meta])*
        ///
        /// Creem can send the same event more than one time, and a manual resend has a new
        /// `id`. The first payment of a subscription can send [`GrantAccess`] twice (after
        /// `checkout.completed` and after `subscription.paid`), so a listener must give the same
        /// result each time. Creem waits a maximum of 15 seconds, so use a queued listener for
        /// slow work.
        #[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Event, Queueable)]
        pub struct $name(pub CreemEvent);

        impl Deref for $name {
            type Target = CreemEvent;

            fn deref(&self) -> &Self::Target {
                &self.0
            }
        }
    };
}

typed_event!(
    /// A completed checkout (`checkout.completed`).
    CheckoutCompleted
);
typed_event!(
    /// A created dispute (`dispute.created`).
    DisputeCreated
);
typed_event!(
    /// A created refund (`refund.created`).
    RefundCreated
);
typed_event!(
    /// A created subscription (`subscription.created`).
    SubscriptionCreated
);
typed_event!(
    /// An active subscription (`subscription.active`).
    SubscriptionActive
);
typed_event!(
    /// A paid subscription (`subscription.paid`).
    SubscriptionPaid
);
typed_event!(
    /// A canceled subscription (`subscription.canceled`).
    SubscriptionCanceled
);
typed_event!(
    /// An expired subscription (`subscription.expired`).
    SubscriptionExpired
);
typed_event!(
    /// A past-due subscription (`subscription.past_due`).
    SubscriptionPastDue
);
typed_event!(
    /// An unpaid subscription (`subscription.unpaid`).
    SubscriptionUnpaid
);
typed_event!(
    /// A paused subscription (`subscription.paused`).
    SubscriptionPaused
);
typed_event!(
    /// A trialing subscription (`subscription.trialing`).
    SubscriptionTrialing
);
typed_event!(
    /// A subscription scheduled to cancel (`subscription.scheduled_cancel`).
    SubscriptionScheduledCancel
);
typed_event!(
    /// An updated subscription (`subscription.update` or `subscription.updated`).
    SubscriptionUpdate
);
typed_event!(
    /// A failed payment (`payment.failed`).
    PaymentFailed
);

/// Sent after `checkout.completed` and `subscription.paid`.
///
/// Creem can send the same event more than one time, and a manual resend has a new `id`. The
/// first payment of a subscription sends this event twice (after `checkout.completed` and after
/// `subscription.paid`), so a listener must give the same result each time. Creem waits a maximum
/// of 15 seconds, so use a queued listener for slow work.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Event, Queueable)]
pub struct GrantAccess {
    pub event_id: String,
    pub event_type: String,
    pub created_at: i64,
    pub customer: Option<Value>,
    pub metadata: BTreeMap<String, Value>,
    pub payload: Value,
}

/// Sent after `subscription.canceled` and `subscription.expired`.
///
/// Creem can send the same event more than one time, and a manual resend has a new `id`, so a
/// listener must give the same result each time. Creem waits a maximum of 15 seconds, so use a
/// queued listener for slow work.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, Event, Queueable)]
pub struct RevokeAccess {
    pub event_id: String,
    pub event_type: String,
    pub created_at: i64,
    pub customer: Option<Value>,
    pub metadata: BTreeMap<String, Value>,
    pub payload: Value,
}
