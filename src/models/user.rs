use std::panic::Location;
use std::path::Path;

use laravel::auth::{Authenticatable, MustVerifyEmail, RememberToken, policy};
use laravel::hash::PasswordHash;
use laravel::mail::Address;
use laravel::model::{
    __Has, BelongsToMany, Factory, Faker, ForMorph, ForParent, IntoChildren, IntoCreate, IntoMorphParent, IntoParent,
    JoinItem, Many, Model, Morph, Variant, create, joined, model, update,
};
use laravel::time::Timestamp;

use crate::models::{Team, TeamMembership, TeamRole};

#[model]
#[derive(Authenticatable, MustVerifyEmail)]
pub struct User {
    pub id: u64,
    pub first_name: String,
    pub last_name: String,
    pub email: String,
    pub email_verified_at: Option<Timestamp>,
    pub pending_email: Option<String>,
    #[serde(skip)]
    pub pending_email_token: Option<String>,
    #[serde(skip)]
    pub password: PasswordHash,
    #[serde(skip)]
    pub remember_token: Option<RememberToken>,
    #[serde(skip)]
    pub avatar_path: Option<String>,
    pub locale: Option<String>,
    #[serde(skip)]
    pub current_team_id: Option<u64>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[belongs_to_many]
    pub teams: BelongsToMany<Team, TeamMembership>,
}

impl User {
    pub fn full_name(&self) -> String {
        format!("{} {}", self.first_name, self.last_name)
    }

    pub fn avatar_url(&self) -> Option<String> {
        let stem = self
            .avatar_path
            .as_deref()
            .and_then(|path| Path::new(path).file_stem()?.to_str())?;

        Some(format!("/users/{}/avatar?v={stem}", self.id))
    }

    pub async fn current_team(&self) -> laravel::Result<Option<(Team, TeamRole)>> {
        if let Some(team_id) = self.current_team_id
            && let Some(team) = Team::find(team_id).await?
            && let Some(role) = team.role_of(self).await?
        {
            return Ok(Some((team, role)));
        }

        let Some(team) = self
            .teams()
            .query()
            .filter(Team::personal.eq(true))
            .order_by(Team::id)
            .first()
            .await?
        else {
            return Ok(None);
        };

        let Some(role) = team.role_of(self).await? else {
            return Ok(None);
        };

        Ok(Some((team, role)))
    }

    pub fn factory() -> UserFactory {
        UserFactory(
            Factory::__new(|fake| IntoCreate::__into_create(UserFactory::definition(fake), Location::caller()))
                .after_creating(|user| async move {
                    let team = create!(Team {
                        name: user.full_name(),
                        personal: true,
                    })
                    .await?;

                    team.users()
                        .attach((&user, joined!(TeamMembership { role: TeamRole::Owner })))
                        .await?;

                    let mut user = user;
                    update!(user {
                        current_team_id: Some(team.id)
                    })
                    .await?;

                    Ok(())
                }),
        )
    }
}

pub struct UserPolicy;

#[policy]
impl UserPolicy {
    pub fn update_avatar(actor: &User, target: &User) -> bool {
        actor.id == target.id
    }
}

impl From<&User> for Address {
    fn from(user: &User) -> Self {
        // Without it, an email follows the language of the request that sends it.
        let locale = user
            .locale
            .clone()
            .unwrap_or_else(|| laravel::config().app.locale.clone());

        Address::new(&user.email)
            .with_name(user.full_name())
            .with_locale(locale)
    }
}

#[derive(Clone, Debug)]
pub struct UserFactory(Factory<User>);

impl UserFactory {
    fn definition(fake: &mut Faker) -> impl IntoCreate<User> {
        create!(User {
            first_name: fake.first_name(),
            last_name: fake.last_name(),
            email: fake.unique().email(),
            email_verified_at: laravel::now(),
            password: "password",
        })
    }

    pub fn state(
        self,
        state: impl Fn(<User as Model>::Create, &mut Faker) -> <User as Model>::Create + Send + Sync + 'static,
    ) -> Self {
        Self(self.0.state(state))
    }

    #[track_caller]
    pub fn has<R, Q, C>(self, relation: R, children: C) -> Self
    where
        R: Fn(&User) -> Q + Copy + Send + Sync + 'static,
        Q: laravel::model::ChildrenQuery<User>,
        C: IntoChildren<User, Q>,
    {
        Self(self.0.has(relation, children))
    }

    #[track_caller]
    pub fn for_<R, Q, P>(self, relation: R, parent: P) -> Self
    where
        R: Fn(&User) -> Q + Copy + Send + Sync + 'static,
        Q: laravel::model::ParentQuery<User, P>,
    {
        Self(self.0.for_(relation, parent))
    }

    pub fn recycle<N: Model>(self, models: impl laravel::model::IntoModels<N>) -> Self {
        Self(self.0.recycle(models))
    }

    pub fn after_creating<F, Fut>(self, callback: F) -> Self
    where
        F: Fn(User) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = laravel::Result<()>> + Send + 'static,
    {
        Self(self.0.after_creating(callback))
    }

    pub fn count(self, count: usize) -> Many<User> {
        self.0.count(count)
    }

    #[track_caller]
    pub fn create(self) -> <User as Model>::Create {
        self.0.create()
    }

    pub fn unverified(self) -> Self {
        self.state(|user, _| user.email_verified_at(None::<Timestamp>))
    }
}

impl IntoParent<User> for UserFactory {
    fn __parent(self) -> laravel::model::Parent<User> {
        self.0.__parent()
    }
}

impl<__E> IntoMorphParent<__E> for UserFactory
where
    __E: Morph + Variant<User> + From<User>,
{
    fn __morph_parent(self) -> laravel::model::MorphParent<__E> {
        laravel::model::MorphParent::__of(self.0.__parent())
    }
}

impl<__E> ForMorph<__E> for UserFactory
where
    __E: Morph + Variant<User> + From<User>,
{
    fn __for_morph(self) -> laravel::model::MorphShared<__E> {
        laravel::model::__for_morph::<__E, User>(self)
    }
}

impl ForParent<User> for UserFactory {
    fn __for_parent(self) -> laravel::model::Shared<User> {
        ForParent::__for_parent(self.0)
    }
}

impl<P: Model + __Has<User>> IntoChildren<P, laravel::db::Builder<User>> for UserFactory {
    fn __children(self) -> laravel::model::Children<User> {
        IntoChildren::<P, laravel::db::Builder<User>>::__children(self.0)
    }
}

impl<P: Model, J: JoinItem<User>> IntoChildren<P, laravel::model::ManyToMany<P, User, J>> for UserFactory {
    fn __children(self) -> laravel::model::Children<User> {
        IntoChildren::<P, laravel::model::ManyToMany<P, User, J>>::__children(self.0)
    }
}
