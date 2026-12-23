// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Expand/WalletTest.php.

use crate::support::models::{MyWallet, MyWalletFactory};
use jwallet::records::ConfiguredRecordFactories;
use std::sync::Arc;

#[laravel::test(app = crate::support::create_app)]
async fn test_add_method(_app: laravel::Application) {
    let fixtures = crate::support::fixture_inputs::begin_case(
        "Bavix\\Wallet\\Test\\Units\\Expand\\WalletTest::test_add_method",
    )
    .await
    .unwrap();
    // Source runtime wallet.model config changes future relation objects only.
    laravel::resolve::<ConfiguredRecordFactories>()
        .await
        .unwrap()
        .set_wallet_factory(Arc::new(MyWalletFactory));
    let buyer = fixtures.buyer().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    let actual = wallet
        .record::<MyWallet>()
        .expect("actual returned configured MyWallet record");
    assert_eq!(actual.hello_world(), "hello world");
    fixtures.finish().unwrap();
}
