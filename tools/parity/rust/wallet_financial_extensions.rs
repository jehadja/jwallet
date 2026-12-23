//! Source custom transformer and configured Money model; no wallet implementation.
use jwallet::{
    Error,
    records::{
        AttributeValue, Attributes, TransactionRecord, TransactionRecordFactory,
        TransactionRecordState,
    },
    transform::{
        DefaultTransactionDtoTransformer, TransactionDtoContract, TransactionDtoTransformer,
    },
};
use std::{
    any::Any,
    sync::{Arc, OnceLock},
};

pub struct Money {
    pub amount: String,
    pub currency: String,
}
pub struct TransactionMoneyRecord {
    state: Arc<TransactionRecordState>,
    currency: OnceLock<Money>,
}
impl TransactionMoneyRecord {
    pub fn from_state(state: Arc<TransactionRecordState>) -> Self {
        Self {
            state,
            currency: OnceLock::new(),
        }
    }
    pub fn currency(&self) -> &Money {
        self.currency.get_or_init(|| {
            let amount = self.state.amount();
            let currency = match self
                .state
                .meta()
                .and_then(|value| value.get("currency").filter(|v| !v.is_null()).cloned())
            {
                None => "USD".to_owned(),
                Some(serde_json::Value::String(value)) => value,
                Some(_) => panic!("source Money constructor requires a string currency"),
            };
            Money { amount, currency }
        })
    }
}
impl TransactionRecord for TransactionMoneyRecord {
    fn state(&self) -> &Arc<TransactionRecordState> {
        &self.state
    }
    fn as_any(&self) -> &dyn Any {
        self
    }
}
pub struct TransactionMoneyFactory;
impl TransactionRecordFactory for TransactionMoneyFactory {
    fn make(
        &self,
        state: Arc<TransactionRecordState>,
    ) -> Result<Arc<dyn TransactionRecord>, Error> {
        Ok(Arc::new(TransactionMoneyRecord::from_state(state)))
    }
}
struct CustomTransformer {
    base: Arc<DefaultTransactionDtoTransformer>,
}
impl TransactionDtoTransformer for CustomTransformer {
    fn extract(&self, dto: &dyn TransactionDtoContract) -> Result<Attributes, Error> {
        let bank_meta = if dto.meta().is_some() {
            dto.meta()
        } else {
            None
        };
        let bank = match bank_meta
            .and_then(|meta| meta.get("bank_method"))
            .filter(|v| !v.is_null())
        {
            None => AttributeValue::Null,
            Some(serde_json::Value::String(value)) => AttributeValue::Text(value.clone()),
            Some(serde_json::Value::Bool(value)) => AttributeValue::Bool(*value),
            Some(serde_json::Value::Number(value)) if value.is_i64() => {
                AttributeValue::Integer(value.as_i64().unwrap())
            }
            Some(serde_json::Value::Number(value)) if value.is_f64() => {
                AttributeValue::LegacyFloat(value.as_f64().unwrap())
            }
            Some(value @ (serde_json::Value::Array(_) | serde_json::Value::Object(_))) => {
                AttributeValue::Json(value.clone())
            }
            Some(_) => {
                return Err(Error::runtime(
                    "unsupported native PHP scalar range in fixture bank_method",
                ));
            }
        };
        let mut attributes = self.base.extract(dto)?;
        if let Some((_, value)) = attributes.iter_mut().find(|(key, _)| key == "bank_method") {
            *value = bank;
        } else {
            attributes.push(("bank_method".into(), bank));
        }
        Ok(attributes)
    }
}
fn extension_builder() -> laravel::foundation::ApplicationBuilder {
    crate::support::app_builder().with_services(|services| {
        services.bind_as(async |container| {
            Ok(Arc::new(CustomTransformer {
                base: container
                    .resolve::<DefaultTransactionDtoTransformer>()
                    .await?,
            }) as Arc<dyn TransactionDtoTransformer>)
        });
    })
}
pub fn create_extension_app() -> laravel::Application {
    crate::observer::observe_builder(extension_builder()).create()
}
pub fn create_money_app() -> laravel::Application {
    crate::observer::observe_builder(extension_builder().with_services(|services| {
        services.singleton_as(async |_| {
            Ok(Arc::new(TransactionMoneyFactory) as Arc<dyn TransactionRecordFactory>)
        });
    }))
    .create()
}

#[cfg(test)]
mod checks {
    use super::*;
    #[laravel::test(app=super::create_money_app)]
    async fn money_host_overrides_only_actual_base_factory_route(_app: laravel::Application) {
        let base = laravel::resolve::<dyn TransactionRecordFactory>()
            .await
            .unwrap();
        let relation = laravel::resolve::<jwallet::records::ConfiguredRecordFactories>()
            .await
            .unwrap();
        let state = Arc::new(TransactionRecordState::from_seed(
            jwallet::records::RecordSeed::empty(),
        ));
        let prototype = base.make(state.clone()).unwrap();
        assert!(prototype.as_any().is::<TransactionMoneyRecord>());
        assert!(Arc::ptr_eq(prototype.state(), &state));
        let relation = relation.transaction_factory().make(state).unwrap();
        assert!(
            relation
                .as_any()
                .is::<crate::support::models::TestTransaction>()
        );
    }
}
