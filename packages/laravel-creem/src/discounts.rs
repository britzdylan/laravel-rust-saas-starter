//! Discount requests against the Creem API.

use serde::Serialize;

use crate::types::Discount;
use crate::{CreemClient, CreemError};

/// Discount operations for a configured Creem client.
#[derive(Clone, Copy)]
pub struct DiscountService<'a> {
    client: &'a CreemClient,
}

impl<'a> DiscountService<'a> {
    pub(crate) fn new(client: &'a CreemClient) -> Self {
        Self { client }
    }

    pub async fn create(&self, request: impl Serialize) -> Result<Discount, CreemError> {
        self.client.post("discounts", &[], request).await
    }

    pub async fn find(&self, discount_id: &str) -> Result<Discount, CreemError> {
        self.client.get("discounts", &[], &[("discount_id", discount_id)]).await
    }

    pub async fn find_by_code(&self, code: &str) -> Result<Discount, CreemError> {
        self.client.get("discounts", &[], &[("discount_code", code)]).await
    }

    pub async fn delete(&self, discount_id: &str) -> Result<Discount, CreemError> {
        self.client
            .delete("discounts/{id}/delete", &[("id", discount_id)])
            .await
    }
}
