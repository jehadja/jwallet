//! Actual custom JSONB and TEXT columns consume the configured batch encoder.
use crate::support::buyers::BuyerFactory;
use jwallet::{
    Error,
    json::{JsonGraph, JsonOperations},
    models::TransactionType,
    records::{self, AttributeValue as A},
    repository::{SqlTransactionRepository, TransactionRepository},
    state::WalletKey,
    transform::{
        DefaultTransactionDtoTransformer, TransactionDto, TransactionDtoContract,
        TransactionDtoTransformer,
    },
};
use laravel::db;
use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};
const ENCODED: &str = " \n{ \"marker\": \"π\\/a\", \"amount\": \"0001.00\" }\t ";
#[derive(Default)]
struct Encoder(AtomicUsize);
impl JsonOperations for Encoder {
    fn encode(&self, _input: &JsonGraph) -> Result<Option<String>, Error> {
        self.0.fetch_add(1, Ordering::SeqCst);
        Ok(Some(ENCODED.into()))
    }
}
struct Transformer;
impl TransactionDtoTransformer for Transformer {
    fn extract(&self, dto: &dyn TransactionDtoContract) -> Result<records::Attributes, Error> {
        let mut attrs = DefaultTransactionDtoTransformer.extract(dto)?;
        attrs.push((
            "structured_payload".into(),
            A::Json(serde_json::json!({"original":"JSON field"})),
        ));
        attrs.push((
            "encoded_note".into(),
            A::Json(serde_json::json!(["original text field", true, null])),
        ));
        Ok(attrs)
    }
}
struct Factory;
impl records::TransactionRecordFactory for Factory {
    fn route(&self) -> records::RecordRoute {
        records::RecordRoute {
            table: Some("array_column_transactions".into()),
            ..Default::default()
        }
    }
    fn make(
        &self,
        state: Arc<records::TransactionRecordState>,
    ) -> Result<Arc<dyn records::TransactionRecord>, Error> {
        Ok(Arc::new(records::BaseTransactionRecord::from_state(state)))
    }
}
fn application() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.singleton(async |_| Ok(Encoder::default()));
            services.singleton_as(async |app| {
                Ok(app.resolve::<Encoder>().await? as Arc<dyn JsonOperations>)
            });
            services.singleton_as(async |_| {
                Ok(Arc::new(Transformer) as Arc<dyn TransactionDtoTransformer>)
            });
        })
        .create()
}
fn id(key: Option<WalletKey>) -> i64 {
    match key.unwrap() {
        WalletKey::Integer(id) => id,
        _ => panic!("actual native wallet integer key"),
    }
}
#[laravel::test(app=application)]
async fn arbitrary_batch_json_columns_preserve_encoder_content_and_text_bytes(
    _app: laravel::Application,
) {
    let table = jwallet::persistence::physical("array_column_transactions");
    db::default_connection()
        .unwrap()
        .schema()
        .create(&table, |schema| {
            schema.id();
            schema.big_integer("wallet_id");
            schema.string("payable_type");
            schema.big_integer("payable_id");
            schema.string("type");
            schema.text("amount");
            schema.boolean("confirmed");
            schema.json("meta").nullable();
            schema.uuid("uuid").unique();
            schema.timestamps();
            schema.soft_deletes();
            schema.jsonb("structured_payload");
            schema.text("encoded_note");
        })
        .await
        .unwrap();
    // Real host identities exist before the source-valid custom DTO write.
    let buyer = BuyerFactory::create().await.unwrap();
    let wallet = buyer.wallet().await.unwrap();
    wallet.save_or_fail().await.unwrap();
    laravel::resolve::<records::ConfiguredRecordFactories>()
        .await
        .unwrap()
        .set_transaction_factory(Arc::new(Factory));
    let date = laravel::now();
    let make = |uuid: &str| TransactionDto {
        uuid: uuid.into(),
        payable_type: wallet.holder_type(),
        payable_id: wallet.holder_key().unwrap(),
        wallet_id: id(wallet.key()),
        transaction_type: TransactionType::Deposit,
        amount: 3.into(),
        confirmed: true,
        meta: None,
        created_at: date.clone(),
        updated_at: date.clone(),
    };
    let first = make("00000000-0000-4000-8000-000000000081");
    let second = make("00000000-0000-4000-8000-000000000082");
    let result = SqlTransactionRepository.insert(&[&first, &second]).await;
    assert_eq!(
        laravel::resolve::<Encoder>()
            .await
            .unwrap()
            .0
            .load(Ordering::SeqCst),
        4,
        "both actual array columns on both rows reach the configured encoder before SQL"
    );
    result.expect("source-valid custom JSONB and TEXT fields accept encoded arrays");
    #[derive(db::FromRow)]
    struct Stored {
        structured_payload: db::Json<serde_json::Value>,
        encoded_note: String,
    }
    let rows = db::table(table.as_str()).get::<Stored>().await.unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(
            row.structured_payload.0,
            serde_json::json!({"marker":"π/a","amount":"0001.00"})
        );
        assert_eq!(
            row.encoded_note, ENCODED,
            "TEXT retains the configured writer's exact whitespace, Unicode and escaped slash bytes"
        );
    }
}
