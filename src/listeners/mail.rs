use laravel::event::{Event, listener};
use laravel::queue::events::JobFailed;

const MAIL_JOB_NAME: &str = "laravel.mail.deliver.v1";

#[listener]
pub async fn log_failed_email_job(event: Event<JobFailed>) {
    if event.job.name != MAIL_JOB_NAME {
        return;
    }

    tracing::error!(
        job_id = %event.job.id,
        job_name = %event.job.name,
        queue = %event.job.queue,
        attempt = event.job.attempt,
        error = %event.error,
        "Email job failed permanently"
    );
}
