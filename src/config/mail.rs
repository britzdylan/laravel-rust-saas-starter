use laravel::config::Section;

#[derive(Debug, Clone, Section)]
pub struct MailLinks {
    #[env("MAIL_VERIFICATION_LINK_MINUTES", default = 60)]
    pub verification_minutes: u64,
    #[env("MAIL_RESET_LINK_MINUTES", default = 60)]
    pub reset_minutes: u64,
    #[env("MAIL_EMAIL_CHANGE_LINK_MINUTES", default = 120)]
    pub email_change_minutes: u64,
    #[env("MAIL_INVITATION_LINK_DAYS", default = 7)]
    pub invitation_days: u64,
}
