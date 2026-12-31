//! Checkout requests against the Creem API.

use serde_json::Value;

use crate::types::{Checkout, CreateCheckoutRequest};
use crate::{CreemClient, CreemError};

/// Checkout operations for a configured Creem client.
#[derive(Clone, Copy)]
pub struct CheckoutService<'a> {
    client: &'a CreemClient,
}

impl<'a> CheckoutService<'a> {
    pub(crate) fn new(client: &'a CreemClient) -> Self {
        Self { client }
    }

    pub async fn create(&self, request: CreateCheckoutRequest) -> Result<Checkout, CreemError> {
        let body = match serde_json::to_value(&request) {
            Ok(Value::Object(map)) => map,
            Ok(_) => return Err(CreemError::Decode),
            Err(_) => return Err(CreemError::Decode),
        };

        if is_invalid_create(&body) {
            return Err(CreemError::InvalidRequest);
        }

        self.client.post("checkouts", &[], Value::Object(body)).await
    }

    pub async fn find(&self, checkout_id: &str) -> Result<Checkout, CreemError> {
        self.client.get("checkouts", &[], &[("checkout_id", checkout_id)]).await
    }
}

fn is_invalid_create(body: &serde_json::Map<String, Value>) -> bool {
    let has_product_id = has_value(body, "product_id");
    let has_price_id = has_value(body, "price_id");
    let has_payment_method_id = has_value(body, "payment_method_id");
    let off_session = body.get("off_session") == Some(&Value::Bool(true));

    if has_product_id && has_price_id {
        return true;
    }

    has_product_id && has_payment_method_id || has_product_id && off_session
}

fn has_value(body: &serde_json::Map<String, Value>, key: &str) -> bool {
    match body.get(key) {
        None => false,
        Some(Value::Null) => false,
        Some(Value::String(value)) if value.is_empty() => false,
        Some(_) => true,
    }
}
