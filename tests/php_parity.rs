//! Source-derived PHP parity cases; discovery is separate from behavioral proof.

#[path = "support/mod.rs"]
mod support;
#[path = "php_parity/units/mod.rs"]
mod units;

#[path = "php_parity/error_identity_checks.rs"]
mod error_identity_checks;

#[path = "php_parity/database_policy_checks.rs"]
mod database_policy_checks;
#[path = "php_parity/database_value_checks.rs"]
mod database_value_checks;

#[path = "php_parity/units/service/formatter_int_value_checks.rs"]
mod formatter_int_value_checks;

#[path = "php_parity/units/service/formatter_float_value_checks.rs"]
mod formatter_float_value_checks;

#[path = "php_parity/purchase_table_checks.rs"]
mod purchase_table_checks;

#[path = "php_parity/units/service/math_pow_ten_checks.rs"]
mod math_pow_ten_checks;

#[path = "php_parity/units/service/math_negative_checks.rs"]
mod math_negative_checks;

#[path = "php_parity/wallet_configure_migration_checks.rs"]
mod wallet_configure_migration_checks;

#[path = "php_parity/cart_empty_checks.rs"]
mod cart_empty_checks;

#[path = "php_parity/basket_primitive_checks.rs"]
mod basket_primitive_checks;

#[path = "php_parity/basket_behavior_checks.rs"]
mod basket_behavior_checks;

#[path = "php_parity/storage_behavior_checks.rs"]
mod storage_behavior_checks;

#[path = "php_parity/wallet_core_checks.rs"]
mod wallet_core_checks;

#[path = "php_parity/lock_behavior_checks.rs"]
mod lock_behavior_checks;

#[path = "php_parity/bookkeeper_checks.rs"]
mod bookkeeper_checks;

#[path = "php_parity/basket_observation_feasibility_checks.rs"]
mod basket_observation_feasibility_checks;

#[path = "php_parity/model_object_boundary_controls.rs"]
mod model_object_boundary_controls;

#[path = "php_parity/transfer_core_checks.rs"]
mod transfer_core_checks;

#[path = "php_parity/transaction_lifecycle_checks.rs"]
mod transaction_lifecycle_checks;

#[path = "php_parity/confirmation_core_checks.rs"]
mod confirmation_core_checks;

#[path = "php_parity/pricing_behavior_checks.rs"]
mod pricing_behavior_checks;

#[path = "php_parity/wallet_query_behavior_checks.rs"]
mod wallet_query_behavior_checks;

#[path = "php_parity/named_wallet_checks.rs"]
mod named_wallet_checks;

#[path = "php_parity/transaction_model_checks.rs"]
mod transaction_model_checks;

#[path = "php_parity/transaction_filter_checks.rs"]
mod transaction_filter_checks;

#[path = "php_parity/wallet_repository_checks.rs"]
mod wallet_repository_checks;

#[path = "php_parity/fractional_pending_checks.rs"]
mod fractional_pending_checks;

#[path = "php_parity/commerce_core_checks.rs"]
mod commerce_core_checks;

#[path = "php_parity/purchase_behavior_checks.rs"]
mod purchase_behavior_checks;

#[path = "php_parity/events_behavior_checks.rs"]
mod events_behavior_checks;

#[path = "php_parity/model_lifecycle_checks.rs"]
mod model_lifecycle_checks;

#[path = "php_parity/api_behavior_checks.rs"]
mod api_behavior_checks;

#[path = "php_parity/transformer_behavior_checks.rs"]
mod transformer_behavior_checks;

#[path = "php_parity/balance_state_checks.rs"]
mod balance_state_checks;
#[path = "php_parity/balance_state_override_checks.rs"]
mod balance_state_override_checks;

#[path = "php_parity/transfer_repository_integration_checks.rs"]
mod transfer_repository_integration_checks;

#[path = "php_parity/record_route_checks.rs"]
mod record_route_checks;

#[path = "php_parity/regulator_commit_checks.rs"]
mod regulator_commit_checks;

#[path = "php_parity/cache_configuration_checks.rs"]
mod cache_configuration_checks;

#[path = "php_parity/native_commit_checks.rs"]
mod native_commit_checks;

#[path = "php_parity/model_resolver_checks.rs"]
mod model_resolver_checks;

#[path = "php_parity/native_commit_connection_checks.rs"]
mod native_commit_connection_checks;

#[path = "php_parity/migration_registration_checks.rs"]
mod migration_registration_checks;

#[path = "php_parity/purchase_sync_checks.rs"]
mod purchase_sync_checks;

#[path = "php_parity/transfer_transformer_checks.rs"]
mod transfer_transformer_checks;

#[path = "php_parity/translation_checks.rs"]
mod translation_checks;

#[path = "php_parity/database_failure_checks.rs"]
mod database_failure_checks;

#[path = "php_parity/refund_balance_order_checks.rs"]
mod refund_balance_order_checks;

#[path = "php_parity/configured_model_diagnostic_checks.rs"]
mod configured_model_diagnostic_checks;

#[path = "php_parity/pricing_policy_checks.rs"]
mod pricing_policy_checks;

#[path = "php_parity/metadata_json_checks.rs"]
mod metadata_json_checks;

#[path = "php_parity/transfer_serialization_checks.rs"]
mod transfer_serialization_checks;

#[path = "php_parity/event_assembler_checks.rs"]
mod event_assembler_checks;

#[path = "php_parity/json_metadata_encode_checks.rs"]
mod json_metadata_encode_checks;

#[path = "php_parity/event_cache_write_checks.rs"]
mod event_cache_write_checks;

#[path = "php_parity/repository_port_checks.rs"]
mod repository_port_checks;

#[path = "php_parity/repository_custom_json_checks.rs"]
mod repository_custom_json_checks;

#[path = "php_parity/cast_model_checks.rs"]
mod cast_model_checks;

#[path = "php_parity/wallet_model_repository_checks.rs"]
mod wallet_model_repository_checks;

#[path = "php_parity/preparation_policy_checks.rs"]
mod preparation_policy_checks;

#[path = "php_parity/identifier_timestamp_checks.rs"]
mod identifier_timestamp_checks;

#[path = "php_parity/checkout_policy_checks.rs"]
mod checkout_policy_checks;

#[path = "php_parity/zero_lock_service_checks.rs"]
mod zero_lock_service_checks;

#[path = "php_parity/loaded_null_wallet_checks.rs"]
mod loaded_null_wallet_checks;

#[path = "php_parity/fractional_cast_checks.rs"]
mod fractional_cast_checks;

#[path = "php_parity/batch_apply_policy_checks.rs"]
mod batch_apply_policy_checks;

#[path = "php_parity/balance_cast_checks.rs"]
mod balance_cast_checks;

#[path = "php_parity/wallet_creating_defaults_checks.rs"]
mod wallet_creating_defaults_checks;

#[path = "php_parity/wallet_preflight_checks.rs"]
mod wallet_preflight_checks;

#[path = "php_parity/consistency_transfer_cast_checks.rs"]
mod consistency_transfer_cast_checks;

#[path = "php_parity/dynamic_default_lookup_checks.rs"]
mod dynamic_default_lookup_checks;

#[path = "php_parity/transaction_relation_checks.rs"]
mod transaction_relation_checks;

#[path = "php_parity/confirmation_cast_checks.rs"]
mod confirmation_cast_checks;

#[path = "php_parity/gift_transfer_apply_checks.rs"]
mod gift_transfer_apply_checks;

#[path = "php_parity/transaction_refresh_relation_checks.rs"]
mod transaction_refresh_relation_checks;

#[path = "php_parity/related_connection_checks.rs"]
mod related_connection_checks;

#[path = "php_parity/legacy_purchase_read_checks.rs"]
mod legacy_purchase_read_checks;

#[path = "php_parity/entry_policy_checks.rs"]
mod entry_policy_checks;

#[path = "php_parity/metadata_contract_checks.rs"]
mod metadata_contract_checks;

#[path = "php_parity/default_wallet_selection_checks.rs"]
mod default_wallet_selection_checks;

#[path = "php_parity/batch_preparation_context_checks.rs"]
mod batch_preparation_context_checks;

#[path = "php_parity/wallet_query_policy_checks.rs"]
mod wallet_query_policy_checks;

#[path = "php_parity/transfer_query_read_checks.rs"]
mod transfer_query_read_checks;

#[path = "php_parity/confirmation_missing_record_checks.rs"]
mod confirmation_missing_record_checks;

#[path = "php_parity/operation_assistant_checks.rs"]
mod operation_assistant_checks;

#[path = "php_parity/regulator_public_checks.rs"]
mod regulator_public_checks;

#[path = "php_parity/dispatcher_public_checks.rs"]
mod dispatcher_public_checks;

#[path = "php_parity/wallet_creation_policy_checks.rs"]
mod wallet_creation_policy_checks;

#[path = "php_parity/regulator_global_checks.rs"]
mod regulator_global_checks;

#[path = "php_parity/regulator_scratch_checks.rs"]
mod regulator_scratch_checks;

#[path = "php_parity/financial_hardening.rs"]
mod financial_hardening;

#[path = "php_parity/operation_replay_checks.rs"]
mod operation_replay_checks;
