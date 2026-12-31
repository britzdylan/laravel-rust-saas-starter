//! Languages beyond the framework's `laravel::lang`: what pages get, and formats.

use icu_datetime::input::Date;
use icu_datetime::{DateTimeFormatter, fieldsets};
use icu_decimal::DecimalFormatter;
use icu_decimal::input::Decimal;
use icu_locale_core::Locale as IcuLocale;
use laravel::lang;
use laravel::time::{Timestamp, tz};
use serde::Serialize;
use serde_json::{Map, Value};

use crate::http::codes;

/// The English text of each text that a page shows with `t`. Pages get these in the language of the
/// request. The rest, such as validation and email texts, stays on the server.
pub const PAGE_TEXTS: &[&str] = &[
    "Accept invitation",
    "Account menu",
    "Add webhook",
    "Already have an account?",
    "API keys",
    "Appearance",
    "At least 8 characters, with upper and lowercase letters and a number.",
    "Avatar",
    "Back to log in",
    "Cancel",
    "Cancel request",
    "Change password",
    "Change your email address. Your current address stays active until you confirm the new one.",
    "Check your inbox",
    "Choose a new password",
    "Choose the theme for this browser.",
    "Choose which optional emails you receive.",
    "Close",
    "Close menu",
    "Confirm password",
    "Copy this key now. It will not be shown again.",
    "Create account",
    "Create an account",
    "Create API key",
    "Create team",
    "Created :date",
    "Current email: :email",
    "Current password",
    "Dark",
    "Dashboard",
    "Decline",
    "Delete",
    "Delete account",
    "Delete team",
    "Deploy now",
    "Disabled",
    "Dismiss",
    "Displays the mobile sidebar.",
    "Documentation",
    "Edit",
    "Edit webhook",
    "Email",
    "Enabled",
    "Enter your email and we'll send you a reset link.",
    "Events",
    "Explore :link",
    "First name",
    "Forbidden",
    "Forgot password?",
    "Forgot your password?",
    "Go to next page",
    "Go to previous page",
    "Guides to help you get started.",
    "Hello, :name",
    "Invitations",
    "JPEG or PNG, up to 1 MB.",
    "Join :team",
    "Language",
    "Last name",
    "Last used :date",
    "Leave team",
    "Let's get started",
    "Light",
    "Log in",
    "Log out",
    "Main",
    "Make member",
    "Make owner",
    "Mark all as read",
    "Mark as read",
    "Marketing",
    "Member",
    "Members",
    "More pages",
    "Name",
    "Never used",
    "New API key",
    "New email",
    "New features and improvements.",
    "New password",
    "News, offers and announcements.",
    "Next",
    "No account yet?",
    "Not Found",
    "Notifications",
    "Onboarding",
    "Owner",
    "Page :page",
    "Page :page of :pages",
    "Page Expired",
    "Pagination",
    "Password",
    "Pending email: :email",
    "Permanently delete your account and all of its data.",
    "Previous",
    "Product updates",
    "Profile",
    "Profile picture",
    "Read",
    "Read the :link",
    "Remember me",
    "Remove",
    "Remove avatar",
    "Request a new link",
    "Request email change",
    "Resend",
    "Resend confirmation",
    "Resend verification email",
    "Reset links work once and expire after an hour. Request a new one to continue.",
    "Reset password",
    "Revoke",
    "Revoke API key",
    "Save",
    "Scopes",
    "Security and account emails are always sent.",
    "Send invitation",
    "Send reset link",
    "Send test",
    "Server Error",
    "Service Unavailable",
    "Settings",
    "Sidebar",
    "Sign up",
    "Signing secret",
    "Skip to content",
    "Something went wrong.",
    "System",
    "Team menu",
    "Team name",
    "Team settings",
    "Teams",
    "Theme",
    "This action cannot be undone. All members will lose access to this team.",
    "This action cannot be undone. Your account and all of its data will be permanently deleted.",
    "This is your personal team. It cannot be deleted.",
    "This key will stop working immediately.",
    "This link has expired",
    "Toggle Sidebar",
    "Too Many Requests",
    "Try again",
    "URL",
    "Update your name and language.",
    "Upload avatar",
    "We could not load this.",
    "We sent a verification link to :email. Open it to finish setting up your account.",
    "We'll email you a link to verify your address.",
    "Webhooks",
    "Welcome back. Enter your email and password.",
    "With so many options available to you, we suggest you start with the following:",
    "Write",
    "You have been invited to join :team.",
    "You have no unread notifications.",
    "You'll be signed out on every device.",
    "Your other sessions will be signed out.",
    "You're signed in as :email.",
];

/// The translations of `PAGE_TEXTS` in the language of the request, by their English text. A page
/// shows a text without one as written, so English pages do not get each text twice.
pub fn page_texts() -> Map<String, Value> {
    PAGE_TEXTS
        .iter()
        .map(|&text| (text, lang::get!(text)))
        .filter(|(text, translation)| text != translation)
        .map(|(text, translation)| (text.to_owned(), Value::from(translation)))
        .collect()
}

/// The text of each API `message` code in the language of the request, by the code.
pub fn code_texts() -> Map<String, Value> {
    codes::ALL
        .iter()
        .map(|code| (code.name().to_owned(), Value::from(lang::get!(code.text()))))
        .collect()
}

/// A language that a person can choose, with its own name in that language.
#[derive(Serialize)]
pub struct Language {
    pub code: String,
    pub name: String,
}

/// The languages that a person can choose: the default one, then one for each file in `lang/`.
pub fn languages() -> Vec<Language> {
    let app = &laravel::config().app;
    let mut codes = vec![app.locale.clone()];

    if let Ok(entries) = std::fs::read_dir(app.base_path.join("lang")) {
        let mut files: Vec<String> = entries
            .flatten()
            .filter_map(|entry| {
                let path = entry.path();
                let name = entry.file_name().into_string().ok()?;

                if !path.is_file() || path.extension()? != "json" || name.starts_with('.') {
                    return None;
                }

                path.file_stem()?.to_str().map(str::to_owned)
            })
            .collect();
        files.sort();

        for code in files {
            if !codes.contains(&code) {
                codes.push(code);
            }
        }
    }

    codes
        .into_iter()
        .map(|code| Language {
            name: language_name(&code),
            code,
        })
        .collect()
}

fn language_name(code: &str) -> String {
    match code {
        "en" => "English".to_owned(),
        "de" => "Deutsch".to_owned(),
        _ => code.to_owned(),
    }
}

/// Whether the application has the language: the default one, or one with a file in `lang/`.
pub fn is_supported(locale: &str) -> bool {
    let app = &laravel::config().app;

    locale == app.locale || app.base_path.join("lang").join(format!("{locale}.json")).is_file()
}

/// The language to keep on a new account: the one of the request, unless it is the default one,
/// so that a person who did not choose a language keeps getting the one that their browser asks for.
pub fn account_locale() -> Option<String> {
    Some(lang::locale()).filter(|locale| *locale != laravel::config().app.locale)
}

/// The direction that the language is written in.
pub fn direction() -> &'static str {
    let locale = lang::locale();
    let language = locale.split(['_', '-']).next().unwrap_or_default();

    match language {
        "ar" | "arc" | "ckb" | "dv" | "fa" | "he" | "ks" | "ps" | "sd" | "ug" | "ur" | "yi" => "rtl",
        _ => "ltr",
    }
}

pub fn number(value: impl Into<Decimal>) -> String {
    let value = value.into();

    DecimalFormatter::try_new(icu_locale().into(), Default::default())
        .map_or_else(|_| value.to_string(), |formatter| formatter.format(&value).to_string())
}

/// The calendar date in UTC, such as "December 22, 2026".
pub fn date(at: Timestamp) -> String {
    let date = at.to_zoned_datetime(tz::TimeZone::UTC).date();
    let iso = Date::try_new_iso(date.year().into(), date.month() as u8, date.day() as u8);
    let formatter = DateTimeFormatter::try_new(icu_locale().into(), fieldsets::YMD::long());

    match (iso, formatter) {
        (Ok(iso), Ok(formatter)) => formatter.format(&iso).to_string(),
        _ => date.to_string(),
    }
}

/// An amount in the currency's smallest unit, such as cents for EUR.
pub fn money(minor_units: i64, currency: &str) -> String {
    let digits = minor_unit_digits(currency);
    let mut amount = Decimal::from(minor_units);
    amount.multiply_pow10(-digits);
    amount.pad_end(-digits);

    lang::get!(":currency :amount", currency = currency, amount = number(amount))
}

fn icu_locale() -> IcuLocale {
    lang::locale().replace('_', "-").parse().unwrap_or(IcuLocale::UNKNOWN)
}

/// The decimal places of a currency in ISO 4217, which payment providers use for amounts.
fn minor_unit_digits(currency: &str) -> i16 {
    match currency {
        "BIF" | "CLP" | "DJF" | "GNF" | "ISK" | "JPY" | "KMF" | "KRW" | "PYG" | "RWF" | "UGX" | "UYI" | "VND"
        | "VUV" | "XAF" | "XOF" | "XPF" => 0,
        "BHD" | "IQD" | "JOD" | "KWD" | "LYD" | "OMR" | "TND" => 3,
        _ => 2,
    }
}
