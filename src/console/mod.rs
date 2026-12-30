use laravel::schedule::{self, Schedule};

#[schedule::tasks]
fn schedule(schedule: &mut Schedule) {
    schedule.call(send_onboarding_emails).hourly();
}

pub async fn send_onboarding_emails() -> laravel::Result<()> {
    crate::onboarding::send_due_emails().await
}
