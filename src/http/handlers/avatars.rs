use laravel::db::{self, col};
use laravel::http::UploadedFile;
use laravel::lang;
use laravel::model::update;
use laravel::prelude::*;
use laravel::storage::{self, FileResponse};

use crate::http::handlers::profiles;
use crate::models::{User, UserPolicy};

#[laravel::input]
#[validate(authenticated)]
pub struct UpdateAvatar {
    #[validate(required, mimes("jpg", "png"), extensions("jpg", "jpeg", "png"), max_kilobytes(1024))]
    pub avatar: UploadedFile,
}

pub async fn store(
    Authenticated(user): Authenticated<User>,
    Valid(form): Valid<UpdateAvatar>,
) -> laravel::Result<Redirect> {
    user.authorize(UserPolicy::update_avatar, &user).await?;

    let user_id = user.id;
    let new_path = form.avatar.store(format!("users/{user_id}")).await?;

    let old_path = match db::transaction(async |_| {
        let mut locked: User = db::table("users")
            .filter(col("id").eq(user_id))
            .lock_for_no_key_update()
            .first_or_fail()
            .await?;
        let old_path = locked.avatar_path.clone();

        update!(locked {
            avatar_path: Some(new_path.clone())
        })
        .await?;

        Ok(old_path)
    })
    .await
    {
        Ok(old_path) => old_path,
        Err(error) => {
            delete_quietly(user_id, &new_path).await;
            return Err(error);
        }
    };

    if let Some(old) = old_path {
        delete_quietly(user_id, &old).await;
    }

    Ok(redirect!(profiles::edit).with("status", lang::get!("Your avatar has been updated.")))
}

pub async fn destroy(Authenticated(user): Authenticated<User>) -> laravel::Result<Redirect> {
    user.authorize(UserPolicy::update_avatar, &user).await?;

    let user_id = user.id;
    let old_path = db::transaction(async |_| {
        let mut locked: User = db::table("users")
            .filter(col("id").eq(user_id))
            .lock_for_no_key_update()
            .first_or_fail()
            .await?;
        let old_path = locked.avatar_path.clone();

        if old_path.is_some() {
            update!(locked {
                avatar_path: None::<String>
            })
            .await?;
        }

        Ok(old_path)
    })
    .await?;

    if let Some(old) = old_path {
        delete_quietly(user_id, &old).await;
    }

    Ok(redirect!(profiles::edit).with("status", lang::get!("Your avatar has been removed.")))
}

async fn delete_quietly(user_id: u64, path: &str) {
    if let Err(error) = storage::delete(path).await {
        tracing::warn!(user_id, path, error = %error, "failed to delete avatar file");
    }
}

pub async fn show(Authenticated(actor): Authenticated<User>, target: User) -> laravel::Result<FileResponse> {
    if actor.id != target.id {
        laravel::abort!(404);
    }

    let Some(path) = target.avatar_path else {
        laravel::abort!(404);
    };

    storage::response(&path)
}
