//! Discount and tax policy through actual original-object capabilities.
use crate::support::{
    buyers::BuyerFactory,
    item_policies::{ItemDiscountFactory, ItemMaxTaxFactory, ItemMinTaxFactory, ItemTaxFactory},
    items::ItemFactory,
    native_fixtures::MaterializedUserFixture,
    users::UserFactory,
};
use jwallet::{
    models::WalletTarget,
    pricing::{DiscountService, TaxService},
    wallet::WalletService,
};

#[laravel::test(app = crate::support::create_app)]
async fn ordinary_models_have_no_discount_or_tax(_app: laravel::Application) {
    let user = UserFactory::create().await.unwrap();
    let item = ItemFactory::create("ordinary", 200, 3).await.unwrap();
    let discount = laravel::resolve::<DiscountService>().await.unwrap();
    let tax = laravel::resolve::<TaxService>().await.unwrap();
    assert_eq!(
        discount
            .get_discount(WalletTarget::Holder(&user), WalletTarget::Holder(&item))
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        tax.get_fee(WalletTarget::Holder(&item), 200).await.unwrap(),
        "0"
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn discount_requires_both_customer_and_original_product_capabilities(
    _app: laravel::Application,
) {
    let buyer = BuyerFactory::create_materialized(MaterializedUserFixture {
        id: 42,
        name: "Discount customer".into(),
        email: "customer42@example.test".into(),
        created_at: None,
        updated_at: None,
    })
    .await
    .unwrap();
    let ordinary_user = UserFactory::create().await.unwrap();
    let item = ItemDiscountFactory::create("personal discount", 200, 3)
        .await
        .unwrap();
    let discount = laravel::resolve::<DiscountService>().await.unwrap();
    assert_eq!(
        discount
            .get_discount(
                WalletTarget::Holder(&ordinary_user),
                WalletTarget::Holder(&item)
            )
            .await
            .unwrap(),
        0
    );
    assert_eq!(
        discount
            .get_discount(WalletTarget::Holder(&buyer), WalletTarget::Holder(&item))
            .await
            .unwrap(),
        42
    );
    let buyer_wallet = buyer.wallet().await.unwrap();
    assert_eq!(
        discount
            .get_discount(
                WalletTarget::Wallet(&buyer_wallet),
                WalletTarget::Holder(&item)
            )
            .await
            .unwrap(),
        42
    );
    let item_wallet = laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .wallet_for(&item)
        .await
        .unwrap();
    assert_eq!(
        discount
            .get_discount(
                WalletTarget::Holder(&buyer),
                WalletTarget::Wallet(&item_wallet)
            )
            .await
            .unwrap(),
        0
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn percentage_fee_preserves_exact_arithmetic_floor_and_wallet_scale(
    _app: laravel::Application,
) {
    let item = ItemTaxFactory::create("seven point five percent", 200, 3)
        .await
        .unwrap();
    let tax = laravel::resolve::<TaxService>().await.unwrap();
    assert_eq!(
        tax.get_fee(WalletTarget::Holder(&item), 199).await.unwrap(),
        "14"
    );
    assert_eq!(
        tax.get_fee(WalletTarget::Holder(&item), -199)
            .await
            .unwrap(),
        "-15"
    );
    assert_eq!(
        tax.get_fee(
            WalletTarget::Holder(&item),
            "100000000000000000000000000000000000000"
        )
        .await
        .unwrap(),
        "7500000000000000000000000000000000000"
    );
    let wallet = laravel::resolve::<WalletService>()
        .await
        .unwrap()
        .wallet_for(&item)
        .await
        .unwrap();
    wallet.set_decimal_places(0).unwrap();
    assert_eq!(
        tax.get_fee(WalletTarget::Holder(&item), -199)
            .await
            .unwrap(),
        "-14"
    );
    // A plain configured wallet is not the original ItemTax object.
    assert_eq!(
        tax.get_fee(WalletTarget::Wallet(&wallet), 199)
            .await
            .unwrap(),
        "0"
    );
}

#[laravel::test(app = crate::support::create_app)]
async fn minimum_and_maximum_fee_policies_bound_the_calculated_percentage(
    _app: laravel::Application,
) {
    let minimum = ItemMinTaxFactory::create("minimum fee", 200, 3)
        .await
        .unwrap();
    let maximum = ItemMaxTaxFactory::create("maximum fee", 200, 3)
        .await
        .unwrap();
    let tax = laravel::resolve::<TaxService>().await.unwrap();
    assert_eq!(
        tax.get_fee(WalletTarget::Holder(&minimum), 100)
            .await
            .unwrap(),
        "90"
    );
    assert_eq!(
        tax.get_fee(WalletTarget::Holder(&minimum), 4000)
            .await
            .unwrap(),
        "120"
    );
    assert_eq!(
        tax.get_fee(WalletTarget::Holder(&maximum), 100)
            .await
            .unwrap(),
        "3"
    );
    assert_eq!(
        tax.get_fee(WalletTarget::Holder(&maximum), 20000)
            .await
            .unwrap(),
        "300"
    );
}
