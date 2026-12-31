//! Customer requests against the Creem API.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::Value;

use crate::types::{Customer, CustomerListRequest, Page, UpdateCustomerRequest, build_list_query};
use crate::{CreemClient, CreemError};

/// Customer operations for a configured Creem client.
#[derive(Clone, Copy)]
pub struct CustomerService<'a> {
    client: &'a CreemClient,
}

impl<'a> CustomerService<'a> {
    pub(crate) fn new(client: &'a CreemClient) -> Self {
        Self { client }
    }

    pub async fn find(&self, customer_id: &str) -> Result<Customer, CreemError> {
        self.client.get("customers", &[], &[("customer_id", customer_id)]).await
    }

    pub async fn find_by_email(&self, email: &str) -> Result<Customer, CreemError> {
        self.client.get("customers", &[], &[("email", email)]).await
    }

    pub async fn list(&self, request: CustomerListRequest) -> Result<Page<Customer>, CreemError> {
        let query = build_list_query(
            &[("email", request.email.as_deref())],
            &request.extra,
            request.page,
            request.page_size,
        );
        let query = query
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect::<Vec<_>>();

        self.client.get("customers/list", &[], &query).await
    }

    pub async fn create_portal_link(&self, customer_id: &str) -> Result<String, CreemError> {
        let body = serde_json::json!({ "customer_id": customer_id });
        let response: PortalLinkResponse = self.client.post("customers/billing", &[], body).await?;

        Ok(response.customer_portal_link)
    }

    pub async fn update(&self, customer_id: &str, request: UpdateCustomerRequest) -> Result<Customer, CreemError> {
        let mut body = match serde_json::to_value(&request) {
            Ok(Value::Object(map)) => map,
            _ => return Err(CreemError::Decode),
        };
        body.insert("customer_id".to_owned(), Value::String(customer_id.to_owned()));

        self.client.patch("customers", &[], Value::Object(body)).await
    }
}

#[allow(dead_code)]
#[derive(Deserialize)]
struct PortalLinkResponse {
    customer_portal_link: String,
    expires_at: Option<String>,
    #[serde(flatten)]
    extra: BTreeMap<String, Value>,
}
