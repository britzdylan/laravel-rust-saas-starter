use laravel::prelude::*;
use serde_json::{Value, json};

use crate::http::codes;
use crate::http::envelope::Envelope;
use crate::models::Team;

pub async fn show(request: Request) -> laravel::Result<Envelope<Value>> {
    let team = request.extension::<Team>().or_abort(500)?;

    Ok(Envelope::ok(
        codes::M_TEAM,
        json!({
            "id": team.id,
            "name": &team.name,
            "personal": team.personal,
        }),
    ))
}
