use laravel::event::{Event, listener};

use crate::events::teams::MemberRemoved;
use crate::models::ApiKey;

#[listener]
pub async fn revoke_keys_of_removed_member(event: Event<MemberRemoved>) -> laravel::Result<()> {
    ApiKey::query()
        .filter(ApiKey::team_id.eq(event.team_id) & ApiKey::created_by.eq(event.user_id))
        .delete()
        .await?;

    Ok(())
}
