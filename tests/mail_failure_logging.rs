use std::fs;
use std::path::PathBuf;

use app::models::User;
use laravel::testing::prelude::*;
use serde_json::Value;

fn directory() -> PathBuf {
    std::env::temp_dir().join(format!("app-mail-failure-logs-{}", std::process::id()))
}

fn logging_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("LOG_CHANNEL", "daily"),
            ("LOG_FORMAT", "json"),
            ("LOG_LEVEL", "info"),
            ("QUEUE_CONNECTION", "database"),
            ("MAIL_MAILER", "smtp"),
            ("MAIL_HOST", "127.0.0.1"),
            ("MAIL_PORT", "1"),
            ("OTEL_SDK_DISABLED", "true"),
        ])
        .with_config(|config, _| config.logging.path = directory())
        .create()
}

fn read_log_lines() -> Vec<Value> {
    let dir = directory();
    let Ok(entries) = fs::read_dir(&dir) else {
        return Vec::new();
    };

    let mut lines = Vec::new();
    for entry in entries.flatten() {
        let Ok(contents) = fs::read_to_string(entry.path()) else {
            continue;
        };
        for line in contents.lines() {
            if let Ok(value) = serde_json::from_str::<Value>(line) {
                lines.push(value);
            }
        }
    }
    lines
}

/// The logger belongs to the whole process, so this file has one test.
#[laravel::test(app = logging_app)]
async fn permanent_mail_failure_logs_error(app: Application) -> laravel::Result<()> {
    let _ = fs::remove_dir_all(directory());
    fs::create_dir_all(directory())?;
    let logger = app.init_logging()?;
    let user = User::factory()
        .unverified()
        .state(|u, _| u.email("secret-recipient@example.com"))
        .create()
        .await?;

    app.post("/verify-email")
        .acting_as(&user)
        .await
        .assert_session_has("status", "We've sent you a new verification link.");

    // Attempts 1 and 2 are non-final retries: no permanent-failure error log yet.
    for attempt in 1..=2 {
        app.command("queue:work --stop-when-empty").await.assert_successful();
        let intermediate = read_log_lines();
        assert!(
            !intermediate.iter().any(|line| {
                line["level"] == "error"
                    && line["message"]
                        .as_str()
                        .is_some_and(|msg| msg.contains("Email job failed permanently"))
            }),
            "permanent-failure log emitted on non-final attempt {attempt}: {intermediate:?}"
        );
        app.travel(1.hours());
    }

    // Attempt 3 exhausts MAIL_TRIES (default 3) and triggers JobFailed.
    app.command("queue:work --stop-when-empty").await.assert_successful();

    drop(logger);
    let lines = read_log_lines();
    let _ = fs::remove_dir_all(directory());

    let permanent = lines
        .iter()
        .find(|line| {
            line["level"] == "error"
                && line["message"]
                    .as_str()
                    .is_some_and(|msg| msg.contains("Email job failed permanently"))
        })
        .unwrap_or_else(|| panic!("expected permanent-failure error log in {lines:?}"));

    let fields = &permanent["fields"];
    assert_eq!(
        fields["job_name"], "laravel.mail.deliver.v1",
        "unexpected JSON log line shape: {permanent}"
    );
    assert_eq!(fields["attempt"], 3);
    assert!(fields["job_id"].is_string() || fields["job_id"].is_number());
    assert!(fields["queue"].is_string());
    assert!(fields["error"].as_str().is_some_and(|err| !err.is_empty()));

    let serialized = permanent.to_string();
    assert!(
        !serialized.contains(&user.email),
        "permanent-failure log leaked recipient email: {serialized}"
    );
    assert!(
        !serialized.contains("signature="),
        "permanent-failure log leaked signed URL token: {serialized}"
    );

    Ok(())
}
