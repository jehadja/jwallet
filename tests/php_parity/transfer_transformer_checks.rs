//! Configured transfer extraction reaches actual constructor, SQL and readback.
use crate::support::buyers::BuyerFactory;
use jwallet::{
    Error,
    records::{self, AttributeValue as A, Attributes},
    state::WalletKey,
    transfer::TransferStatus,
    transform::{
        DefaultTransferDtoTransformer, TransferDto, TransferDtoContract, TransferDtoTransformer,
    },
};
use laravel::db;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};
struct Control {
    base: Arc<DefaultTransferDtoTransformer>,
    calls: AtomicUsize,
    failure: Mutex<Option<Error>>,
}
impl TransferDtoTransformer for Control {
    fn extract(&self, dto: &dyn TransferDtoContract) -> Result<Attributes, Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if let Some(error) = self.failure.lock().unwrap().clone() {
            return Err(error);
        }
        let mut values = self.base.extract(dto)?;
        for (name, value) in &mut values {
            if name == "extra" {
                *value = A::Json(serde_json::json!({"configured":"actual"}));
            }
        }
        values.push((
            "audit_marker".into(),
            A::Text("custom extractor's SQL field".into()),
        ));
        Ok(values)
    }
}
struct ExtendedRecord {
    state: Arc<records::TransferRecordState>,
}
impl records::TransferRecord for ExtendedRecord {
    fn state(&self) -> &Arc<records::TransferRecordState> {
        &self.state
    }
    fn as_any(&self) -> &dyn std::any::Any {
        self
    }
}
struct ExtendedFactory {
    calls: Arc<AtomicUsize>,
}
impl records::TransferRecordFactory for ExtendedFactory {
    fn route(&self) -> records::RecordRoute {
        records::RecordRoute {
            model_identity: None,
            table: Some("extended_transfers".into()),
            connection: None,
        }
    }
    fn make(
        &self,
        state: Arc<records::TransferRecordState>,
    ) -> Result<Arc<dyn records::TransferRecord>, Error> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        Ok(Arc::new(ExtendedRecord { state }))
    }
}
fn application() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |app| {
                Ok(Control {
                    base: app.resolve::<DefaultTransferDtoTransformer>().await?,
                    calls: AtomicUsize::new(0),
                    failure: Mutex::new(None),
                })
            });
            services.singleton_as(async |app| {
                Ok(app.resolve::<Control>().await? as Arc<dyn TransferDtoTransformer>)
            });
        })
        .create()
}
fn key(key: Option<WalletKey>) -> i64 {
    match key.unwrap() {
        WalletKey::Integer(value) => value,
        _ => panic!("actual SQL integer key"),
    }
}
async fn extended_table() -> Arc<AtomicUsize> {
    db::default_connection()
        .unwrap()
        .schema()
        .create(
            jwallet::persistence::physical("extended_transfers"),
            |table| {
                table.id();
                for name in ["from_id", "to_id", "deposit_id", "withdraw_id"] {
                    table.big_integer(name);
                }
                table.string("status");
                table.string("status_last").nullable();
                table.text("discount");
                table.text("fee");
                table.json("extra").nullable();
                table.uuid("uuid").unique();
                table.timestamps();
                table.soft_deletes();
                table.string("audit_marker").nullable();
            },
        )
        .await
        .unwrap();
    let calls = Arc::new(AtomicUsize::new(0));
    laravel::resolve::<records::ConfiguredRecordFactories>()
        .await
        .unwrap()
        .set_transfer_factory(Arc::new(ExtendedFactory {
            calls: calls.clone(),
        }));
    calls
}
#[laravel::test(app=crate::support::create_app)]
async fn default_extract_preserves_the_current_typed_fields_and_exact_fee(
    _app: laravel::Application,
) {
    let date = laravel::now();
    let mut dto = TransferDto {
        uuid: "source-uuid".into(),
        deposit_id: 5,
        withdraw_id: 6,
        status: TransferStatus::Paid,
        from_id: 7,
        to_id: 8,
        discount: -3,
        fee: "123456789012345678901234567890.0001".into(),
        extra: Some(serde_json::json!({"ordered":[]})),
        created_at: date.clone(),
        updated_at: date.clone(),
    };
    let extractor = laravel::resolve::<DefaultTransferDtoTransformer>()
        .await
        .unwrap();
    assert_eq!(
        extractor.extract(&dto).unwrap(),
        vec![
            ("uuid".into(), A::Text("source-uuid".into())),
            ("deposit_id".into(), A::Integer(5)),
            ("withdraw_id".into(), A::Integer(6)),
            ("status".into(), A::Text("paid".into())),
            ("from_id".into(), A::Integer(7)),
            ("to_id".into(), A::Integer(8)),
            ("discount".into(), A::Integer(-3)),
            ("fee".into(), A::Text(dto.fee.clone())),
            ("extra".into(), A::Json(serde_json::json!({"ordered":[]}))),
            ("created_at".into(), A::DateTime(date.clone())),
            ("updated_at".into(), A::DateTime(date)),
        ]
    );
    dto.extra = None;
    assert!(matches!(
        extractor
            .extract(&dto)
            .unwrap()
            .iter()
            .find(|(name, _)| name == "extra")
            .unwrap()
            .1,
        A::Null
    ));
}
#[laravel::test(app=application)]
async fn configured_extractor_reaches_the_same_record_custom_table_and_one_query_hydration(
    _app: laravel::Application,
) {
    let factory_calls = extended_table().await;
    let sender = BuyerFactory::create().await.unwrap();
    let receiver = BuyerFactory::create().await.unwrap();
    sender.deposit(100).await.unwrap();
    let transfer = sender.transfer(&receiver, 3).await.unwrap();
    assert_eq!(
        laravel::resolve::<Control>()
            .await
            .unwrap()
            .calls
            .load(Ordering::SeqCst),
        1
    );
    assert_eq!(factory_calls.load(Ordering::SeqCst), 1);
    assert_eq!(transfer.get_table(), "extended_transfers");
    let record = transfer.record::<ExtendedRecord>().unwrap();
    assert!(Arc::ptr_eq(&record.state, transfer.record_state().unwrap()));
    assert!(
        matches!(record.state.attribute("audit_marker"),Some(A::Text(value)) if value=="custom extractor's SQL field")
    );
    assert_eq!(
        transfer.extra(),
        Some(serde_json::json!({"configured":"actual"}))
    );
    let value = db::table(jwallet::persistence::physical("extended_transfers"))
        .filter(db::col("id").eq(key(transfer.key())))
        .select(["audit_marker"])
        .first::<Option<String>>()
        .await
        .unwrap()
        .unwrap();
    assert_eq!(value.as_deref(), Some("custom extractor's SQL field"));
    let loaded = jwallet::persistence::transfer_by_id(transfer.key().as_ref())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(factory_calls.load(Ordering::SeqCst), 2);
    assert!(
        matches!(loaded.record::<ExtendedRecord>().unwrap().state.attribute("audit_marker"),Some(A::Text(value)) if value=="custom extractor's SQL field")
    );
    assert_eq!(loaded.extra(), transfer.extra());
    assert_eq!(
        laravel::resolve::<Control>()
            .await
            .unwrap()
            .calls
            .load(Ordering::SeqCst),
        1
    );
    assert_eq!(
        db::table(jwallet::persistence::physical(
            &jwallet::persistence::transfer_table()
        ))
        .count()
        .await
        .unwrap(),
        0
    );
}
#[laravel::test(app=application)]
async fn configured_extractor_throw_rolls_back_real_money_legs_and_link(
    _app: laravel::Application,
) {
    extended_table().await;
    let sender = BuyerFactory::create().await.unwrap();
    let receiver = BuyerFactory::create().await.unwrap();
    sender.deposit(100).await.unwrap();
    let wallet = receiver.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    assert_eq!(receiver.balance_int().await.unwrap(), 0);
    let control = laravel::resolve::<Control>().await.unwrap();
    let expected = Error::runtime("actual configured transfer extraction failure");
    *control.failure.lock().unwrap() = Some(expected.clone());
    let result = sender.transfer(&receiver, 3).await;
    let error = result
        .err()
        .expect("configured extraction failure must abort money movement");
    let mut cause = &error;
    while !cause.same_instance(&expected) {
        cause = cause.previous().expect("configured error cause retained");
    }
    assert_eq!(control.calls.load(Ordering::SeqCst), 1);
    assert_eq!(sender.balance_int().await.unwrap(), 100);
    assert_eq!(receiver.balance_int().await.unwrap(), 0);
    assert_eq!(
        db::table(jwallet::persistence::physical(
            &jwallet::persistence::transaction_table()
        ))
        .count()
        .await
        .unwrap(),
        1
    );
    assert_eq!(
        db::table(jwallet::persistence::physical("extended_transfers"))
            .count()
            .await
            .unwrap(),
        0
    );
}

#[laravel::test(app=crate::support::create_app)]
async fn source_default_extract_uses_eleven_fields_and_integer_discount(
    _app: laravel::Application,
) {
    let date = laravel::now();
    let dto = TransferDto {
        uuid: "source-discount".into(),
        deposit_id: 5,
        withdraw_id: 6,
        status: TransferStatus::Paid,
        from_id: 7,
        to_id: 8,
        discount: -3,
        fee: "123456789012345678901234567890.0001".into(),
        extra: None,
        created_at: date.clone(),
        updated_at: date,
    };
    let values = DefaultTransferDtoTransformer.extract(&dto).unwrap();
    assert_eq!(
        values
            .iter()
            .find(|(name, _)| name == "discount")
            .map(|(_, value)| value),
        Some(&A::Integer(-3))
    );
    assert_eq!(
        values
            .iter()
            .map(|(name, _)| name.as_str())
            .collect::<Vec<_>>(),
        [
            "uuid",
            "deposit_id",
            "withdraw_id",
            "status",
            "from_id",
            "to_id",
            "discount",
            "fee",
            "extra",
            "created_at",
            "updated_at"
        ]
    );
}
