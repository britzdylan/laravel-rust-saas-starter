//! The billing provider backed by the Creem package.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use laravel_creem::{
    CancelMode, CheckoutCustomer, CreateCheckoutRequest, Creem, CreemClient, CreemError, TransactionListRequest,
    UpdateCustomerRequest,
};
use serde_json::json;

use crate::services::billing::{BillingOperation, BillingProvider, Checkout, CheckoutRequest, Invoice, unavailable};

/// The Creem implementation of the billing provider.
pub struct CreemBilling {
    creem: Arc<Creem>,
}

impl CreemBilling {
    pub fn new(creem: Arc<Creem>) -> Self {
        Self { creem }
    }

    fn client(&self, operation: BillingOperation) -> laravel::Result<CreemClient> {
        match self.creem.client() {
            Ok(client) => Ok(client),
            Err(CreemError::MissingApiKey) => Err(unavailable()),
            Err(_) => {
                log_operation(operation);
                Err(unavailable())
            }
        }
    }
}

#[async_trait]
impl BillingProvider for CreemBilling {
    async fn create_checkout(&self, request: CheckoutRequest) -> laravel::Result<Checkout> {
        let operation = BillingOperation::CreateCheckout;
        let client = self.client(operation)?;
        let body = CreateCheckoutRequest {
            product_id: Some(request.product_id),
            success_url: Some(request.success_url),
            customer: Some(CheckoutCustomer {
                email: Some(request.customer_email),
                ..Default::default()
            }),
            metadata: Some(BTreeMap::from([(
                "team_id".to_owned(),
                json!(request.team_id.to_string()),
            )])),
            ..Default::default()
        };
        let checkout = match client.checkouts().create(body).await {
            Ok(checkout) => checkout,
            Err(error) => return Err(failed(operation, &error)),
        };
        let Some(url) = checkout.checkout_url else {
            log_operation(operation);
            return Err(unavailable());
        };

        Ok(Checkout { id: checkout.id, url })
    }

    async fn customer_portal(&self, customer_id: &str) -> laravel::Result<String> {
        let operation = BillingOperation::CustomerPortal;
        let client = self.client(operation)?;

        client
            .customers()
            .create_portal_link(customer_id)
            .await
            .map_err(|error| failed(operation, &error))
    }

    async fn cancel_subscription(&self, subscription_id: &str) -> laravel::Result<()> {
        let operation = BillingOperation::CancelSubscription;
        let client = self.client(operation)?;

        client
            .subscriptions()
            .cancel(subscription_id, CancelMode::Immediate)
            .await
            .map(|_| ())
            .map_err(|error| failed(operation, &error))
    }

    async fn recent_invoices(&self, customer_id: &str, limit: u32) -> laravel::Result<Vec<Invoice>> {
        let operation = BillingOperation::RecentInvoices;
        let client = self.client(operation)?;
        let request = TransactionListRequest {
            page_size: limit,
            ..Default::default()
        };
        let page = match client.transactions().by_customer(customer_id, request).await {
            Ok(page) => page,
            Err(error) => return Err(failed(operation, &error)),
        };
        let mut invoices = Vec::with_capacity(page.items.len());

        for transaction in page.items {
            let Ok(amount) = i64::try_from(transaction.amount) else {
                log_operation(operation);
                return Err(unavailable());
            };
            invoices.push(Invoice {
                id: transaction.id,
                description: transaction.description,
                amount,
                currency: transaction.currency,
                status: transaction.status,
                created_at: transaction.created_at,
            });
        }

        Ok(invoices)
    }

    async fn update_customer_email(&self, customer_id: &str, email: &str) -> laravel::Result<()> {
        let operation = BillingOperation::UpdateCustomerEmail;
        let client = self.client(operation)?;
        let request = UpdateCustomerRequest {
            email: Some(email.to_owned()),
            ..Default::default()
        };

        client
            .customers()
            .update(customer_id, request)
            .await
            .map(|_| ())
            .map_err(|error| failed(operation, &error))
    }
}

fn log_operation(operation: BillingOperation) {
    tracing::warn!(operation = operation.name(), "Creem request failed");
}

fn failed(operation: BillingOperation, error: &CreemError) -> laravel::Error {
    match error {
        CreemError::Api {
            status,
            trace_id: Some(trace_id),
            ..
        } => tracing::warn!(
            operation = operation.name(),
            status = *status,
            trace_id = trace_id.as_str(),
            "Creem request failed"
        ),
        CreemError::Api {
            status, trace_id: None, ..
        } => tracing::warn!(operation = operation.name(), status = *status, "Creem request failed"),
        _ => log_operation(operation),
    }

    unavailable()
}
