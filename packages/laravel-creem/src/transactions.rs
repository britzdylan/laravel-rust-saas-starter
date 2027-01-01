//! Transaction requests against the Creem API.

use crate::types::{Page, Transaction, TransactionListRequest, build_list_query};
use crate::{CreemClient, CreemError};

/// Transaction operations for a configured Creem client.
#[derive(Clone, Copy)]
pub struct TransactionService<'a> {
    client: &'a CreemClient,
}

impl<'a> TransactionService<'a> {
    pub(crate) fn new(client: &'a CreemClient) -> Self {
        Self { client }
    }

    pub async fn find(&self, transaction_id: &str) -> Result<Transaction, CreemError> {
        self.client
            .get("transactions", &[], &[("transaction_id", transaction_id)])
            .await
    }

    pub async fn list(&self, request: TransactionListRequest) -> Result<Page<Transaction>, CreemError> {
        self.search(&[], request).await
    }

    pub async fn by_customer(
        &self,
        customer_id: &str,
        request: TransactionListRequest,
    ) -> Result<Page<Transaction>, CreemError> {
        self.search(&[("customer_id", Some(customer_id))], request).await
    }

    pub async fn by_order(
        &self,
        order_id: &str,
        request: TransactionListRequest,
    ) -> Result<Page<Transaction>, CreemError> {
        self.search(&[("order_id", Some(order_id))], request).await
    }

    pub async fn by_product(
        &self,
        product_id: &str,
        request: TransactionListRequest,
    ) -> Result<Page<Transaction>, CreemError> {
        self.search(&[("product_id", Some(product_id))], request).await
    }

    async fn search(
        &self,
        typed: &[(&str, Option<&str>)],
        request: TransactionListRequest,
    ) -> Result<Page<Transaction>, CreemError> {
        let query = build_list_query(typed, &request.extra, request.page, request.page_size);
        let query = query
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect::<Vec<_>>();

        self.client.get("transactions/search", &[], &query).await
    }
}
