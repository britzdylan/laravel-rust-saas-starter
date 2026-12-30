//! The single fail-closed gate for every optional email.
//!
//! | Mailable | `NotificationKind` |
//! | --- | --- |
//! | `VerifyYourEmail` | `Always` |
//! | `ResetYourPassword` | `Always` |
//! | `PasswordChanged` | `Always` |
//! | `AccountDeleted` | `Always` |
//! | `ConfirmEmailChange` | `Always` |
//! | `EmailChangeRequested` | `Always` |
//! | `TeamInvitation` | `Always` |
//! | `Welcome` | `Onboarding` |
//! | `GettingStarted` | `Onboarding` |
//! | `CompleteProfile` | `Onboarding` |
//! | `InviteYourTeam` | `Onboarding` |
//! | `OnboardingCheckIn` | `Onboarding` |
//!
//! Every optional email must call [`queue_if_allowed`] before it queues its notification or email.

pub mod inbox;
pub mod welcome;

pub use inbox::{Inbox, InboxMessage, InboxNotificationView, NotificationInbox, inbox_for, render};
pub use welcome::{PasswordChangedNotice, TeamInvited, WelcomeNotice};

use crate::models::{NotificationPreferences, User};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotificationKind {
    Always,
    Marketing,
    ProductUpdates,
    Onboarding,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreferenceKey {
    Marketing,
    ProductUpdates,
    Onboarding,
}

impl NotificationKind {
    pub fn preference(self) -> Option<PreferenceKey> {
        match self {
            Self::Always => None,
            Self::Marketing => Some(PreferenceKey::Marketing),
            Self::ProductUpdates => Some(PreferenceKey::ProductUpdates),
            Self::Onboarding => Some(PreferenceKey::Onboarding),
        }
    }
}

impl PreferenceKey {
    fn enabled(self, preferences: &NotificationPreferences) -> bool {
        match self {
            Self::Marketing => preferences.marketing,
            Self::ProductUpdates => preferences.product_updates,
            Self::Onboarding => preferences.onboarding,
        }
    }
}

/// Whether an email of `kind` may be queued for `user`. A missing row or a read error suppresses
/// optional email, while `Always` email does not read preferences at all.
pub async fn should_send(user: &User, kind: NotificationKind) -> bool {
    let Some(key) = kind.preference() else {
        return true;
    };

    match NotificationPreferences::for_user(user.id).await {
        Ok(Some(preferences)) => key.enabled(&preferences),
        Ok(None) => {
            tracing::warn!(user_id = user.id, kind = ?kind, "notification preference is missing");
            false
        }
        Err(error) => {
            tracing::warn!(user_id = user.id, kind = ?kind, error = %error, "could not read notification preference");
            false
        }
    }
}

/// Queue an email only when [`should_send`] allows it. A suppressed email returns `Ok(())`, so the
/// caller's HTTP response does not change.
pub async fn queue_if_allowed<F, Fut>(user: &User, kind: NotificationKind, queue: F) -> laravel::Result<()>
where
    F: FnOnce() -> Fut,
    Fut: std::future::Future<Output = laravel::Result<()>>,
{
    if should_send(user, kind).await {
        queue().await?;
    }

    Ok(())
}
