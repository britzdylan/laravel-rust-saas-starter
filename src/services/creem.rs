use async_trait::async_trait;
use laravel::http::client;
use laravel::time::{ExactDuration, Timestamp, ToSpan};
use serde::Deserialize;
use serde_json::json;

use crate::config::services::Creem;
use crate::services::billing::{BillingOperation, BillingProvider, Checkout, CheckoutRequest, Invoice, unavailable};

pub struct CreemBilling {
    api_key: Option<String>,
    base_url: String,
    timeout: ExactDuration,
}

impl CreemBilling {
    pub fn from_config(settings: &Creem) -> Self {
        let api_key = settings
            .api_key
            .as_deref()
            .map(str::trim)
            .filter(|key| !key.is_empty())
            .map(str::to_owned);
        let base_url = if settings.test_mode {
            "https://test-api.creem.io"
        } else {
            "https://api.creem.io"
        };

        Self {
            api_key,
            base_url: base_url.to_owned(),
            timeout: 10.seconds().into(),
        }
    }

    pub fn with_endpoint(api_key: &str, base_url: &str, timeout: ExactDuration) -> Self {
        let api_key = Some(api_key.trim()).filter(|key| !key.is_empty()).map(str::to_owned);

        Self {
            api_key,
            base_url: base_url.trim_end_matches('/').to_owned(),
            timeout,
        }
    }

    fn key(&self) -> Result<&str, laravel::Error> {
        self.api_key.as_deref().ok_or_else(unavailable)
    }
}

#[derive(Deserialize)]
struct CheckoutResponse {
    id: String,
    checkout_url: String,
}

#[derive(Deserialize)]
struct PortalResponse {
    customer_portal_link: String,
}

#[derive(Deserialize)]
struct TransactionsResponse {
    items: Vec<Transaction>,
}

#[derive(Deserialize)]
struct Transaction {
    id: String,
    description: String,
    amount: i64,
    currency: String,
    status: String,
    created_at: i64,
}

fn warn_without_status(operation: BillingOperation) {
    tracing::warn!(operation = operation.name(), "Creem request failed");
}

fn warn_with_status(operation: BillingOperation, status: u16) {
    tracing::warn!(operation = operation.name(), status = status, "Creem request failed");
}

#[async_trait]
impl BillingProvider for CreemBilling {
    async fn create_checkout(&self, request: CheckoutRequest) -> laravel::Result<Checkout> {
        let operation = BillingOperation::CreateCheckout;
        let key = self.key()?;
        let body = json!({
            "product_id": request.product_id,
            "success_url": request.success_url,
            "customer": { "email": request.customer_email },
            "metadata": { "team_id": request.team_id.to_string() },
        });
        let response = client::post(format!("{}/v1/checkouts", self.base_url))
            .header("x-api-key", key)
            .accept_json()
            .timeout(self.timeout)
            .json(body)
            .await
            .map_err(|_| {
                warn_without_status(operation);
                unavailable()
            })?;
        let status = response.status().as_u16();
        if !response.successful() {
            warn_with_status(operation, status);
            return Err(unavailable());
        }
        let checkout: CheckoutResponse = response.json().map_err(|_| {
            warn_with_status(operation, status);
            unavailable()
        })?;

        Ok(Checkout {
            id: checkout.id,
            url: checkout.checkout_url,
        })
    }

    async fn customer_portal(&self, customer_id: &str) -> laravel::Result<String> {
        let operation = BillingOperation::CustomerPortal;
        let key = self.key()?;
        let response = client::post(format!("{}/v1/customers/billing", self.base_url))
            .header("x-api-key", key)
            .accept_json()
            .timeout(self.timeout)
            .json(json!({ "customer_id": customer_id }))
            .await
            .map_err(|_| {
                warn_without_status(operation);
                unavailable()
            })?;
        let status = response.status().as_u16();
        if !response.successful() {
            warn_with_status(operation, status);
            return Err(unavailable());
        }
        let portal: PortalResponse = response.json().map_err(|_| {
            warn_with_status(operation, status);
            unavailable()
        })?;

        Ok(portal.customer_portal_link)
    }

    async fn cancel_subscription(&self, subscription_id: &str) -> laravel::Result<()> {
        let operation = BillingOperation::CancelSubscription;
        let key = self.key()?;
        let response = client::post(format!("{}/v1/subscriptions/{{id}}/cancel", self.base_url))
            .header("x-api-key", key)
            .accept_json()
            .timeout(self.timeout)
            .url_parameters([("id", subscription_id)])
            .json(json!({ "mode": "immediate" }))
            .await
            .map_err(|_| {
                warn_without_status(operation);
                unavailable()
            })?;
        let status = response.status().as_u16();
        if !response.successful() {
            warn_with_status(operation, status);
            return Err(unavailable());
        }

        Ok(())
    }

    async fn recent_invoices(&self, customer_id: &str, limit: u32) -> laravel::Result<Vec<Invoice>> {
        let operation = BillingOperation::RecentInvoices;
        let key = self.key()?;
        let page_size = limit.to_string();
        let response = client::get(format!("{}/v1/transactions/search", self.base_url))
            .header("x-api-key", key)
            .accept_json()
            .timeout(self.timeout)
            .query([
                ("customer_id", customer_id),
                ("page_number", "1"),
                ("page_size", page_size.as_str()),
            ])
            .await
            .map_err(|_| {
                warn_without_status(operation);
                unavailable()
            })?;
        let status = response.status().as_u16();
        if !response.successful() {
            warn_with_status(operation, status);
            return Err(unavailable());
        }
        let transactions: TransactionsResponse = response.json().map_err(|_| {
            warn_with_status(operation, status);
            unavailable()
        })?;
        let mut invoices = Vec::with_capacity(transactions.items.len());
        for item in transactions.items {
            let created_at = match Timestamp::from_second(item.created_at) {
                Ok(created_at) => created_at,
                Err(_) => {
                    warn_with_status(operation, status);
                    return Err(unavailable());
                }
            };
            invoices.push(Invoice {
                id: item.id,
                description: item.description,
                amount: item.amount,
                currency: item.currency,
                status: item.status,
                created_at,
            });
        }

        Ok(invoices)
    }

    async fn update_customer_email(&self, customer_id: &str, email: &str) -> laravel::Result<()> {
        let operation = BillingOperation::UpdateCustomerEmail;
        let key = self.key()?;
        let response = client::patch(format!("{}/v1/customers", self.base_url))
            .header("x-api-key", key)
            .accept_json()
            .timeout(self.timeout)
            .json(json!({ "customer_id": customer_id, "email": email }))
            .await
            .map_err(|_| {
                warn_without_status(operation);
                unavailable()
            })?;
        let status = response.status().as_u16();
        if !response.successful() {
            warn_with_status(operation, status);
            return Err(unavailable());
        }

        Ok(())
    }
}
