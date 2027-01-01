//! The billing provider contract and an in-memory provider for tests.

use std::sync::{Mutex, MutexGuard};

use async_trait::async_trait;
use laravel::time::Timestamp;
use serde::{Deserialize, Serialize};

use crate::http::{codes, envelope};

/// What to charge and where the customer returns after paying.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CheckoutRequest {
    pub product_id: String,
    pub success_url: String,
    pub customer_email: String,
    pub team_id: u64,
}

/// A created checkout session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Checkout {
    pub id: String,
    pub url: String,
}

/// One invoice of a customer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Invoice {
    pub id: String,
    pub description: Option<String>,
    pub amount: i64,
    pub currency: String,
    pub status: String,
    pub created_at: Timestamp,
}

/// The operations that the provider offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BillingOperation {
    CreateCheckout,
    CustomerPortal,
    CancelSubscription,
    RecentInvoices,
    UpdateCustomerEmail,
}

impl BillingOperation {
    pub fn name(self) -> &'static str {
        match self {
            Self::CreateCheckout => "create_checkout",
            Self::CustomerPortal => "customer_portal",
            Self::CancelSubscription => "cancel_subscription",
            Self::RecentInvoices => "recent_invoices",
            Self::UpdateCustomerEmail => "update_customer_email",
        }
    }
}

/// What the application asks of its billing provider.
#[async_trait]
pub trait BillingProvider: Send + Sync {
    async fn create_checkout(&self, request: CheckoutRequest) -> laravel::Result<Checkout>;
    async fn customer_portal(&self, customer_id: &str) -> laravel::Result<String>;
    async fn cancel_subscription(&self, subscription_id: &str) -> laravel::Result<()>;
    async fn recent_invoices(&self, customer_id: &str, limit: u32) -> laravel::Result<Vec<Invoice>>;
    async fn update_customer_email(&self, customer_id: &str, email: &str) -> laravel::Result<()>;
}

/// The error of every billing failure: 502 with the `E_BILLING` code.
pub fn unavailable() -> laravel::Error {
    envelope::fail(502, codes::E_BILLING)
}

/// A provider that answers from memory and records each call.
pub struct FakeBilling {
    state: Mutex<FakeState>,
}

struct FakeState {
    checkout: Checkout,
    portal: String,
    invoices: Vec<Invoice>,
    failing: Vec<BillingOperation>,
    checkout_requests: Vec<CheckoutRequest>,
    portal_requests: Vec<String>,
    cancellations: Vec<String>,
    invoice_requests: Vec<(String, u32)>,
    email_updates: Vec<(String, String)>,
}

impl FakeBilling {
    pub fn new() -> Self {
        Self {
            state: Mutex::new(FakeState {
                checkout: Checkout {
                    id: "ch_fake".to_owned(),
                    url: "https://creem.test/checkout".to_owned(),
                },
                portal: "https://creem.test/portal".to_owned(),
                invoices: Vec::new(),
                failing: Vec::new(),
                checkout_requests: Vec::new(),
                portal_requests: Vec::new(),
                cancellations: Vec::new(),
                invoice_requests: Vec::new(),
                email_updates: Vec::new(),
            }),
        }
    }

    pub fn checkout(self, id: &str, url: &str) -> Self {
        self.state().checkout = Checkout {
            id: id.to_owned(),
            url: url.to_owned(),
        };

        self
    }

    pub fn portal(self, url: &str) -> Self {
        self.state().portal = url.to_owned();

        self
    }

    pub fn invoices(self, invoices: Vec<Invoice>) -> Self {
        self.state().invoices = invoices;

        self
    }

    pub fn fail(self, operation: BillingOperation) -> Self {
        let mut state = self.state();
        if !state.failing.contains(&operation) {
            state.failing.push(operation);
        }
        drop(state);

        self
    }

    pub fn checkout_requests(&self) -> Vec<CheckoutRequest> {
        self.state().checkout_requests.clone()
    }

    pub fn portal_requests(&self) -> Vec<String> {
        self.state().portal_requests.clone()
    }

    pub fn cancellations(&self) -> Vec<String> {
        self.state().cancellations.clone()
    }

    pub fn invoice_requests(&self) -> Vec<(String, u32)> {
        self.state().invoice_requests.clone()
    }

    pub fn email_updates(&self) -> Vec<(String, String)> {
        self.state().email_updates.clone()
    }

    fn state(&self) -> MutexGuard<'_, FakeState> {
        self.state.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

impl Default for FakeBilling {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl BillingProvider for FakeBilling {
    async fn create_checkout(&self, request: CheckoutRequest) -> laravel::Result<Checkout> {
        let mut state = self.state();
        state.checkout_requests.push(request);
        if state.failing.contains(&BillingOperation::CreateCheckout) {
            return Err(unavailable());
        }

        Ok(state.checkout.clone())
    }

    async fn customer_portal(&self, customer_id: &str) -> laravel::Result<String> {
        let mut state = self.state();
        state.portal_requests.push(customer_id.to_owned());
        if state.failing.contains(&BillingOperation::CustomerPortal) {
            return Err(unavailable());
        }

        Ok(state.portal.clone())
    }

    async fn cancel_subscription(&self, subscription_id: &str) -> laravel::Result<()> {
        let mut state = self.state();
        state.cancellations.push(subscription_id.to_owned());
        if state.failing.contains(&BillingOperation::CancelSubscription) {
            return Err(unavailable());
        }

        Ok(())
    }

    async fn recent_invoices(&self, customer_id: &str, limit: u32) -> laravel::Result<Vec<Invoice>> {
        let mut state = self.state();
        state.invoice_requests.push((customer_id.to_owned(), limit));
        if state.failing.contains(&BillingOperation::RecentInvoices) {
            return Err(unavailable());
        }

        Ok(state.invoices.clone())
    }

    async fn update_customer_email(&self, customer_id: &str, email: &str) -> laravel::Result<()> {
        let mut state = self.state();
        state.email_updates.push((customer_id.to_owned(), email.to_owned()));
        if state.failing.contains(&BillingOperation::UpdateCustomerEmail) {
            return Err(unavailable());
        }

        Ok(())
    }
}
