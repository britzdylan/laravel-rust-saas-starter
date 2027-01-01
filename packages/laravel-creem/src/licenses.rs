//! License requests against the Creem API.

use serde_json::json;

use crate::types::License;
use crate::{CreemClient, CreemError};

/// License operations for a configured Creem client.
#[derive(Clone, Copy)]
pub struct LicenseService<'a> {
    client: &'a CreemClient,
}

impl<'a> LicenseService<'a> {
    pub(crate) fn new(client: &'a CreemClient) -> Self {
        Self { client }
    }

    pub async fn validate(&self, key: &str, instance_id: Option<&str>) -> Result<License, CreemError> {
        let body = match instance_id {
            Some(instance_id) => json!({"key": key, "instance_id": instance_id}),
            None => json!({"key": key}),
        };

        self.client.post("licenses/validate", &[], body).await
    }

    pub async fn activate(&self, key: &str, instance_name: &str) -> Result<License, CreemError> {
        let body = json!({"key": key, "instance_name": instance_name});

        self.client.post("licenses/activate", &[], body).await
    }

    pub async fn deactivate(&self, key: &str, instance_id: &str) -> Result<License, CreemError> {
        let body = json!({"key": key, "instance_id": instance_id});

        self.client.post("licenses/deactivate", &[], body).await
    }
}
