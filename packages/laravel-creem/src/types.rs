//! Shared Creem response types and list query construction.

use std::collections::BTreeMap;

use serde::de::Deserializer;
use serde::ser::{SerializeMap, Serializer};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The Creem mode of a record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Mode {
    Test,
    Prod,
    Sandbox,
    Unknown(String),
}

impl Serialize for Mode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let value = match self {
            Self::Test => "test",
            Self::Prod => "prod",
            Self::Sandbox => "sandbox",
            Self::Unknown(value) => value.as_str(),
        };

        serializer.serialize_str(value)
    }
}

impl<'de> Deserialize<'de> for Mode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;

        Ok(match value.as_str() {
            "test" => Self::Test,
            "prod" => Self::Prod,
            "sandbox" => Self::Sandbox,
            _ => Self::Unknown(value),
        })
    }
}

/// A Creem pagination block.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Pagination {
    pub total_records: u64,
    pub total_pages: u64,
    pub current_page: u64,
    pub next_page: Option<u64>,
    pub prev_page: Option<u64>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A page of Creem records.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Page<T> {
    pub items: Vec<T>,
    pub pagination: Pagination,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

impl<T> Page<T> {
    pub fn total(&self) -> u64 {
        self.pagination.total_records
    }
}

/// A reference that is either an id or an expanded object.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Expandable<T> {
    Id(String),
    Object(T),
}

impl<T> Expandable<T> {
    pub fn object(&self) -> Option<&T> {
        match self {
            Self::Id(_) => None,
            Self::Object(object) => Some(object),
        }
    }
}

impl Expandable<Product> {
    pub fn id(&self) -> &str {
        match self {
            Self::Id(id) => id,
            Self::Object(product) => &product.id,
        }
    }
}

impl Expandable<Customer> {
    pub fn id(&self) -> &str {
        match self {
            Self::Id(id) => id,
            Self::Object(customer) => &customer.id,
        }
    }
}

/// A Creem product.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Product {
    pub id: String,
    pub mode: Mode,
    pub object: String,
    pub name: Option<String>,
    pub description: Option<String>,
    pub image_url: Option<String>,
    pub image_urls: Option<Vec<String>>,
    pub price: Option<u64>,
    pub currency: Option<String>,
    pub billing_type: Option<String>,
    pub billing_period: Option<String>,
    pub recurring_interval: Option<String>,
    pub recurring_interval_count: Option<u32>,
    pub trial_period_days: Option<u32>,
    pub trial_price: Option<u64>,
    pub pay_what_you_want: Option<bool>,
    pub suggested_price: Option<u64>,
    pub status: Option<String>,
    pub tax_mode: Option<String>,
    pub tax_category: Option<String>,
    pub business_net_pricing: Option<bool>,
    pub product_url: Option<String>,
    pub default_success_url: Option<String>,
    pub custom_fields: Option<Vec<Value>>,
    pub abandoned_cart_recovery_enabled: Option<bool>,
    pub cancel_reason_email_enabled: Option<bool>,
    pub external_id: Option<String>,
    pub metadata: Option<BTreeMap<String, Value>>,
    pub features: Option<Vec<Value>>,
    pub usage_prices: Option<Vec<Value>>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A Creem customer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Customer {
    pub id: String,
    pub mode: Mode,
    pub object: String,
    pub email: String,
    pub name: Option<String>,
    pub metadata: Option<BTreeMap<String, Value>>,
    pub country: Option<String>,
    pub external_id: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Request body for creating a product.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CreateProductRequest {
    pub name: String,
    pub description: String,
    pub price: u64,
    pub currency: String,
    pub billing_type: String,
    pub billing_period: Option<String>,
    pub recurring_interval: Option<String>,
    pub recurring_interval_count: Option<u32>,
    pub trial_period_days: Option<u32>,
    pub trial_price: Option<u64>,
    pub image_url: Option<String>,
    pub image_urls: Option<Vec<String>>,
    pub pay_what_you_want: Option<bool>,
    pub suggested_price: Option<u64>,
    pub tax_mode: Option<String>,
    pub tax_category: Option<String>,
    pub business_net_pricing: Option<bool>,
    pub default_success_url: Option<String>,
    pub external_id: Option<String>,
    pub metadata: Option<BTreeMap<String, Value>>,
    pub custom_fields: Option<Vec<Value>>,
    pub abandoned_cart_recovery_enabled: Option<bool>,
    pub cancel_reason_email_enabled: Option<bool>,
    pub features: Option<Vec<Value>>,
    pub usage_prices: Option<Vec<Value>>,
    pub status: Option<String>,
    pub extra: BTreeMap<String, Value>,
}

const CREATE_PRODUCT_FIELDS: &[&str] = &[
    "name",
    "description",
    "price",
    "currency",
    "billing_type",
    "billing_period",
    "recurring_interval",
    "recurring_interval_count",
    "trial_period_days",
    "trial_price",
    "image_url",
    "image_urls",
    "pay_what_you_want",
    "suggested_price",
    "tax_mode",
    "tax_category",
    "business_net_pricing",
    "default_success_url",
    "external_id",
    "metadata",
    "custom_fields",
    "abandoned_cart_recovery_enabled",
    "cancel_reason_email_enabled",
    "features",
    "usage_prices",
    "status",
];

impl Serialize for CreateProductRequest {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;

        map.serialize_entry("name", &self.name)?;
        map.serialize_entry("description", &self.description)?;
        map.serialize_entry("price", &self.price)?;
        map.serialize_entry("currency", &self.currency)?;
        map.serialize_entry("billing_type", &self.billing_type)?;
        serialize_optional(&mut map, "billing_period", &self.billing_period)?;
        serialize_optional(&mut map, "recurring_interval", &self.recurring_interval)?;
        serialize_optional(&mut map, "recurring_interval_count", &self.recurring_interval_count)?;
        serialize_optional(&mut map, "trial_period_days", &self.trial_period_days)?;
        serialize_optional(&mut map, "trial_price", &self.trial_price)?;
        serialize_optional(&mut map, "image_url", &self.image_url)?;
        serialize_optional(&mut map, "image_urls", &self.image_urls)?;
        serialize_optional(&mut map, "pay_what_you_want", &self.pay_what_you_want)?;
        serialize_optional(&mut map, "suggested_price", &self.suggested_price)?;
        serialize_optional(&mut map, "tax_mode", &self.tax_mode)?;
        serialize_optional(&mut map, "tax_category", &self.tax_category)?;
        serialize_optional(&mut map, "business_net_pricing", &self.business_net_pricing)?;
        serialize_optional(&mut map, "default_success_url", &self.default_success_url)?;
        serialize_optional(&mut map, "external_id", &self.external_id)?;
        serialize_optional(&mut map, "metadata", &self.metadata)?;
        serialize_optional(&mut map, "custom_fields", &self.custom_fields)?;
        serialize_optional(
            &mut map,
            "abandoned_cart_recovery_enabled",
            &self.abandoned_cart_recovery_enabled,
        )?;
        serialize_optional(
            &mut map,
            "cancel_reason_email_enabled",
            &self.cancel_reason_email_enabled,
        )?;
        serialize_optional(&mut map, "features", &self.features)?;
        serialize_optional(&mut map, "usage_prices", &self.usage_prices)?;
        serialize_optional(&mut map, "status", &self.status)?;
        serialize_extra(&mut map, &self.extra, CREATE_PRODUCT_FIELDS)?;

        map.end()
    }
}

/// Request body for updating a customer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateCustomerRequest {
    pub name: Option<String>,
    pub email: Option<String>,
    pub metadata: Option<Option<BTreeMap<String, Value>>>,
    pub external_id: Option<Option<String>>,
    pub country: Option<String>,
    pub suppress_test_mode_emails: Option<bool>,
    pub extra: BTreeMap<String, Value>,
}

const UPDATE_CUSTOMER_FIELDS: &[&str] = &[
    "name",
    "email",
    "metadata",
    "external_id",
    "country",
    "suppress_test_mode_emails",
];

impl Serialize for UpdateCustomerRequest {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;

        serialize_optional(&mut map, "name", &self.name)?;
        serialize_optional(&mut map, "email", &self.email)?;
        serialize_optional(&mut map, "metadata", &self.metadata)?;
        serialize_optional(&mut map, "external_id", &self.external_id)?;
        serialize_optional(&mut map, "country", &self.country)?;
        serialize_optional(&mut map, "suppress_test_mode_emails", &self.suppress_test_mode_emails)?;
        serialize_extra(&mut map, &self.extra, UPDATE_CUSTOMER_FIELDS)?;

        map.end()
    }
}

fn serialize_optional<S: serde::ser::SerializeMap>(
    map: &mut S,
    key: &str,
    value: &Option<impl Serialize>,
) -> Result<(), S::Error> {
    match value {
        Some(value) => map.serialize_entry(key, value),
        None => Ok(()),
    }
}

fn serialize_extra<S: serde::ser::SerializeMap>(
    map: &mut S,
    extra: &BTreeMap<String, Value>,
    declared: &[&str],
) -> Result<(), S::Error> {
    for (key, value) in extra {
        if declared.contains(&key.as_str()) {
            continue;
        }
        map.serialize_entry(key, value)?;
    }

    Ok(())
}

/// Request query for listing products.
#[derive(Clone, Debug, PartialEq)]
pub struct ProductListRequest {
    pub page: u32,
    pub page_size: u32,
    pub status: Option<String>,
    pub external_id: Option<String>,
    pub extra: BTreeMap<String, Value>,
}

impl Default for ProductListRequest {
    fn default() -> Self {
        Self {
            page: 1,
            page_size: 20,
            status: None,
            external_id: None,
            extra: BTreeMap::new(),
        }
    }
}

/// Request query for listing customers.
#[derive(Clone, Debug, PartialEq)]
pub struct CustomerListRequest {
    pub page: u32,
    pub page_size: u32,
    pub email: Option<String>,
    pub extra: BTreeMap<String, Value>,
}

impl Default for CustomerListRequest {
    fn default() -> Self {
        Self {
            page: 1,
            page_size: 20,
            email: None,
            extra: BTreeMap::new(),
        }
    }
}

/// A Creem checkout response.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Checkout {
    pub id: String,
    pub mode: Mode,
    pub object: String,
    pub status: Option<String>,
    pub request_id: Option<String>,
    pub product: Option<Expandable<Product>>,
    pub units: Option<u32>,
    pub custom_price: Option<u64>,
    pub trial_period_days: Option<u32>,
    pub order: Option<Value>,
    pub subscription: Option<Expandable<Subscription>>,
    pub customer: Option<Expandable<Customer>>,
    pub custom_fields: Option<Vec<Value>>,
    pub checkout_url: Option<String>,
    pub success_url: Option<String>,
    pub license_keys: Option<Vec<Value>>,
    pub feature: Option<Value>,
    pub metadata: Option<BTreeMap<String, Value>>,
    pub discount: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Request body for creating a checkout.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CreateCheckoutRequest {
    pub product_id: Option<String>,
    pub units: Option<u32>,
    pub discount_code: Option<String>,
    pub customer: Option<CheckoutCustomer>,
    pub custom_fields: Option<Vec<Value>>,
    pub success_url: Option<String>,
    pub request_id: Option<String>,
    pub metadata: Option<BTreeMap<String, Value>>,
    pub extra: BTreeMap<String, Value>,
}

const CREATE_CHECKOUT_FIELDS: &[&str] = &[
    "product_id",
    "units",
    "discount_code",
    "customer",
    "custom_fields",
    "success_url",
    "request_id",
    "metadata",
];

impl Serialize for CreateCheckoutRequest {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;

        serialize_optional(&mut map, "product_id", &self.product_id)?;
        serialize_optional(&mut map, "units", &self.units)?;
        serialize_optional(&mut map, "discount_code", &self.discount_code)?;
        serialize_optional(&mut map, "customer", &self.customer)?;
        serialize_optional(&mut map, "custom_fields", &self.custom_fields)?;
        serialize_optional(&mut map, "success_url", &self.success_url)?;
        serialize_optional(&mut map, "request_id", &self.request_id)?;
        serialize_optional(&mut map, "metadata", &self.metadata)?;
        serialize_extra(&mut map, &self.extra, CREATE_CHECKOUT_FIELDS)?;

        map.end()
    }
}

/// The customer fields of a checkout request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CheckoutCustomer {
    pub id: Option<String>,
    pub email: Option<String>,
    pub name: Option<String>,
    pub extra: BTreeMap<String, Value>,
}

const CHECKOUT_CUSTOMER_FIELDS: &[&str] = &["id", "email", "name"];

impl Serialize for CheckoutCustomer {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;

        serialize_optional(&mut map, "id", &self.id)?;
        serialize_optional(&mut map, "email", &self.email)?;
        serialize_optional(&mut map, "name", &self.name)?;
        serialize_extra(&mut map, &self.extra, CHECKOUT_CUSTOMER_FIELDS)?;

        map.end()
    }
}

/// The status of a Creem subscription.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SubscriptionStatus {
    Active,
    Trialing,
    PastDue,
    Unpaid,
    Paused,
    ScheduledCancel,
    Canceled,
    Unknown(String),
}

impl Serialize for SubscriptionStatus {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let value = match self {
            Self::Active => "active",
            Self::Trialing => "trialing",
            Self::PastDue => "past_due",
            Self::Unpaid => "unpaid",
            Self::Paused => "paused",
            Self::ScheduledCancel => "scheduled_cancel",
            Self::Canceled => "canceled",
            Self::Unknown(value) => value.as_str(),
        };

        serializer.serialize_str(value)
    }
}

impl<'de> Deserialize<'de> for SubscriptionStatus {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;

        Ok(match value.as_str() {
            "active" => Self::Active,
            "trialing" => Self::Trialing,
            "past_due" => Self::PastDue,
            "unpaid" => Self::Unpaid,
            "paused" => Self::Paused,
            "scheduled_cancel" => Self::ScheduledCancel,
            "canceled" => Self::Canceled,
            _ => Self::Unknown(value),
        })
    }
}

/// How a subscription cancel behaves.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CancelMode {
    #[default]
    Scheduled,
    Immediate,
}

impl Serialize for CancelMode {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let value = match self {
            Self::Scheduled => "scheduled",
            Self::Immediate => "immediate",
        };

        serializer.serialize_str(value)
    }
}

impl<'de> Deserialize<'de> for CancelMode {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;

        match value.as_str() {
            "scheduled" => Ok(Self::Scheduled),
            "immediate" => Ok(Self::Immediate),
            _ => Err(serde::de::Error::custom(format!("unknown cancel mode: {value}"))),
        }
    }
}

/// How a subscription upgrade is billed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UpdateBehavior {
    #[default]
    ProrationChargeImmediately,
    ProrationCharge,
    ProrationNone,
}

impl Serialize for UpdateBehavior {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let value = match self {
            Self::ProrationChargeImmediately => "proration-charge-immediately",
            Self::ProrationCharge => "proration-charge",
            Self::ProrationNone => "proration-none",
        };

        serializer.serialize_str(value)
    }
}

impl<'de> Deserialize<'de> for UpdateBehavior {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = String::deserialize(deserializer)?;

        match value.as_str() {
            "proration-charge-immediately" => Ok(Self::ProrationChargeImmediately),
            "proration-charge" => Ok(Self::ProrationCharge),
            "proration-none" => Ok(Self::ProrationNone),
            _ => Err(serde::de::Error::custom(format!("unknown update behavior: {value}"))),
        }
    }
}

/// A Creem subscription item.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SubscriptionItem {
    pub id: String,
    pub mode: Mode,
    pub object: String,
    pub product_id: Option<String>,
    pub price_id: Option<String>,
    pub units: Option<u32>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// A Creem subscription response.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Subscription {
    pub id: String,
    pub mode: Mode,
    pub object: String,
    pub status: SubscriptionStatus,
    pub product: Option<Expandable<Product>>,
    pub customer: Option<Expandable<Customer>>,
    pub items: Option<Vec<SubscriptionItem>>,
    pub collection_method: Option<String>,
    pub last_transaction_id: Option<String>,
    pub last_transaction: Option<Value>,
    pub last_transaction_date: Option<String>,
    pub next_transaction_date: Option<String>,
    pub current_period_start_date: Option<String>,
    pub current_period_end_date: Option<String>,
    pub canceled_at: Option<String>,
    pub created_at: Option<String>,
    pub updated_at: Option<String>,
    pub discount: Option<Value>,
    pub metadata: Option<BTreeMap<String, Value>>,
    pub recovered: Option<bool>,
    pub next_charge: Option<Value>,
    #[serde(flatten)]
    pub extra: BTreeMap<String, Value>,
}

/// Request query for listing subscriptions.
#[derive(Clone, Debug, PartialEq)]
pub struct SubscriptionListRequest {
    pub page: u32,
    pub page_size: u32,
    pub extra: BTreeMap<String, Value>,
}

impl Default for SubscriptionListRequest {
    fn default() -> Self {
        Self {
            page: 1,
            page_size: 20,
            extra: BTreeMap::new(),
        }
    }
}

/// Request body for updating a subscription.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateSubscriptionRequest {
    pub items: Option<Vec<UpdateSubscriptionItem>>,
    pub update_behavior: Option<UpdateBehavior>,
    pub extra: BTreeMap<String, Value>,
}

const UPDATE_SUBSCRIPTION_FIELDS: &[&str] = &["items", "update_behavior"];

impl Serialize for UpdateSubscriptionRequest {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;

        serialize_optional(&mut map, "items", &self.items)?;
        serialize_optional(&mut map, "update_behavior", &self.update_behavior)?;
        serialize_extra(&mut map, &self.extra, UPDATE_SUBSCRIPTION_FIELDS)?;

        map.end()
    }
}

/// One item of an update subscription request.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct UpdateSubscriptionItem {
    pub id: String,
    pub product_id: Option<String>,
    pub product_external_id: Option<String>,
    pub price_id: Option<String>,
    pub units: Option<u32>,
    pub extra: BTreeMap<String, Value>,
}

const UPDATE_SUBSCRIPTION_ITEM_FIELDS: &[&str] = &["id", "product_id", "product_external_id", "price_id", "units"];

impl Serialize for UpdateSubscriptionItem {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;

        map.serialize_entry("id", &self.id)?;
        serialize_optional(&mut map, "product_id", &self.product_id)?;
        serialize_optional(&mut map, "product_external_id", &self.product_external_id)?;
        serialize_optional(&mut map, "price_id", &self.price_id)?;
        serialize_optional(&mut map, "units", &self.units)?;
        serialize_extra(&mut map, &self.extra, UPDATE_SUBSCRIPTION_ITEM_FIELDS)?;

        map.end()
    }
}

pub(crate) fn build_list_query(
    typed: &[(&str, Option<&str>)],
    extra: &BTreeMap<String, Value>,
    page: u32,
    page_size: u32,
) -> Vec<(String, String)> {
    let mut query = Vec::new();

    for (key, value) in typed {
        if let Some(value) = value
            && !value.trim().is_empty()
        {
            query.push(((*key).to_owned(), (*value).to_owned()));
        }
    }

    for (key, value) in extra {
        if key == "page_number" || key == "page_size" || typed.iter().any(|(name, _)| name == key) {
            continue;
        }
        if let Some(value) = query_value(value) {
            query.push((key.clone(), value));
        }
    }

    query.push(("page_number".to_owned(), page.to_string()));
    query.push(("page_size".to_owned(), page_size.to_string()));

    query
}

fn query_value(value: &Value) -> Option<String> {
    match value {
        Value::String(text) => {
            let trimmed = text.trim();
            (!trimmed.is_empty()).then(|| text.clone())
        }
        Value::Number(number) => Some(number.to_string()),
        Value::Bool(value) => Some(if *value { "true" } else { "false" }.to_owned()),
        _ => None,
    }
}
