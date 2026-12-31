//! Product requests against the Creem API.

use crate::types::{CreateProductRequest, Page, Product, ProductListRequest, build_list_query};
use crate::{CreemClient, CreemError};

/// Product operations for a configured Creem client.
#[derive(Clone, Copy)]
pub struct ProductService<'a> {
    client: &'a CreemClient,
}

impl<'a> ProductService<'a> {
    pub(crate) fn new(client: &'a CreemClient) -> Self {
        Self { client }
    }

    pub async fn create(&self, request: CreateProductRequest) -> Result<Product, CreemError> {
        self.client.post("products", &[], request).await
    }

    pub async fn find(&self, product_id: &str) -> Result<Product, CreemError> {
        self.client.get("products", &[], &[("product_id", product_id)]).await
    }

    pub async fn list(&self, request: ProductListRequest) -> Result<Page<Product>, CreemError> {
        let query = build_list_query(
            &[
                ("status", request.status.as_deref()),
                ("external_id", request.external_id.as_deref()),
            ],
            &request.extra,
            request.page,
            request.page_size,
        );
        let query = query
            .iter()
            .map(|(key, value)| (key.as_str(), value.as_str()))
            .collect::<Vec<_>>();

        self.client.get("products/search", &[], &query).await
    }
}
