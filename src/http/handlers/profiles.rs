use laravel::head::{self, Head};
use laravel::inertia::{self, Page, props};
use laravel::lang;
use laravel::model::update;
use laravel::prelude::*;
use laravel::validation::{Rule, Rules, Sometimes, ValidatesRequest};

use crate::http::handlers::profiles;
use crate::lang::{is_supported, languages};
use crate::models::User;

#[laravel::input(fills = User)]
pub struct UpdateProfile {
    #[validate(required, max_length(30))]
    pub first_name: String,
    #[validate(required, max_length(30))]
    pub last_name: String,
    #[fill(column = "locale")]
    pub language: Sometimes<Option<String>>,
}

impl ValidatesRequest for UpdateProfile {
    async fn authorize(request: &Request) -> laravel::Result<bool> {
        Ok(request.user::<User>().await?.is_some())
    }

    async fn rules(&self, _request: &Request, rules: Rules) -> laravel::Result<Rules> {
        Ok(rules.field(
            "language",
            [Rule::one_of(languages().into_iter().map(|language| language.code))],
        ))
    }
}

pub async fn edit() -> Page {
    head::merge(Head::new().title(lang::get!("Profile")));

    inertia::render("settings/Profile", props! { languages => languages() })
}

pub async fn update(
    Authenticated(mut user): Authenticated<User>,
    Valid(form): Valid<UpdateProfile>,
) -> laravel::Result<Redirect> {
    update!(user { ..&form }).await?;

    if let Some(locale) = user.locale.clone().filter(|locale| is_supported(locale)) {
        lang::set_locale(locale);
    }

    Ok(redirect!(profiles::edit).with("status", lang::get!("Your profile has been saved.")))
}
