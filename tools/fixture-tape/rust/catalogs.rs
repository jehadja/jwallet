// Reviewed PHP fixture catalogs; inputs only, never wallet outputs.
#[derive(Clone, Copy, Debug)]
pub struct ReviewedCatalog {
    pub relative_path: &'static str,
    pub sha256: &'static str,
    pub php_test_class: &'static str,
}
pub const REVIEWED_CATALOGS: &[ReviewedCatalog] = &[
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/product-suite/execution.json",
        sha256: "91b686d87879415f561d98718fb18f0649188ba250733db33775838332772c0e",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/cart-suite/execution.json",
        sha256: "ba7e4f6a770b541bab5b48e866089c7a9cb323eb95b46127ff3550e3908708c7",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\CartTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/stress-suite/execution.json",
        sha256: "310ca1b73cf5e2c448aa2cea638b324bcaded9a6b98457a58811240c1156f7e2",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\Issue1000StressTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/commerce/cart-receiving/execution.json",
        sha256: "5d9453e6838f72390fa9a4322c181b2404cc4e4936d8fe13600fe662b0fc8bb2",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/commerce/discount/execution.json",
        sha256: "d9c4dfe8ad6e24e182e7b8734be998f59325251d9b8d89f20923d26758b3fbd1",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/commerce/discount-tax/execution.json",
        sha256: "b078395ba77bcecf694a4cf990e8c6781c754dacbcde920244cb101f65a80265",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/commerce/gift/execution.json",
        sha256: "d31b7222de46de3a9398d801d47a157021dab26dd7936ab820f820ad0a5004f2",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\GiftTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/commerce/gift-discount/execution.json",
        sha256: "f906a7561825fedd63f8339cedad8e35ca80cfd8738c94fc6bc337e5dfcbd589",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\GiftDiscountTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/commerce/gift-discount-tax/execution.json",
        sha256: "e09aabe19a340a318074e84614dad025963e109727f4a1909dcb3adae0883598",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\GiftDiscountTaxTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/commerce/merchant-fee/execution.json",
        sha256: "6836096de0285a946bcb05175791209d50c029ffa58c3f2c816f9a733664f87a",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\MerchantFeeDeductibleTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/commerce/min-max-tax/execution.json",
        sha256: "507a4887b3c007354be955203259779793a560fb14d84177fa8debb2ccf15a1a",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\MinTaxTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/commerce/multi-wallet-gift/execution.json",
        sha256: "5ea206cdfa0de400c273120164cf8b5a8a43eb485880e14465d3fa257f73147b",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletGiftTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/commerce/tax/execution.json",
        sha256: "fb0e7d14fdf29fa854d50d7a0daa5f9b32ccf017f65706c74c14a6715990ed2f",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\TaxTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/tails/eager/execution.json",
        sha256: "2dee1e84b39ec5f06f3b4a1886f8750fffc9e069a2c7769d882419887d662abf",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\EagerLoadingTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/tails/events/execution.json",
        sha256: "51d90df0403721a6ee0d1eb7bceb04e2cde3cfc20f635a7ec7a9e7b8ce237138",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/tails/multi-wallet/execution.json",
        sha256: "d0be205668e578ad34547227795ab002e101510170ec63c806bbc194eb4263bb",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest",
    },
];

#[derive(Clone, Copy, Debug)]
pub struct ReviewedCase {
    pub case_id: &'static str,
    pub catalog: &'static ReviewedCatalog,
}
pub const REVIEWED_CASES: &[ReviewedCase] = &[
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_force_pay",
        catalog: &REVIEWED_CATALOGS[0],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_force_refund",
        catalog: &REVIEWED_CATALOGS[0],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_free_pay",
        catalog: &REVIEWED_CATALOGS[0],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_out_of_stock",
        catalog: &REVIEWED_CATALOGS[0],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay",
        catalog: &REVIEWED_CATALOGS[0],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay_custom_price",
        catalog: &REVIEWED_CATALOGS[0],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay_free",
        catalog: &REVIEWED_CATALOGS[0],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_pay_free_out_of_stock",
        catalog: &REVIEWED_CATALOGS[0],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_product_multi_wallet",
        catalog: &REVIEWED_CATALOGS[0],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ProductTest::test_refund",
        catalog: &REVIEWED_CATALOGS[0],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_bought_goods",
        catalog: &REVIEWED_CATALOGS[1],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_cart_clone",
        catalog: &REVIEWED_CATALOGS[1],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_cart_get_basket_dto_cart_empty",
        catalog: &REVIEWED_CATALOGS[1],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_cart_meta",
        catalog: &REVIEWED_CATALOGS[1],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_cart_meta_item_no_meta",
        catalog: &REVIEWED_CATALOGS[1],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_cart_quantity",
        catalog: &REVIEWED_CATALOGS[1],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_model_not_found_exception",
        catalog: &REVIEWED_CATALOGS[1],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_pay",
        catalog: &REVIEWED_CATALOGS[1],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartTest::test_withdrawal",
        catalog: &REVIEWED_CATALOGS[1],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\Issue1000StressTest::test_issue1000_on_multiple_wallets_and_products",
        catalog: &REVIEWED_CATALOGS[2],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_cart_meta",
        catalog: &REVIEWED_CATALOGS[3],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_issue1000_legacy_purchase_service_skips_when_wallet_transfers_exhausted",
        catalog: &REVIEWED_CATALOGS[3],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_issue1000_legacy_purchase_service_with_receiving_wallet",
        catalog: &REVIEWED_CATALOGS[3],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_issue1000_purchase_query_with_receiving_wallet",
        catalog: &REVIEWED_CATALOGS[3],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_pay",
        catalog: &REVIEWED_CATALOGS[3],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_purchase_query_fallback_to_transfers_when_ledger_missing",
        catalog: &REVIEWED_CATALOGS[3],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CartReceivingTest::test_refund_succeeds_when_purchase_ledger_record_missing",
        catalog: &REVIEWED_CATALOGS[3],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTest::test_force_pay",
        catalog: &REVIEWED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTest::test_force_refund",
        catalog: &REVIEWED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTest::test_free_pay",
        catalog: &REVIEWED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTest::test_item_transactions",
        catalog: &REVIEWED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTest::test_out_of_stock",
        catalog: &REVIEWED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTest::test_pay",
        catalog: &REVIEWED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTest::test_pay_free",
        catalog: &REVIEWED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTest::test_pay_free_out_of_stock",
        catalog: &REVIEWED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTest::test_refund",
        catalog: &REVIEWED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_force_pay",
        catalog: &REVIEWED_CATALOGS[5],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_force_refund",
        catalog: &REVIEWED_CATALOGS[5],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_free_pay",
        catalog: &REVIEWED_CATALOGS[5],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_out_of_stock",
        catalog: &REVIEWED_CATALOGS[5],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_pay",
        catalog: &REVIEWED_CATALOGS[5],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_pay_free_and_refund",
        catalog: &REVIEWED_CATALOGS[5],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_pay_free_out_of_stock",
        catalog: &REVIEWED_CATALOGS[5],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\DiscountTaxTest::test_refund_personal_discount_and_tax",
        catalog: &REVIEWED_CATALOGS[5],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\GiftTest::test_gift",
        catalog: &REVIEWED_CATALOGS[6],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\GiftTest::test_gift_fallback_to_transfers_when_ledger_missing",
        catalog: &REVIEWED_CATALOGS[6],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\GiftTest::test_refund",
        catalog: &REVIEWED_CATALOGS[6],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\GiftDiscountTest::test_gift",
        catalog: &REVIEWED_CATALOGS[7],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\GiftDiscountTest::test_refund",
        catalog: &REVIEWED_CATALOGS[7],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\GiftDiscountTaxTest::test_gift",
        catalog: &REVIEWED_CATALOGS[8],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\GiftDiscountTaxTest::test_refund",
        catalog: &REVIEWED_CATALOGS[8],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MerchantFeeDeductibleTest::test_gift",
        catalog: &REVIEWED_CATALOGS[9],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MerchantFeeDeductibleTest::test_gift_fail",
        catalog: &REVIEWED_CATALOGS[9],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MerchantFeeDeductibleTest::test_pay",
        catalog: &REVIEWED_CATALOGS[9],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MerchantFeeDeductibleTest::test_pay_multi_wallet",
        catalog: &REVIEWED_CATALOGS[9],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MerchantFeeDeductibleTest::test_pay_with_exact_amount",
        catalog: &REVIEWED_CATALOGS[9],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MerchantFeeDeductibleTest::test_transfer",
        catalog: &REVIEWED_CATALOGS[9],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MinTaxTest::test_pay_maximal_tax",
        catalog: &REVIEWED_CATALOGS[10],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MinTaxTest::test_pay_minimal_tax",
        catalog: &REVIEWED_CATALOGS[10],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletGiftTest::test_gift_wallet_to_user",
        catalog: &REVIEWED_CATALOGS[11],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\TaxTest::test_gift",
        catalog: &REVIEWED_CATALOGS[12],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\TaxTest::test_gift_fail",
        catalog: &REVIEWED_CATALOGS[12],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\TaxTest::test_pay",
        catalog: &REVIEWED_CATALOGS[12],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\EagerLoadingTest::test_eager_loader_pay",
        catalog: &REVIEWED_CATALOGS[13],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\EagerLoadingTest::test_multi_wallets",
        catalog: &REVIEWED_CATALOGS[13],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\EagerLoadingTest::test_transfer_transactions",
        catalog: &REVIEWED_CATALOGS[13],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\EagerLoadingTest::test_uuid_duplicate",
        catalog: &REVIEWED_CATALOGS[13],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_balance_not_changed",
        catalog: &REVIEWED_CATALOGS[14],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_balance_updated_throw_date_listener",
        catalog: &REVIEWED_CATALOGS[14],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_balance_updated_throw_id_listener",
        catalog: &REVIEWED_CATALOGS[14],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_balance_updated_throw_uuid_listener",
        catalog: &REVIEWED_CATALOGS[14],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_multi_wallet_created_throw_listener",
        catalog: &REVIEWED_CATALOGS[14],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_transaction_created_multi_listener",
        catalog: &REVIEWED_CATALOGS[14],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_transaction_created_throw_listener",
        catalog: &REVIEWED_CATALOGS[14],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\EventTest::test_wallet_created_throw_listener",
        catalog: &REVIEWED_CATALOGS[14],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_balance_is_empty",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_confirmed",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_create_default",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_decimal_places",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_deposit",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_deposit_float",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_get_wallet",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_get_wallet_optimize",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_get_wallet_or_fail_error",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_get_wallet_or_fail_success",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_invalid_deposit",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_invalid_withdraw",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_multi_wallet_transaction_state",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_only_created_wallets",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_pay",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_pay_item_multi_price",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_pay_item_multi_price_price_not_set_exception",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_transfer",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_transfer_wallet_not_exists",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_transfer_yourself",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_user_cashier",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_wallet_transactions",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_wallet_unique",
        catalog: &REVIEWED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\MultiWalletTest::test_withdraw",
        catalog: &REVIEWED_CATALOGS[15],
    },
];

// Historical additional capture group; keep it distinct from the original 99.
// Its native input capability is approved; primary guard migration is separate.
#[allow(dead_code)]
pub const CAPTURED_CATALOGS: &[ReviewedCatalog] = &[
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/api-transaction/execution.json",
        sha256: "f4afec35d7c5e4cd7f0bb6298fed4d29c065106d28e12d1a81a85e5f9e48ca8c",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Api\\TransactionHandlerTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/api-transfer/execution.json",
        sha256: "637e006293c037776245347130907f8abe974db2924df3c756615712ee52e052",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Api\\TransferHandlerTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/balance/execution.json",
        sha256: "d759ea99e98af1cb90787ef4cd27751242f343c9cc2a8cb3d3e22689588f292d",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/block/execution.json",
        sha256: "4881e1ba5a72e996d2f6b04f835f0c4c21b57bb594f8639a1992a97884d27f56",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\BlockTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/confirm/execution.json",
        sha256: "01e5ffa5bcbe3495aa3452debc229ef512742b979462a5ee1061cfdc190ced94",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/credit/execution.json",
        sha256: "088e7172b8f103b9ad5a138aa136e09d0101739c28049fa503c062ab6cb6d315",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\CreditWalletTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/exchange/execution.json",
        sha256: "8b1b29456d0706b80cb78abc8dda2633fe604802383d744f9860f592a7a91296",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\ExchangeTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/extra/execution.json",
        sha256: "049e1b38d140132eb6780cc0bbfbec05ae7dd7916a08e298c77f390c98879146",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/model-table/execution.json",
        sha256: "9df293abe0a7d145b52a8f8f452edb81ea49af9136e411e59c5ae79315dfb5df",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/silently-discarding/execution.json",
        sha256: "bb55bfd5d0da159bd2af3c472ecc362dff96872b54dccfe901aa1ad1f48cefc4",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\SilentlyDiscardingTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/soft-deletes/execution.json",
        sha256: "11c5dffe3ab3bf2ab7635d0a5ee5a8d47f85a05bf12fb35cd066696d7d22e2ad",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\SoftDeletesTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/state-context/execution.json",
        sha256: "3eddc6a3dd1f1062b0d5a28e4f6c3574f7b00a0554b6581d3b9c4bdb4ec12a9c",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/state/execution.json",
        sha256: "7d26ff7f22f68ebceb913a281ac69ffd02103dece10cd9bac602328bf16c0b1b",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\StateTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/transaction-float/execution.json",
        sha256: "9db5d0028483059e6a5239b2a68f5baaa75f0472907070f33cafed93de93e141",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\TransactionAmountFloatAccessorTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/transaction-filters/execution.json",
        sha256: "f7ca1dc55c818aa8bb24f8e0ef98866af01246d78f11ecd9da90d1554f57847e",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\TransactionsFilterTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/wallet-extension/execution.json",
        sha256: "c55c05a3d119461669d51e1fd2133ff65bdcc535ee1cf8d23530ce7368e24cf7",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletExtensionTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/wallet-float/execution.json",
        sha256: "00d429c7e8cfc6177fc89786ae03c7dcc556d2d3f3c6c8f312be5a07d04fe782",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/wallet/execution.json",
        sha256: "b3ecda64253e7bf4a526accf57f8fdd19fc04f303a61c9fbb9e4aadfea2f2cfe",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/expanded-wallet/execution.json",
        sha256: "0b77353c1231638f3da8f5930ae483bd849c4d79ec130dd5b52c196799d2a5dd",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Expand\\WalletTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/atomic/execution.json",
        sha256: "183f72f30b84ba6d942deaa8c1a0d2a2af91a3132b8403e6152255f12c0117a1",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Service\\AtomicServiceTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/bookkeeper/execution.json",
        sha256: "9d4d366dfd480df70004869a01710782afb809f1107ed81ea5442e6e9f2d37a3",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Service\\BookkeeperTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/wallet-projection/execution.json",
        sha256: "1fa4552e6f4ce942f8b471403e7464d48a5a8d8294b47231da93ccf1a75249c1",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Service\\WalletRepositoryProjectionTest",
    },
    ReviewedCatalog {
        relative_path: "tools/fixture-tape/portable/remaining-hosts/wallet-service/execution.json",
        sha256: "486f6e9517ba28ee2bbc1bcf17a797709d3425e849111452be81dd12fcc7f882",
        php_test_class: "Bavix\\Wallet\\Test\\Units\\Service\\WalletTest",
    },
];
#[allow(dead_code)]
pub const CAPTURED_CASES: &[ReviewedCase] = &[
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Api\\TransactionHandlerTest::test_wallet_not_exists",
        catalog: &CAPTURED_CATALOGS[0],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Api\\TransferHandlerTest::test_wallet_not_exists",
        catalog: &CAPTURED_CATALOGS[1],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_balance_wallet_not_exists",
        catalog: &CAPTURED_CATALOGS[2],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_can_withdraw",
        catalog: &CAPTURED_CATALOGS[2],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_check_type",
        catalog: &CAPTURED_CATALOGS[2],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_decimal_places",
        catalog: &CAPTURED_CATALOGS[2],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_deposit_wallet_exists",
        catalog: &CAPTURED_CATALOGS[2],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_equal_wallet",
        catalog: &CAPTURED_CATALOGS[2],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_get_balance",
        catalog: &CAPTURED_CATALOGS[2],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_meta_modify",
        catalog: &CAPTURED_CATALOGS[2],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_set_name_attribute",
        catalog: &CAPTURED_CATALOGS[2],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_simple",
        catalog: &CAPTURED_CATALOGS[2],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_throw_update",
        catalog: &CAPTURED_CATALOGS[2],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\BalanceTest::test_withdraw_wallet_exists",
        catalog: &CAPTURED_CATALOGS[2],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\BlockTest::test_block_transfer",
        catalog: &CAPTURED_CATALOGS[3],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_confirm_without_wallet",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_confirmed_invalid",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_force",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_force_confirmed_invalid",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_force_wallet_owner_invalid",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_safe",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_safe_confirmed_invalid",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_safe_reset_confirm",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_safe_unconfirmed",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_safe_unconfirmed_wallet_owner_invalid",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_simple",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_transaction_reset_confirm_success",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_transaction_reset_confirm_wallet_owner_invalid",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_unconfirmed",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_unconfirmed_invalid",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_user_confirm",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_user_confirm_by_wallet",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_wallet_owner_invalid",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ConfirmTest::test_withdraw",
        catalog: &CAPTURED_CATALOGS[4],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CreditWalletTest::test_credit_limit",
        catalog: &CAPTURED_CATALOGS[5],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CreditWalletTest::test_credit_limit_balance_zero",
        catalog: &CAPTURED_CATALOGS[5],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\CreditWalletTest::test_frozen_balance",
        catalog: &CAPTURED_CATALOGS[5],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ExchangeTest::test_exchange",
        catalog: &CAPTURED_CATALOGS[6],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ExchangeTest::test_exchange_class",
        catalog: &CAPTURED_CATALOGS[6],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ExchangeTest::test_exchange_usd_to_btc",
        catalog: &CAPTURED_CATALOGS[6],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ExchangeTest::test_rate",
        catalog: &CAPTURED_CATALOGS[6],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ExchangeTest::test_safe",
        catalog: &CAPTURED_CATALOGS[6],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ExchangeTest::test_simple",
        catalog: &CAPTURED_CATALOGS[6],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_extra_exchange_deposit",
        catalog: &CAPTURED_CATALOGS[7],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_extra_exchange_uuid_fixed",
        catalog: &CAPTURED_CATALOGS[7],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_extra_exchange_withdraw",
        catalog: &CAPTURED_CATALOGS[7],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_extra_transfer_deposit",
        catalog: &CAPTURED_CATALOGS[7],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_extra_transfer_uuid_fixed",
        catalog: &CAPTURED_CATALOGS[7],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_extra_transfer_withdraw",
        catalog: &CAPTURED_CATALOGS[7],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ExtraTest::test_pending_balances",
        catalog: &CAPTURED_CATALOGS[7],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_purchase_model_casts_and_relations",
        catalog: &CAPTURED_CATALOGS[8],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_purchase_table_name",
        catalog: &CAPTURED_CATALOGS[8],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_regular_transfer_does_not_write_purchase_ledger",
        catalog: &CAPTURED_CATALOGS[8],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_transaction_table_name",
        catalog: &CAPTURED_CATALOGS[8],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_transfer_table_name",
        catalog: &CAPTURED_CATALOGS[8],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\ModelTableTest::test_wallet_table_name",
        catalog: &CAPTURED_CATALOGS[8],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\SilentlyDiscardingTest::test_deposit_silently_discarding",
        catalog: &CAPTURED_CATALOGS[9],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\SilentlyDiscardingTest::test_multi_wallet_silently_discarding",
        catalog: &CAPTURED_CATALOGS[9],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\SilentlyDiscardingTest::test_transfer_silently_discarding",
        catalog: &CAPTURED_CATALOGS[9],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\SoftDeletesTest::test_default_wallet_force_delete",
        catalog: &CAPTURED_CATALOGS[10],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\SoftDeletesTest::test_default_wallet_soft_delete",
        catalog: &CAPTURED_CATALOGS[10],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\SoftDeletesTest::test_transaction_delete",
        catalog: &CAPTURED_CATALOGS[10],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\SoftDeletesTest::test_transaction_delete_if_not_confirmed",
        catalog: &CAPTURED_CATALOGS[10],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\SoftDeletesTest::test_transfer_delete",
        catalog: &CAPTURED_CATALOGS[10],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\SoftDeletesTest::test_transfer_delete_if_not_confirmed",
        catalog: &CAPTURED_CATALOGS[10],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_basic_state_tracking",
        catalog: &CAPTURED_CATALOGS[11],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_custom_fields_supported",
        catalog: &CAPTURED_CATALOGS[11],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_empty_state_throws_on_missing_uuid",
        catalog: &CAPTURED_CATALOGS[11],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_multiple_rollbacks_chain",
        catalog: &CAPTURED_CATALOGS[11],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_no_state_leakage_between_separate_wallets",
        catalog: &CAPTURED_CATALOGS[11],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_reset_clears_all_state",
        catalog: &CAPTURED_CATALOGS[11],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_rollback_clears_state",
        catalog: &CAPTURED_CATALOGS[11],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_snapshot_preserves_original_state",
        catalog: &CAPTURED_CATALOGS[11],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\StateContextTest::test_state_tracking_sequence",
        catalog: &CAPTURED_CATALOGS[11],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\StateTest::test_force_update",
        catalog: &CAPTURED_CATALOGS[12],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\StateTest::test_refresh_in_transaction",
        catalog: &CAPTURED_CATALOGS[12],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\StateTest::test_transaction_rollback",
        catalog: &CAPTURED_CATALOGS[12],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\TransactionAmountFloatAccessorTest::test_transaction_amount_float_accessor",
        catalog: &CAPTURED_CATALOGS[13],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\TransactionsFilterTest::test_meta_account",
        catalog: &CAPTURED_CATALOGS[14],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\TransactionsFilterTest::test_pagination",
        catalog: &CAPTURED_CATALOGS[14],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\TransactionsFilterTest::test_pagination2",
        catalog: &CAPTURED_CATALOGS[14],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\TransactionsFilterTest::test_transfer_meta",
        catalog: &CAPTURED_CATALOGS[14],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletExtensionTest::test_custom_attribute",
        catalog: &CAPTURED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletExtensionTest::test_no_custom_attribute",
        catalog: &CAPTURED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletExtensionTest::test_transaction_money_attribute",
        catalog: &CAPTURED_CATALOGS[15],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_balance_is_empty",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_big_float",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_bitcoin",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_bitcoin2",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_confirmed",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_deposit",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_ether",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_invalid_deposit",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_invalid_withdraw",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_mantissa",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_math_rounding",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_transfer",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_transfer_yourself",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_update_transaction",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletFloatTest::test_withdraw",
        catalog: &CAPTURED_CATALOGS[16],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_balance_change_not_persisted",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_balance_int_once_the_pending_state_is_cleared",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_balance_is_empty",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_balance_is_empty_withdraw",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_confirmed",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_crash",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_default_wallet_customize",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_deposit",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_find_user_by_exists_wallet",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_get_dynamic_default_slug",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_insufficient_funds_withdraw",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_invalid_deposit",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_invalid_withdraw",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_recalculate",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_stored_balance_after_the_same_steps",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_transfer",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_transfer_wallet_not_exists",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_transfer_yourself",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Domain\\WalletTest::test_withdraw",
        catalog: &CAPTURED_CATALOGS[17],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Expand\\WalletTest::test_add_method",
        catalog: &CAPTURED_CATALOGS[18],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Service\\AtomicServiceTest::test_block",
        catalog: &CAPTURED_CATALOGS[19],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Service\\AtomicServiceTest::test_block_iter3",
        catalog: &CAPTURED_CATALOGS[19],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Service\\AtomicServiceTest::test_rollback",
        catalog: &CAPTURED_CATALOGS[19],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Service\\BookkeeperTest::test_amount",
        catalog: &CAPTURED_CATALOGS[20],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Service\\BookkeeperTest::test_increase",
        catalog: &CAPTURED_CATALOGS[20],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Service\\BookkeeperTest::test_multi_increase",
        catalog: &CAPTURED_CATALOGS[20],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Service\\BookkeeperTest::test_sync",
        catalog: &CAPTURED_CATALOGS[20],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Service\\WalletRepositoryProjectionTest::test_update_balances_projects_extra_columns_for_batch",
        catalog: &CAPTURED_CATALOGS[21],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Service\\WalletTest::test_create_wallet_with_uuid",
        catalog: &CAPTURED_CATALOGS[22],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Service\\WalletTest::test_find_by",
        catalog: &CAPTURED_CATALOGS[22],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Service\\WalletTest::test_get_by_id",
        catalog: &CAPTURED_CATALOGS[22],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Service\\WalletTest::test_get_by_slug",
        catalog: &CAPTURED_CATALOGS[22],
    },
    ReviewedCase {
        case_id: "Bavix\\Wallet\\Test\\Units\\Service\\WalletTest::test_get_by_uuid",
        catalog: &CAPTURED_CATALOGS[22],
    },
];

/// Explicitly approved native input groups; this does not imply wallet equality.
pub fn adopted_cases() -> impl Iterator<Item = &'static ReviewedCase> {
    REVIEWED_CASES.iter().chain(CAPTURED_CASES)
}
