//! Real native at-dispatch test listeners from the pinned PHP fixture policies.
use jwallet::events::{BalanceUpdatedEvent, TransactionCreatedEvent, WalletCreatedEvent};
use laravel::time::{Dates, ZonedDateTime};
use std::sync::Arc;

pub const FAKE_DATETIME: &str = "2010-01-28T15:00:00+02:00";
pub struct FakeClock;
impl jwallet::clock::ClockService for FakeClock {
    fn now(&self) -> Result<ZonedDateTime, jwallet::Error> {
        Ok("2010-01-28T15:00:00+02:00[+02:00]"
            .parse()
            .expect("source fixed-offset datetime"))
    }
}
pub fn php_atom(value: &ZonedDateTime) -> String {
    value.format("%Y-%m-%dT%H:%M:%S%:z")
}
pub fn sha256(value: &str) -> String {
    use sha2::{Digest, Sha256};
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let digest = Sha256::digest(value.as_bytes());
    let mut result = String::with_capacity(64);
    for &byte in digest.iter() {
        result.push(HEX[usize::from(byte >> 4)] as char);
        result.push(HEX[usize::from(byte & 15)] as char);
    }
    result
}

#[derive(Debug)]
pub struct UnknownEventException {
    message: String,
    code: String,
}
impl UnknownEventException {
    pub fn new(message: String, code: i64) -> Self {
        Self {
            message,
            code: code.to_string(),
        }
    }
}
impl std::fmt::Display for UnknownEventException {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}
impl std::error::Error for UnknownEventException {}
impl jwallet::PackageException for UnknownEventException {
    fn code(&self) -> &str {
        &self.code
    }
    fn identity(&self) -> &'static str {
        "Bavix\\Wallet\\Test\\Infra\\Exceptions\\UnknownEventException"
    }
}
fn failure(message: String, code: i64) -> laravel::Result<()> {
    Err(jwallet::Error::from_package(UnknownEventException::new(message, code)).into())
}
fn fixed_clock_builder() -> laravel::foundation::ApplicationBuilder {
    crate::observer::observe_builder(crate::support::app_builder()).with_services(|services| {
        services
            .bind_as(async |_app| Ok(Arc::new(FakeClock) as Arc<dyn jwallet::clock::ClockService>));
    })
}
/// Source fake clock binding without adding any listener behavior.
pub fn create_fake_clock_app() -> laravel::Application {
    fixed_clock_builder().create()
}
pub fn create_uuid_listener_app() -> laravel::Application {
    crate::observer::observe_builder(crate::support::app_builder())
        .with_events(|events, _| {
            events.listen_at_dispatch(async |event: laravel::event::Event<BalanceUpdatedEvent>| {
                failure(
                    event.wallet_uuid.clone(),
                    crate::support::php_int(&event.balance) + event.wallet_id,
                )
            });
        })
        .create()
}
pub fn create_id_listener_app() -> laravel::Application {
    crate::observer::observe_builder(crate::support::app_builder())
        .with_events(|events, _| {
            events.listen_at_dispatch(async |event: laravel::event::Event<BalanceUpdatedEvent>| {
                failure(
                    event.wallet_uuid.clone(),
                    crate::support::php_int(&event.balance),
                )
            });
        })
        .create()
}
pub fn create_date_listener_app() -> laravel::Application {
    // Testbench resolves the balance assembler before EventTest binds the fake
    // clock. Construction of wallet and transaction payloads is still lazy.
    let balance = Arc::new(jwallet::events::DefaultEventAssembler::new(Arc::new(
        jwallet::clock::SystemClock,
    ))) as Arc<dyn jwallet::events::BalanceUpdatedEventAssembler>;
    fixed_clock_builder()
        .with_services(move |services| {
            services.instance_as(balance);
        })
        .with_events(|events, _| {
            events.listen_at_dispatch(async |event: laravel::event::Event<BalanceUpdatedEvent>| {
                failure(
                    php_atom(&event.updated_at),
                    crate::support::php_int(&event.balance),
                )
            });
        })
        .create()
}
pub fn create_wallet_listener_app() -> laravel::Application {
    fixed_clock_builder()
        .with_events(|events, _| {
            events.listen_at_dispatch(async |event: laravel::event::Event<WalletCreatedEvent>| {
                let message = sha256(&format!(
                    "{}{}{}",
                    event.holder_type,
                    event.wallet_uuid,
                    php_atom(&event.created_at)
                ));
                let code = event.wallet_id
                    + crate::support::php_wallet_key_int(Some(event.holder_id.clone()));
                assert!(code > 1, "source listener assertion");
                failure(message, code)
            });
        })
        .create()
}
pub fn create_transaction_listener_app() -> laravel::Application {
    fixed_clock_builder()
        .with_events(|events, _| {
            events.listen_at_dispatch(
                async |event: laravel::event::Event<TransactionCreatedEvent>| {
                    let kind = match event.transaction_type {
                        jwallet::models::TransactionType::Deposit => "deposit",
                        jwallet::models::TransactionType::Withdraw => "withdraw",
                    };
                    failure(
                        sha256(&format!("{kind}{}", php_atom(&event.created_at))),
                        event.id,
                    )
                },
            );
        })
        .create()
}

/// Source recording listener state; populated only by actual typed dispatched events.
#[derive(Clone, Debug)]
pub struct RecordedTransaction {
    pub id: i64,
    pub wallet_id: i64,
    pub transaction_type: jwallet::models::TransactionType,
    pub created_at: ZonedDateTime,
}
#[derive(Default)]
pub struct TransactionRecorder {
    events: std::sync::Mutex<Vec<RecordedTransaction>>,
}
fn event_wallet_key(key: Option<&jwallet::state::WalletKey>) -> Option<i64> {
    match key {
        Some(jwallet::state::WalletKey::Integer(key)) => Some(*key),
        Some(jwallet::state::WalletKey::Text(text)) => text
            .parse::<i64>()
            .ok()
            .filter(|value| value.to_string() == *text),
        None => None,
    }
}
impl TransactionRecorder {
    fn record(&self, event: &TransactionCreatedEvent) {
        self.events
            .lock()
            .expect("recorder mutex is not poisoned")
            .push(RecordedTransaction {
                id: event.id,
                wallet_id: event.wallet_id,
                transaction_type: event.transaction_type,
                created_at: event.created_at.clone(),
            });
    }
    pub fn trace(&self) -> Vec<RecordedTransaction> {
        self.events
            .lock()
            .expect("recorder mutex is not poisoned")
            .clone()
    }
    pub fn ids_for(&self, key: Option<&jwallet::state::WalletKey>) -> Vec<i64> {
        let key = event_wallet_key(key);
        self.trace()
            .iter()
            .filter(|event| Some(event.wallet_id) == key)
            .map(|event| event.id)
            .collect()
    }
    pub fn count_for(&self, key: Option<&jwallet::state::WalletKey>) -> i64 {
        i64::try_from(self.ids_for(key).len()).expect("source event count fits PHP int")
    }
    pub fn counts(&self) -> Vec<(i64, i64)> {
        let mut counts: Vec<(i64, i64)> = vec![];
        for event in self.trace() {
            if let Some((_, count)) = counts
                .iter_mut()
                .find(|(wallet, _)| *wallet == event.wallet_id)
            {
                *count = count
                    .checked_add(1)
                    .expect("source event count fits PHP int");
            } else {
                counts.push((event.wallet_id, 1));
            }
        }
        counts
    }
}
pub fn create_transaction_recording_app() -> laravel::Application {
    let recorder = Arc::new(TransactionRecorder::default());
    let services_recorder = recorder.clone();
    crate::observer::observe_builder(crate::support::app_builder())
        .with_services(move |services| {
            let stored = services_recorder.clone();
            services.singleton_as(move |_| {
                let stored = stored.clone();
                async move { Ok(stored) }
            });
        })
        .with_events(move |events, _| {
            let recorder = recorder.clone();
            events.listen_at_dispatch(
                move |event: laravel::event::Event<TransactionCreatedEvent>| {
                    let recorder = recorder.clone();
                    async move {
                        recorder.record(&event);
                        Ok::<(), laravel::Error>(())
                    }
                },
            );
        })
        .create()
}

#[cfg(test)]
mod support_checks {
    use super::*;
    use jwallet::clock::ClockService;
    #[test]
    fn fake_clock_and_atom_keep_source_offset_without_zone_brackets() {
        let value = FakeClock.now().unwrap();
        assert_eq!(php_atom(&value), FAKE_DATETIME);
    }
    #[test]
    fn independent_sha256_primitive_matches_known_vector() {
        assert_eq!(
            sha256("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
    #[laravel::test(app=super::create_uuid_listener_app)]
    async fn actual_at_dispatch_listener_returns_actual_typed_package_exception(
        _app: laravel::Application,
    ) {
        let date: ZonedDateTime = "2010-01-28T15:00:00+02:00[+02:00]".parse().unwrap();
        let native = laravel::event::dispatch(BalanceUpdatedEvent {
            wallet_id: 7,
            wallet_uuid: "actual-source-uuid".into(),
            balance: "123".into(),
            updated_at: date,
        })
        .await
        .unwrap_err();
        let error = jwallet::Error::from_framework_transport(native);
        assert!(error.package_exception::<UnknownEventException>().is_some());
        assert_eq!(error.origin(), jwallet::ErrorOrigin::Package);
        assert_eq!(error.message(), "actual-source-uuid");
        assert_eq!(error.code(), "130");
    }
    #[laravel::test(app=super::create_transaction_recording_app)]
    async fn recording_host_reads_only_actual_ordered_native_transaction_events(
        _app: laravel::Application,
    ) {
        let recorder = laravel::resolve::<TransactionRecorder>().await.unwrap();
        assert!(recorder.counts().is_empty());
        let date = FakeClock.now().unwrap();
        for (id, wallet_id) in [(7, 2), (8, 1), (9, 2)] {
            laravel::event::dispatch(TransactionCreatedEvent {
                id,
                wallet_id,
                transaction_type: jwallet::models::TransactionType::Deposit,
                created_at: date.clone(),
            })
            .await
            .unwrap();
        }
        assert_eq!(
            recorder.ids_for(Some(&jwallet::state::WalletKey::Integer(2))),
            vec![7, 9]
        );
        assert_eq!(
            recorder.count_for(Some(&jwallet::state::WalletKey::Text("2".into()))),
            2
        );
        assert_eq!(recorder.counts(), vec![(2, 2), (1, 1)]);
        let trace = recorder.trace();
        assert_eq!(
            trace[0].transaction_type,
            jwallet::models::TransactionType::Deposit
        );
        assert_eq!(php_atom(&trace[0].created_at), FAKE_DATETIME);
        assert!(recorder.ids_for(None).is_empty());
        assert_eq!(
            recorder.count_for(Some(&jwallet::state::WalletKey::Text("02".into()))),
            0
        );
    }
}
