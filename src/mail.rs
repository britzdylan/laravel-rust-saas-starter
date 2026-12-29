use laravel::mail::Mailable;

/// The framework's verification and reset links work this long. It does not expose the value.
const LINK_MINUTES: u64 = 60;
const EMAIL_CHANGE_LINK_MINUTES: u64 = 120;

/// The texts are in the views and in each subject, in the language of the email.
#[derive(Mailable)]
#[mail(subject = "Welcome aboard")]
pub struct Welcome {
    pub first_name: String,
    pub dashboard_url: String,
}

#[derive(Mailable)]
#[mail(subject = "Verify your email address", view = "mail.verify")]
pub struct VerifyYourEmail {
    pub url: String,
    pub minutes: u64,
}

impl VerifyYourEmail {
    pub fn new(url: String) -> Self {
        Self {
            url,
            minutes: LINK_MINUTES,
        }
    }
}

#[derive(Mailable)]
#[mail(subject = "Reset your password", view = "mail.reset")]
pub struct ResetYourPassword {
    pub url: String,
    pub token: String,
    pub minutes: u64,
}

impl ResetYourPassword {
    pub fn new(url: String, token: String) -> Self {
        Self {
            url,
            token,
            minutes: LINK_MINUTES,
        }
    }
}

#[derive(Mailable)]
#[mail(subject = "Your password was changed")]
pub struct PasswordChanged {
    pub first_name: String,
}

#[derive(Mailable)]
#[mail(subject = "Your account has been deleted")]
pub struct AccountDeleted {
    pub first_name: String,
}

#[derive(Mailable)]
#[mail(subject = "Confirm your new email address", view = "mail.confirm-email-change")]
pub struct ConfirmEmailChange {
    pub url: String,
    pub minutes: u64,
}

impl ConfirmEmailChange {
    pub fn new(url: String) -> Self {
        Self {
            url,
            minutes: EMAIL_CHANGE_LINK_MINUTES,
        }
    }
}

#[derive(Mailable)]
#[mail(subject = "Email change requested", view = "mail.email-change-requested")]
pub struct EmailChangeRequested {
    pub first_name: String,
    pub new_email: String,
}
