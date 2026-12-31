use app::http::codes;
use app::http::envelope::Failure;
use app::services::billing::BillingProvider;
use app::services::creem::CreemBilling;
use laravel::testing::prelude::*;
use laravel::time::ToSpan;

fn default_app() -> Application {
    app::configure().for_testing(env!("CARGO_MANIFEST_DIR")).create()
}

#[laravel::test(app = default_app)]
async fn a_stalled_creem_request_times_out_as_ebilling(_app: Application) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind a local listener");
    let port = listener.local_addr().expect("the local address").port();
    let billing = CreemBilling::with_endpoint(
        "creem_test_key",
        &format!("http://127.0.0.1:{port}"),
        1.seconds().into(),
    );

    let result = tokio::time::timeout(std::time::Duration::from_secs(3), billing.customer_portal("cust_123"))
        .await
        .expect("the request timeout fires before the outer three-second timeout");
    let error = result.expect_err("a stalled request fails");
    assert_eq!(error.status().as_u16(), 502);
    assert_eq!(
        error.downcast_ref::<Failure>().map(|failure| failure.0),
        Some(codes::E_BILLING)
    );
    assert!(!error.to_string().contains("creem_test_key"));

    drop(listener);
}
