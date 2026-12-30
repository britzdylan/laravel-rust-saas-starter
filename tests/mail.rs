use app::http::handlers::{dashboard, email_changes};
use app::mail::{
    AccountDeleted, CompleteProfile, ConfirmEmailChange, EmailChangeRequested, GettingStarted, InviteYourTeam,
    OnboardingCheckIn, PasswordChanged, ResetYourPassword, TeamInvitation, VerifyYourEmail, Welcome, email_url,
};
use app::models::{Team, User};
use laravel::mail;
use laravel::testing::prelude::*;

const ORIGIN: &str = "https://app.example.test:8443";
const EVIL_HOST: &str = "evil.example.test";
const PASSWORD: &str = "Secret123";

fn custom_expiry_app() -> Application {
    app::testing::configure()
        .with_envs([
            ("MAIL_VERIFICATION_LINK_MINUTES", "15"),
            ("MAIL_RESET_LINK_MINUTES", "30"),
            ("MAIL_EMAIL_CHANGE_LINK_MINUTES", "45"),
            ("MAIL_INVITATION_LINK_DAYS", "2"),
        ])
        .create()
}

fn app_url_app() -> Application {
    app::testing::configure().with_envs([("APP_URL", ORIGIN)]).create()
}

async fn send_invitation(app: &Application) -> laravel::Result<()> {
    let owner = User::factory()
        .state(|user, _| user.email("owner@example.com").password("Secret123"))
        .create()
        .await?;
    let team = Team::factory().named("Acme").owner(&owner).create().await?;

    app.post(format!("/teams/{}/invitations", team.id))
        .acting_as(&owner)
        .form([("email", "invitee@example.com")])
        .await
        .assert_redirect_to(format!("/teams/{}/settings", team.id));

    Ok(())
}

fn assert_layout_dark_mode_and_text(
    name: &str,
    email: &mail::Email,
    expected_subject: &str,
    expected_copy: &str,
    expected_url: Option<&str>,
    app_name: &str,
) {
    assert_eq!(email.subject(), expected_subject, "{name}: subject mismatch");

    let html = email.html().unwrap_or_else(|| panic!("{name}: missing HTML part"));
    assert!(
        html.contains(r#"<meta name="color-scheme" content="light dark">"#),
        "{name}: HTML missing color-scheme light dark meta"
    );
    assert!(
        html.contains(r#"<meta name="supported-color-schemes" content="light dark">"#),
        "{name}: HTML missing supported-color-schemes light dark meta"
    );
    assert!(
        html.contains("@media (prefers-color-scheme: dark)"),
        "{name}: HTML missing prefers-color-scheme dark media query"
    );
    let expected_footer = format!("&copy; {app_name}. All rights reserved.");
    assert!(
        html.contains(&expected_footer),
        "{name}: HTML missing footer `{expected_footer}`"
    );
    let preferences_url = format!(
        "{}/settings/notifications",
        laravel::config().app.url.trim_end_matches('/')
    );
    assert!(
        html.contains("Manage email preferences") && html.contains(&format!(r#"href="{preferences_url}""#)),
        "{name}: HTML missing footer link to `{preferences_url}`"
    );
    assert!(
        html.contains(expected_copy),
        "{name}: HTML missing body text `{expected_copy}`"
    );

    let text = email.text().unwrap_or_else(|| panic!("{name}: missing text part"));
    assert!(!text.trim().is_empty(), "{name}: text part is empty");
    assert!(
        text.contains(expected_copy),
        "{name}: text part missing body text `{expected_copy}`"
    );
    assert!(
        text.contains(app_name) && text.contains("All rights reserved."),
        "{name}: text part missing footer with `{app_name}` and `All rights reserved.`"
    );
    assert!(
        text.contains("Manage email preferences") && text.contains(&preferences_url),
        "{name}: text part missing footer link to `{preferences_url}`"
    );
    for forbidden in ["<table", "<a ", "<html", "<meta", "<style", "<div", "<p>", "<br"] {
        assert!(
            !text.contains(forbidden),
            "{name}: text part contains HTML markup `{forbidden}`"
        );
    }

    if let Some(url) = expected_url {
        let escaped = url.replace('&', "&amp;");
        assert!(
            html.contains(&escaped),
            "{name}: HTML missing escaped action URL `{escaped}`"
        );
        assert!(text.contains(url), "{name}: text part missing raw action URL `{url}`");
    }
}

#[laravel::test]
async fn each_email_renders_with_layout_dark_mode_and_text_part(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let app_name = laravel::config().app.name.clone();
    let verify_url = "https://example.test/verify-email/1/abc?expires=123&signature=sig";
    let reset_url = "https://example.test/reset-password/tok123?email=ada%40example.test";
    let dashboard_url = "https://example.test/dashboard";
    let profile_url = "https://example.test/settings/profile";
    let team_settings_url = "https://example.test/teams/7/settings";
    let confirm_url = "https://example.test/settings/email/confirm/tok456?expires=456&signature=sig2";

    let verify = mail::render(VerifyYourEmail::new(verify_url.to_owned()))?;
    assert_layout_dark_mode_and_text(
        "VerifyYourEmail",
        &verify,
        "Verify your email address",
        "Verify email address",
        Some(verify_url),
        &app_name,
    );

    let reset = mail::render(ResetYourPassword::new(reset_url.to_owned(), "tok123".to_owned()))?;
    assert_layout_dark_mode_and_text(
        "ResetYourPassword",
        &reset,
        "Reset your password",
        "Reset password",
        Some(reset_url),
        &app_name,
    );

    let welcome = mail::render(Welcome {
        first_name: "Ada".to_owned(),
        dashboard_url: dashboard_url.to_owned(),
    })?;
    assert_layout_dark_mode_and_text(
        "Welcome",
        &welcome,
        "Welcome aboard",
        "Welcome, Ada",
        Some(dashboard_url),
        &app_name,
    );

    let getting_started = mail::render(GettingStarted {
        first_name: "Ada".to_owned(),
        dashboard_url: dashboard_url.to_owned(),
    })?;
    let getting_started_body =
        format!("Hi Ada, your {app_name} account is ready. Open your dashboard to see your team and get started.");
    assert_layout_dark_mode_and_text(
        "GettingStarted",
        &getting_started,
        "Getting started",
        &getting_started_body,
        Some(dashboard_url),
        &app_name,
    );
    assert!(getting_started.html().unwrap().contains("Getting started"));
    assert!(getting_started.html().unwrap().contains("Open your dashboard"));
    assert!(getting_started.text().unwrap().contains("Getting started"));
    assert!(getting_started.text().unwrap().contains("Open your dashboard"));

    let complete_profile = mail::render(CompleteProfile {
        first_name: "Ada".to_owned(),
        profile_url: profile_url.to_owned(),
    })?;
    assert_layout_dark_mode_and_text(
        "CompleteProfile",
        &complete_profile,
        "Complete your profile",
        "Hi Ada, add a profile picture so your team knows who you are.",
        Some(profile_url),
        &app_name,
    );
    assert!(complete_profile.html().unwrap().contains("Complete your profile"));
    assert!(complete_profile.html().unwrap().contains("Update your profile"));
    assert!(complete_profile.text().unwrap().contains("Complete your profile"));
    assert!(complete_profile.text().unwrap().contains("Update your profile"));

    let invite_your_team = mail::render(InviteYourTeam {
        first_name: "Ada".to_owned(),
        team_name: "Acme".to_owned(),
        settings_url: team_settings_url.to_owned(),
    })?;
    assert_layout_dark_mode_and_text(
        "InviteYourTeam",
        &invite_your_team,
        "Invite your team",
        "Hi Ada, you can invite people to Acme by email from your team settings.",
        Some(team_settings_url),
        &app_name,
    );
    assert!(invite_your_team.html().unwrap().contains("Invite your team"));
    assert!(invite_your_team.html().unwrap().contains("Open team settings"));
    assert!(invite_your_team.text().unwrap().contains("Invite your team"));
    assert!(invite_your_team.text().unwrap().contains("Open team settings"));

    let onboarding_check_in = mail::render(OnboardingCheckIn {
        first_name: "Ada".to_owned(),
        dashboard_url: dashboard_url.to_owned(),
    })?;
    let onboarding_check_in_body =
        format!("Hi Ada, you have had your {app_name} account for a week. Open your dashboard to see what is new.");
    assert_layout_dark_mode_and_text(
        "OnboardingCheckIn",
        &onboarding_check_in,
        "Your first week",
        &onboarding_check_in_body,
        Some(dashboard_url),
        &app_name,
    );
    assert!(onboarding_check_in.html().unwrap().contains("Your first week"));
    assert!(onboarding_check_in.html().unwrap().contains("Go to your dashboard"));
    assert!(onboarding_check_in.text().unwrap().contains("Your first week"));
    assert!(onboarding_check_in.text().unwrap().contains("Go to your dashboard"));

    let password_changed = mail::render(PasswordChanged {
        first_name: "Ada".to_owned(),
    })?;
    assert_layout_dark_mode_and_text(
        "PasswordChanged",
        &password_changed,
        "Your password was changed",
        "Your password was changed",
        None,
        &app_name,
    );
    assert!(password_changed.html().unwrap().contains(&format!(
        "Hi Ada, the password for your {app_name} account was just reset"
    )));
    assert!(password_changed.text().unwrap().contains(&format!(
        "Hi Ada, the password for your {app_name} account was just reset"
    )));

    let deleted = mail::render(AccountDeleted {
        first_name: "Ada".to_owned(),
    })?;
    assert_layout_dark_mode_and_text(
        "AccountDeleted",
        &deleted,
        "Your account has been deleted",
        &format!("Hi Ada, your {app_name} account has been deleted."),
        None,
        &app_name,
    );

    let confirm_change = mail::render(ConfirmEmailChange::new(confirm_url.to_owned()))?;
    assert_layout_dark_mode_and_text(
        "ConfirmEmailChange",
        &confirm_change,
        "Confirm your new email address",
        "Confirm email address",
        Some(confirm_url),
        &app_name,
    );

    let change_requested = mail::render(EmailChangeRequested {
        first_name: "Ada".to_owned(),
        new_email: "ada.new@example.com".to_owned(),
    })?;
    assert_layout_dark_mode_and_text(
        "EmailChangeRequested",
        &change_requested,
        "Email change requested",
        "ada.new@example.com",
        None,
        &app_name,
    );

    send_invitation(&app).await?;
    mail.assert_queued_times::<TeamInvitation>(1);
    assert!(
        mail.sent::<TeamInvitation>().is_empty(),
        "TeamInvitation was sent synchronously"
    );
    let invitation = &mail.queued::<TeamInvitation>()[0];
    assert!(invitation.has_to("invitee@example.com"));
    assert_eq!(invitation.mailable().team_name, "Acme");
    assert_eq!(invitation.mailable().days, 7);
    let invitation_url = invitation.mailable().url.clone();
    mail.assert_queued_where::<TeamInvitation>(|sent| {
        sent.has_to("invitee@example.com")
            && sent.subject() == "You're invited to join a team"
            && sent.mailable().team_name == "Acme"
            && sent.mailable().days == 7
            && sent.mailable().url == invitation_url
    });
    assert_layout_dark_mode_and_text(
        "TeamInvitation",
        invitation,
        "You're invited to join a team",
        "You have been invited to join Acme.",
        Some(&invitation_url),
        &app_name,
    );
    let invitation_html = invitation.html().unwrap();
    assert!(invitation_html.contains("Join Acme"));
    assert!(invitation_html.contains("Accept invitation"));
    assert!(invitation_html.contains("This link expires in 7 days."));
    let invitation_text = invitation.text().unwrap();
    assert!(invitation_text.contains("Accept invitation"));
    assert!(invitation_text.contains("This link expires in 7 days."));
    assert!(invitation_text.contains("If the button doesn't work, paste this URL into your browser:"));

    Ok(())
}

#[laravel::test]
async fn expiry_text_uses_configuration_values(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let verify = VerifyYourEmail::new("https://example.test/verify".to_owned());
    assert_eq!(verify.minutes, 60);
    let rendered = mail::render(verify)?;
    assert!(rendered.html().unwrap().contains("60 minutes"));
    assert!(rendered.text().unwrap().contains("60 minutes"));

    let reset = ResetYourPassword::new("https://example.test/reset".to_owned(), "tok".to_owned());
    assert_eq!(reset.minutes, 60);
    let rendered = mail::render(reset)?;
    assert!(rendered.html().unwrap().contains("60 minutes"));
    assert!(rendered.text().unwrap().contains("60 minutes"));

    let confirm = ConfirmEmailChange::new("https://example.test/confirm".to_owned());
    assert_eq!(confirm.minutes, 120);
    let rendered = mail::render(confirm)?;
    assert!(rendered.html().unwrap().contains("120 minutes"));
    assert!(rendered.text().unwrap().contains("120 minutes"));

    send_invitation(&app).await?;
    mail.assert_queued_times::<TeamInvitation>(1);
    assert!(
        mail.sent::<TeamInvitation>().is_empty(),
        "TeamInvitation was sent synchronously"
    );
    let invitation = &mail.queued::<TeamInvitation>()[0];
    assert_eq!(invitation.mailable().days, 7);
    assert!(invitation.html().unwrap().contains("7 days"));
    assert!(invitation.text().unwrap().contains("7 days"));

    Ok(())
}

#[laravel::test(app = custom_expiry_app)]
async fn custom_expiry_configuration_updates_email_text(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();
    let verify = VerifyYourEmail::new("https://example.test/verify".to_owned());
    assert_eq!(verify.minutes, 15);
    let rendered = mail::render(verify)?;
    assert!(rendered.html().unwrap().contains("15 minutes"));
    assert!(rendered.text().unwrap().contains("15 minutes"));
    assert!(!rendered.html().unwrap().contains("60 minutes"));
    assert!(!rendered.text().unwrap().contains("60 minutes"));

    let reset = ResetYourPassword::new("https://example.test/reset".to_owned(), "tok".to_owned());
    assert_eq!(reset.minutes, 30);
    let rendered = mail::render(reset)?;
    assert!(rendered.html().unwrap().contains("30 minutes"));
    assert!(rendered.text().unwrap().contains("30 minutes"));
    assert!(!rendered.html().unwrap().contains("60 minutes"));
    assert!(!rendered.text().unwrap().contains("60 minutes"));

    let confirm = ConfirmEmailChange::new("https://example.test/confirm".to_owned());
    assert_eq!(confirm.minutes, 45);
    let rendered = mail::render(confirm)?;
    assert!(rendered.html().unwrap().contains("45 minutes"));
    assert!(rendered.text().unwrap().contains("45 minutes"));
    assert!(!rendered.html().unwrap().contains("120 minutes"));
    assert!(!rendered.text().unwrap().contains("120 minutes"));

    send_invitation(&app).await?;
    mail.assert_queued_times::<TeamInvitation>(1);
    assert!(
        mail.sent::<TeamInvitation>().is_empty(),
        "TeamInvitation was sent synchronously"
    );
    let invitation = &mail.queued::<TeamInvitation>()[0];
    assert_eq!(invitation.mailable().days, 2);
    assert!(invitation.html().unwrap().contains("2 days"));
    assert!(invitation.text().unwrap().contains("2 days"));
    assert!(!invitation.html().unwrap().contains("7 days"));
    assert!(!invitation.text().unwrap().contains("7 days"));

    Ok(())
}

fn assert_origin_only(url: &str, html: Option<&str>, text: Option<&str>, expected_path_prefix: &str) {
    assert!(
        url.starts_with(&format!("{ORIGIN}{expected_path_prefix}")),
        "expected URL `{url}` to start with `{ORIGIN}{expected_path_prefix}`"
    );
    assert!(
        !url.contains(EVIL_HOST),
        "URL `{url}` leaked spoofed host `{EVIL_HOST}`"
    );
    let preferences_link = format!("{ORIGIN}/settings/notifications");
    if let Some(html) = html {
        assert!(!html.contains(EVIL_HOST), "HTML body leaked spoofed host `{EVIL_HOST}`");
        assert!(
            html.contains(&format!(r#"href="{preferences_link}""#)),
            "HTML footer link does not start with `{ORIGIN}`"
        );
    }
    if let Some(text) = text {
        assert!(!text.contains(EVIL_HOST), "text body leaked spoofed host `{EVIL_HOST}`");
        assert!(
            text.contains(&preferences_link),
            "text footer link does not start with `{ORIGIN}`"
        );
    }
}

#[laravel::test(app = app_url_app)]
async fn email_links_ignore_request_host_header(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    // Helper preserves path, query string, and fragment while replacing origin.
    assert_eq!(
        email_url("http://evil.example.test:9999/verify-email/1/abc?expires=123&signature=sig#part")?,
        format!("{ORIGIN}/verify-email/1/abc?expires=123&signature=sig#part")
    );

    // 1. Register with spoofed Host -> VerifyYourEmail.
    app.post("/register")
        .header("host", EVIL_HOST)
        .form([
            ("first_name", "Ada"),
            ("last_name", "Lovelace"),
            ("email", "ada@example.com"),
            ("password", PASSWORD),
            ("password_confirmation", PASSWORD),
        ])
        .await
        .assert_redirect();

    let registered = User::query()
        .filter(User::email.eq("ada@example.com"))
        .first_or_fail()
        .await?;

    let verify_reg = &mail.queued::<VerifyYourEmail>()[0];
    let verify_reg_url = verify_reg.mailable().url.clone();
    assert_origin_only(&verify_reg_url, verify_reg.html(), verify_reg.text(), "/verify-email/");
    assert!(verify_reg_url.contains("expires=") && verify_reg_url.contains("signature="));

    // 2. Resend verification with spoofed Host -> VerifyYourEmail.
    app.post("/verify-email")
        .acting_as(&registered)
        .header("host", EVIL_HOST)
        .await
        .assert_redirect();

    let verify_resend = &mail.queued::<VerifyYourEmail>()[1];
    let verify_resend_url = verify_resend.mailable().url.clone();
    assert_origin_only(
        &verify_resend_url,
        verify_resend.html(),
        verify_resend.text(),
        "/verify-email/",
    );
    assert!(verify_resend_url.contains("expires=") && verify_resend_url.contains("signature="));

    // Signed link is rejected under a forged Host, confirming signature is bound to APP_URL.
    app.get(&verify_resend_url)
        .acting_as(&registered)
        .header("host", EVIL_HOST)
        .await
        .assert_redirect_to("/verify-email");
    assert!(User::find_or_fail(registered.id).await?.email_verified_at.is_none());

    // 3. Verify email using the generated APP_URL link -> verifies user and queues Welcome.
    app.get(&verify_resend_url)
        .acting_as(&registered)
        .await
        .assert_redirect_to_route(dashboard::show, ());

    let verified = User::find_or_fail(registered.id).await?;
    assert!(verified.email_verified_at.is_some());

    let welcome = &mail.queued::<Welcome>()[0];
    assert_origin_only(
        &welcome.mailable().dashboard_url,
        welcome.html(),
        welcome.text(),
        "/dashboard",
    );

    // 4. Forgot password with spoofed Host -> ResetYourPassword.
    app.post("/forgot-password")
        .header("host", EVIL_HOST)
        .form([("email", "ada@example.com")])
        .await
        .assert_redirect();

    let reset = &mail.queued::<ResetYourPassword>()[0];
    let reset_url = reset.mailable().url.clone();
    let reset_token = reset.mailable().token.clone();
    assert_origin_only(
        &reset_url,
        reset.html(),
        reset.text(),
        &format!("/reset-password/{reset_token}"),
    );
    assert!(reset_url.contains("email="));

    // Rewritten reset URL remains valid when opened.
    app.get(&reset_url)
        .await
        .assert_ok()
        .assert_inertia()
        .component("auth/ResetPassword")
        .equals("valid", true);

    // 5. Email change request with spoofed Host -> ConfirmEmailChange.
    app.post("/settings/email")
        .acting_as(&verified)
        .header("host", EVIL_HOST)
        .from("/settings/email")
        .form([("email", "ada.new@example.com"), ("current_password", PASSWORD)])
        .await
        .assert_redirect_to_route(email_changes::edit, ());

    let confirm_store = &mail.queued::<ConfirmEmailChange>()[0];
    let confirm_store_url = confirm_store.mailable().url.clone();
    assert_origin_only(
        &confirm_store_url,
        confirm_store.html(),
        confirm_store.text(),
        "/settings/email/confirm/",
    );
    assert!(confirm_store_url.contains("expires=") && confirm_store_url.contains("signature="));

    // 6. Email change resend with spoofed Host -> ConfirmEmailChange.
    let pending = User::find_or_fail(verified.id).await?;
    app.post("/settings/email/resend")
        .acting_as(&pending)
        .header("host", EVIL_HOST)
        .await
        .assert_redirect_to_route(email_changes::edit, ());

    let confirm_resend = &mail.queued::<ConfirmEmailChange>()[1];
    let confirm_resend_url = confirm_resend.mailable().url.clone();
    assert_origin_only(
        &confirm_resend_url,
        confirm_resend.html(),
        confirm_resend.text(),
        "/settings/email/confirm/",
    );
    assert!(confirm_resend_url.contains("expires=") && confirm_resend_url.contains("signature="));

    // Rewritten confirmation URL remains valid when opened on APP_URL.
    let pending = User::find_or_fail(verified.id).await?;
    app.get(&confirm_resend_url)
        .acting_as(&pending)
        .await
        .assert_redirect_to_route(email_changes::edit, ())
        .assert_session_has("status", "Your email address has been changed.");

    assert_eq!(User::find_or_fail(verified.id).await?.email, "ada.new@example.com");

    // 7. Invitation send with spoofed Host -> TeamInvitation.
    let changed = User::find_or_fail(verified.id).await?;
    let acme = Team::factory().named("Acme").owner(&changed).create().await?;
    app.post(format!("/teams/{}/invitations", acme.id))
        .acting_as(&changed)
        .header("host", EVIL_HOST)
        .form([("email", "invitee@example.com")])
        .await
        .assert_redirect_to(format!("/teams/{}/settings", acme.id));

    mail.assert_queued_times::<TeamInvitation>(1);
    assert!(
        mail.sent::<TeamInvitation>().is_empty(),
        "TeamInvitation was sent synchronously"
    );
    let invitation = &mail.queued::<TeamInvitation>()[0];
    assert!(invitation.has_to("invitee@example.com"));
    let invitation_url = invitation.mailable().url.clone();
    assert_origin_only(&invitation_url, invitation.html(), invitation.text(), "/invitations/");

    Ok(())
}

#[laravel::test]
async fn all_auth_emails_are_queued_never_sent_synchronously(app: Application) -> laravel::Result<()> {
    let mail = mail::fake();

    // Register -> queues VerifyYourEmail.
    app.post("/register")
        .form([
            ("first_name", "Ada"),
            ("last_name", "Lovelace"),
            ("email", "ada@example.com"),
            ("password", PASSWORD),
            ("password_confirmation", PASSWORD),
        ])
        .await
        .assert_redirect();

    let user = User::query()
        .filter(User::email.eq("ada@example.com"))
        .first_or_fail()
        .await?;

    // Resend verification -> queues VerifyYourEmail.
    app.post("/verify-email").acting_as(&user).await.assert_redirect();

    let verify_url = mail.queued::<VerifyYourEmail>()[1].mailable().url.clone();

    // Verify email -> queues Welcome.
    app.get(&verify_url).acting_as(&user).await.assert_redirect();

    // Forgot password -> queues ResetYourPassword.
    app.post("/forgot-password")
        .form([("email", "ada@example.com")])
        .await
        .assert_redirect();

    let reset_token = mail.queued::<ResetYourPassword>()[0].mailable().token.clone();

    // Reset password -> queues PasswordChanged.
    app.post("/reset-password")
        .form([
            ("token", reset_token.as_str()),
            ("email", "ada@example.com"),
            ("password", "NewSecret123"),
            ("password_confirmation", "NewSecret123"),
        ])
        .await
        .assert_redirect();

    let session = app
        .post("/login")
        .form([("email", "ada@example.com"), ("password", "NewSecret123")])
        .await;
    session.assert_redirect();

    // Change password -> queues PasswordChanged.
    let changed = app
        .post("/settings/password")
        .with_cookies_from(&session)
        .from("/settings/password")
        .form([
            ("current_password", "NewSecret123"),
            ("password", "FinalSecret123"),
            ("password_confirmation", "FinalSecret123"),
        ])
        .await;
    changed.assert_redirect();

    // Email change request -> queues ConfirmEmailChange and EmailChangeRequested.
    app.post("/settings/email")
        .with_cookies_from(&changed)
        .from("/settings/email")
        .form([("email", "ada.new@example.com"), ("current_password", "FinalSecret123")])
        .await
        .assert_redirect();

    // Email change resend -> queues ConfirmEmailChange.
    app.post("/settings/email/resend")
        .with_cookies_from(&changed)
        .await
        .assert_redirect();

    // Account deletion -> queues AccountDeleted.
    app.post("/settings/delete-account")
        .with_cookies_from(&changed)
        .from("/settings/delete-account")
        .form([("current_password", "FinalSecret123")])
        .await
        .assert_redirect();

    mail.assert_queued_times::<VerifyYourEmail>(2);
    mail.assert_queued_times::<Welcome>(1);
    mail.assert_queued_times::<ResetYourPassword>(1);
    mail.assert_queued_times::<PasswordChanged>(2);
    mail.assert_queued_times::<ConfirmEmailChange>(2);
    mail.assert_queued_times::<EmailChangeRequested>(1);
    mail.assert_queued_times::<AccountDeleted>(1);

    assert!(mail.sent::<VerifyYourEmail>().is_empty());
    assert!(mail.sent::<Welcome>().is_empty());
    assert!(mail.sent::<ResetYourPassword>().is_empty());
    assert!(mail.sent::<PasswordChanged>().is_empty());
    assert!(mail.sent::<ConfirmEmailChange>().is_empty());
    assert!(mail.sent::<EmailChangeRequested>().is_empty());
    assert!(mail.sent::<AccountDeleted>().is_empty());

    Ok(())
}
