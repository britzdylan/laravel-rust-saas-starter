use laravel::notification;

use crate::mail::Welcome;
use crate::models::User;
use crate::notifications::inbox::{Inbox, InboxMessage};

pub struct WelcomeNotice {
    pub first_name: String,
    pub dashboard_url: String,
}

#[notification]
impl WelcomeNotice {
    fn mail(&self, _user: &User) -> Welcome {
        Welcome {
            first_name: self.first_name.clone(),
            dashboard_url: self.dashboard_url.clone(),
        }
    }

    #[via(Inbox)]
    fn inbox(&self, _user: &User) -> InboxMessage {
        InboxMessage::Welcome {}
    }
}

pub struct PasswordChangedNotice;

#[notification]
impl PasswordChangedNotice {
    #[via(Inbox)]
    fn inbox(&self, _user: &User) -> InboxMessage {
        InboxMessage::PasswordChanged {}
    }
}

pub struct TeamInvited {
    pub team_id: u64,
}

#[notification]
impl TeamInvited {
    #[via(Inbox)]
    fn inbox(&self, _user: &User) -> InboxMessage {
        InboxMessage::TeamInvitation { team_id: self.team_id }
    }
}
