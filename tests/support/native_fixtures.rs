//! Fully materialized shared inputs are separate from standalone factory defaults.
use laravel::time::Timestamp;

#[derive(Clone)]
pub struct MaterializedUserFixture {
    pub id: u64,
    pub name: String,
    pub email: String,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
}

pub(super) async fn ensure_users_table() -> laravel::Result<()> {
    let connection = laravel::db::default_connection()?;
    if !connection.schema().has_table("testsusers").await? {
        connection
            .schema()
            .create("testsusers", |table| {
                table.id();
                table.string("name");
                table.string("email");
                table.timestamp("created_at").nullable();
                table.timestamp("updated_at").nullable();
            })
            .await?;
    }
    Ok(())
}

#[cfg(test)]
mod replay_checks {
    use super::*;
    macro_rules! replay_case {
        ($test:ident,$module:ident,$factory:ident,$record:ident) => {
            #[laravel::test(app=crate::support::create_app)]
            async fn $test(_app: laravel::Application) {
                let timestamp: Timestamp = "2010-01-28T13:00:00Z".parse().unwrap();
                let fixture = MaterializedUserFixture {
                    id: 9042,
                    name: "Exact PHP materialized name".into(),
                    email: "exact-php@example.test".into(),
                    created_at: Some(timestamp),
                    updated_at: None,
                };
                let actual =
                    crate::support::$module::$factory::create_materialized(fixture.clone())
                        .await
                        .unwrap();
                let stored = crate::support::$module::$record::find(9042u64)
                    .await
                    .unwrap()
                    .unwrap();
                assert_eq!(actual.key(), 9042);
                assert_eq!(stored.name, fixture.name);
                assert_eq!(stored.email, fixture.email);
                assert_eq!(stored.created_at, fixture.created_at);
                assert_eq!(stored.updated_at, None);
                assert_eq!(
                    crate::support::$module::$record::query()
                        .count()
                        .await
                        .unwrap(),
                    1
                );
            }
        };
    }
    replay_case!(
        buyer_replays_actual_id_fields_and_nullable_times,
        buyers,
        BuyerFactory,
        BuyerRecord
    );
    replay_case!(
        user_replays_actual_id_fields_and_nullable_times,
        users,
        UserFactory,
        UserRecord
    );
    replay_case!(
        dynamic_replays_actual_id_fields_and_nullable_times,
        user_dynamic,
        UserDynamicFactory,
        UserDynamicRecord
    );
    replay_case!(
        float_replays_actual_id_fields_and_nullable_times,
        user_float,
        UserFloatFactory,
        UserFloatRecord
    );
    replay_case!(
        confirm_replays_actual_id_fields_and_nullable_times,
        user_confirm,
        UserConfirmFactory,
        UserConfirmRecord
    );
    replay_case!(
        cashier_replays_actual_id_fields_and_nullable_times,
        user_cashier,
        UserCashierFactory,
        UserCashierRecord
    );
    replay_case!(
        multi_replays_actual_id_fields_and_nullable_times,
        user_multi,
        UserMultiFactory,
        UserMultiRecord
    );
}
