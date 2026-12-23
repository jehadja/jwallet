use laravel::testing::prelude::*;

#[laravel::test(app = app::create)]
async fn the_site_identifies_the_testing_port_and_upstream(app: Application) {
    app.get("/")
        .await
        .assert_ok()
        .assert_see("Jwallet")
        .assert_see("0.0.1")
        .assert_see("Testing")
        .assert_see("bavix/laravel-wallet")
        .assert_see("Transaction State Projection")
        .assert_see("Merchant Fee Deductible")
        .assert_dont_see("Donate")
        .assert_dont_see("opencollective.com");
}

#[laravel::test(app = app::create)]
async fn each_wallet_run_starts_empty_and_reconciles_to_sql(app: Application) {
    for _ in 0..2 {
        app.post("/api/examples/wallet/10")
            .await
            .assert_ok()
            .assert_json_path("steps.0.balance", "0")
            .assert_json_path("steps.1.balance", "10")
            .assert_json_path("steps.2.balance", "9")
            .assert_json_path("steps.3.balance", "-191")
            .assert_json_path("stored", "-191")
            .assert_json_path("entries", 3);
    }
}

#[laravel::test(app = app::create)]
async fn decimal_and_large_integer_amounts_are_exact(app: Application) {
    app.post("/api/examples/decimal/100")
        .await
        .assert_ok()
        .assert_json_path("stored", "237")
        .assert_json_path("formatted", "2.37");
    app.post("/api/examples/transfer/100000000000000000000001")
        .await
        .assert_ok()
        .assert_json_path("stored", "99999999999999999999961")
        .assert_json_path("recipient", "40")
        .assert_json_path("entries", 3);
}

#[laravel::test(app = app::create)]
async fn a_declined_withdrawal_has_no_second_ledger_entry(app: Application) {
    app.post("/api/examples/decline/100")
        .await
        .assert_ok()
        .assert_json_path("steps.2.action", "Insufficient funds")
        .assert_json_path("stored", "100")
        .assert_json_path("entries", 1);
}

#[laravel::test(app = app::create)]
async fn purchase_then_refund_reverses_the_payment(app: Application) {
    app.post("/api/examples/purchase/100")
        .await
        .assert_ok()
        .assert_json_path("steps.2.balance", "0")
        .assert_json_path("stored", "100")
        .assert_json_path("recipient", "0")
        .assert_json_path("entries", 5);
}

#[laravel::test(app = app::create)]
async fn only_bounded_positive_integer_examples_can_run(app: Application) {
    for path in [
        "wallet/0",
        "wallet/-1",
        "decimal/1.01",
        "wallet/1e20",
        "wallet/0123",
        "transfer/39",
        "purchase/99",
        "decline/101",
        "wallet/1234567890123456789012345678901234567",
    ] {
        app.post(format!("/api/examples/{path}"))
            .await
            .assert_unprocessable();
    }
    app.post("/api/examples/other/100").await.assert_not_found();
}

#[test]
fn every_guide_topic_has_a_unique_route_and_a_source_file() {
    use std::{collections::HashSet, path::Path};
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let html = include_str!("../resources/guide.html");
    let mut ids = HashSet::new();
    let mut groups = HashSet::new();
    for article in html.lines().filter(|line| line.starts_with("<article ")) {
        let attr = |name: &str| {
            article
                .split_once(&format!("{name}=\""))
                .unwrap()
                .1
                .split('"')
                .next()
                .unwrap()
        };
        let topic = attr("data-topic");
        let expected = if topic == "introduction/index" {
            "guide".to_owned()
        } else {
            format!("guide/{topic}")
        };
        assert_eq!(attr("id"), expected);
        assert!(ids.insert(expected));
        groups.insert(attr("data-group"));
        assert!(root.join(attr("data-source")).is_file(), "{topic}");
    }
    assert_eq!(ids.len(), 42);
    assert_eq!(groups.len(), 11);
    for link in html.split("href=\"#").skip(1) {
        let id = link.split('"').next().unwrap();
        assert!(
            ids.contains(id) || matches!(id, "benchmarks" | "playground"),
            "{id}"
        );
    }
}
