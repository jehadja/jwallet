//! Authored native dispatcher contract controls, staged outside Root source during hold.
use jwallet::{
    Error, ErrorKind,
    events::{
        AssembledEvent, BalanceUpdatedEvent, BufferedEventDispatcher, DispatchContext,
        DispatcherService, TransactionCreatedEvent,
    },
};
use laravel::event::Event;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
#[derive(Event)]
#[event(at_dispatch)]
struct Alpha {
    value: i64,
}
#[derive(Event)]
#[event(at_dispatch)]
struct Beta {
    value: i64,
}
struct State {
    delivered: Mutex<Vec<String>>,
    calls: Mutex<Vec<String>>,
    enabled: AtomicBool,
    fail_dispatch: AtomicBool,
    fail_flush: AtomicBool,
    wallet: Mutex<Option<Arc<jwallet::models::Wallet>>>,
    phases: Mutex<Vec<(String, bool, String, String)>>,
    marker: Error,
}
impl Default for State {
    fn default() -> Self {
        Self {
            delivered: Mutex::new(vec![]),
            calls: Mutex::new(vec![]),
            enabled: AtomicBool::new(false),
            fail_dispatch: AtomicBool::new(false),
            fail_flush: AtomicBool::new(false),
            wallet: Mutex::new(None),
            phases: Mutex::new(vec![]),
            marker: Error::runtime("actual selected dispatcher marker"),
        }
    }
}
struct Policy(Arc<State>);
#[async_trait::async_trait]
impl BufferedEventDispatcher for Policy {
    async fn dispatch(
        &self,
        context: &DispatchContext,
        event: AssembledEvent,
    ) -> Result<(), Error> {
        if self.0.enabled.load(Ordering::SeqCst) {
            self.0.calls.lock().unwrap().push("dispatch".into());
            let kind = if event.payload::<TransactionCreatedEvent>().is_some() {
                Some("tc")
            } else if event.payload::<BalanceUpdatedEvent>().is_some() {
                Some("bu")
            } else {
                None
            };
            if let Some(kind) = kind {
                let wallet = self.0.wallet.lock().unwrap().clone().unwrap();
                let sql = jwallet::persistence::read_balance(&wallet).await?;
                let cached = laravel::resolve::<jwallet::bookkeeper::BookkeeperService>()
                    .await
                    .map_err(Error::from_framework_transport)?
                    .amount(&wallet)
                    .await?;
                if let Some(balance) = event.payload::<BalanceUpdatedEvent>() {
                    assert_eq!(balance.balance, cached);
                }
                self.0.phases.lock().unwrap().push((
                    kind.into(),
                    context.in_transaction(),
                    sql,
                    cached,
                ));
            }
            if self.0.fail_dispatch.load(Ordering::SeqCst) {
                return Err(self.0.marker.clone());
            }
        }
        context.default_dispatch(event).await
    }
    async fn flush(&self, context: &DispatchContext) -> Result<(), Error> {
        if self.0.enabled.load(Ordering::SeqCst) {
            self.0.calls.lock().unwrap().push("flush".into());
            if self.0.fail_flush.load(Ordering::SeqCst) {
                return Err(self.0.marker.clone());
            }
        }
        context.default_flush().await
    }
    async fn forgot(&self, context: &DispatchContext) -> Result<(), Error> {
        if self.0.enabled.load(Ordering::SeqCst) {
            self.0.calls.lock().unwrap().push("forgot".into());
        }
        context.default_forgot().await
    }
    async fn lazy_flush(&self, context: &DispatchContext) -> Result<(), Error> {
        if self.0.enabled.load(Ordering::SeqCst) {
            self.0.calls.lock().unwrap().push("lazy".into());
        }
        if !context.in_transaction() {
            self.flush(context).await?;
        }
        Ok(())
    }
}
fn app() -> laravel::Application {
    crate::support::app_builder()
        .with_services(|services| {
            services.instance(State::default());
            services.singleton_as(async |app| {
                Ok(Arc::new(Policy(app.resolve::<State>().await?))
                    as Arc<dyn BufferedEventDispatcher>)
            });
        })
        .with_events(|events, _| {
            events.listen_at_dispatch(async |event: laravel::event::Event<Alpha>| {
                laravel::resolve::<State>()
                    .await?
                    .delivered
                    .lock()
                    .unwrap()
                    .push(format!("a:{}", event.value));
                Ok::<(), laravel::Error>(())
            });
            events.listen_at_dispatch(async |event: laravel::event::Event<Beta>| {
                laravel::resolve::<State>()
                    .await?
                    .delivered
                    .lock()
                    .unwrap()
                    .push(format!("b:{}", event.value));
                Ok::<(), laravel::Error>(())
            });
        })
        .create()
}
#[laravel::test(app=app)]
async fn dispatch_buffers_and_flush_groups_first_seen_actual_class_preserving_each_class_order(
    _app: laravel::Application,
) {
    let service = laravel::resolve::<DispatcherService>().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    service
        .dispatch(AssembledEvent::new(Alpha { value: 1 }))
        .await
        .unwrap();
    service
        .dispatch(AssembledEvent::new(Beta { value: 10 }))
        .await
        .unwrap();
    service
        .dispatch(AssembledEvent::new(Alpha { value: 2 }))
        .await
        .unwrap();
    assert!(state.delivered.lock().unwrap().is_empty());
    service.flush().await.unwrap();
    assert_eq!(&*state.delivered.lock().unwrap(), &["a:1", "a:2", "b:10"]);
    service.flush().await.unwrap();
    assert_eq!(state.delivered.lock().unwrap().len(), 3);
}
#[laravel::test(app=app)]
async fn forgot_discards_owned_events_but_retains_registered_native_listeners(
    _app: laravel::Application,
) {
    let service = laravel::resolve::<DispatcherService>().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    laravel::db::default_connection()
        .unwrap()
        .transaction(async |_| {
            service
                .dispatch(AssembledEvent::new(Alpha { value: 1 }))
                .await
                .unwrap();
            service.forgot().await.unwrap();
            service.flush().await.unwrap();
            assert!(state.delivered.lock().unwrap().is_empty());
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
    service
        .dispatch(AssembledEvent::new(Alpha { value: 2 }))
        .await
        .unwrap();
    service.flush().await.unwrap();
    assert_eq!(&*state.delivered.lock().unwrap(), &["a:2"]);
}
#[laravel::test(app=app)]
async fn lazy_flush_defers_real_native_transaction_then_delivers_outside_it(
    _app: laravel::Application,
) {
    let service = laravel::resolve::<DispatcherService>().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    laravel::db::default_connection()
        .unwrap()
        .transaction(async |_| {
            service
                .dispatch(AssembledEvent::new(Alpha { value: 1 }))
                .await
                .unwrap();
            service.lazy_flush().await.unwrap();
            assert!(state.delivered.lock().unwrap().is_empty());
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
    // Full application commit listener flushes even with no wallet changes.
    assert_eq!(&*state.delivered.lock().unwrap(), &["a:1"]);
    service
        .dispatch(AssembledEvent::new(Alpha { value: 2 }))
        .await
        .unwrap();
    assert_eq!(&*state.delivered.lock().unwrap(), &["a:1"]);
    service.lazy_flush().await.unwrap();
    assert_eq!(&*state.delivered.lock().unwrap(), &["a:1", "a:2"]);
}
#[laravel::test(app=app)]
async fn selected_four_methods_observe_manual_calls_even_when_flush_is_empty(
    _app: laravel::Application,
) {
    let service = laravel::resolve::<DispatcherService>().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    state.enabled.store(true, Ordering::SeqCst);
    service.flush().await.unwrap();
    service
        .dispatch(AssembledEvent::new(Alpha { value: 1 }))
        .await
        .unwrap();
    service.lazy_flush().await.unwrap();
    service.forgot().await.unwrap();
    assert_eq!(
        &*state.calls.lock().unwrap(),
        &["flush", "dispatch", "lazy", "flush", "forgot"]
    );
    assert_eq!(&*state.delivered.lock().unwrap(), &["a:1"]);
}
#[laravel::test(app=app)]
async fn selected_empty_flush_error_retains_actual_identity(_app: laravel::Application) {
    let service = laravel::resolve::<DispatcherService>().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    state.enabled.store(true, Ordering::SeqCst);
    state.fail_flush.store(true, Ordering::SeqCst);
    let error = match service.flush().await {
        Err(error) => error,
        Ok(()) => panic!("selected empty flush error ignored"),
    };
    assert!(error.same_instance(&state.marker));
}
async fn seeded_wallet() -> Arc<jwallet::models::Wallet> {
    let owner = crate::support::users::UserFactory::create().await.unwrap();
    let wallet = owner.wallet().await.unwrap();
    wallet.save().await.unwrap();
    wallet
}
#[laravel::test(app=app)]
async fn selected_transaction_dispatch_error_occurs_before_native_commit_and_rolls_back(
    _app: laravel::Application,
) {
    let wallet = seeded_wallet().await;
    let state = laravel::resolve::<State>().await.unwrap();
    *state.wallet.lock().unwrap() = Some(wallet.clone());
    state.enabled.store(true, Ordering::SeqCst);
    state.fail_dispatch.store(true, Ordering::SeqCst);
    let error = match wallet.deposit(10, None, true).await {
        Err(error) => error,
        Ok(_) => panic!("selected dispatch error ignored"),
    };
    assert_eq!(error.kind(), ErrorKind::TransactionFailed);
    assert!(error.previous().unwrap().same_instance(&state.marker));
    assert_eq!(
        &*state.phases.lock().unwrap(),
        &[("tc".into(), true, "0".into(), "0".into())]
    );
    assert_eq!(
        jwallet::persistence::read_balance(&wallet).await.unwrap(),
        "0"
    );
    let tables = laravel::resolve::<jwallet::config::WalletTables>()
        .await
        .unwrap();
    assert_eq!(
        laravel::db::table(tables.physical(&tables.transaction))
            .count()
            .await
            .unwrap(),
        0
    );
}
#[laravel::test(app=app)]
async fn actual_balance_event_dispatch_follows_projection_and_one_money_flush_is_coalesced(
    _app: laravel::Application,
) {
    let wallet = seeded_wallet().await;
    let state = laravel::resolve::<State>().await.unwrap();
    *state.wallet.lock().unwrap() = Some(wallet.clone());
    state.enabled.store(true, Ordering::SeqCst);
    let connection = laravel::db::default_connection().unwrap();
    connection
        .transaction(async |_| {
            wallet.deposit(10, None, true).await.unwrap();
            wallet.deposit(5, None, true).await.unwrap();
            assert_eq!(state.phases.lock().unwrap().len(), 2);
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
    assert_eq!(
        &*state.phases.lock().unwrap(),
        &[
            ("tc".into(), true, "0".into(), "0".into()),
            ("tc".into(), true, "0".into(), "0".into()),
            ("bu".into(), false, "15".into(), "15".into())
        ]
    );
    assert_eq!(
        state
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|call| call.as_str() == "flush")
            .count(),
        1
    );
    assert_eq!(
        state
            .calls
            .lock()
            .unwrap()
            .iter()
            .filter(|call| call.as_str() == "forgot")
            .count(),
        1
    );
}
#[laravel::test(app=app)]
async fn manual_flush_inside_native_transaction_emits_only_actual_ready_events(
    _app: laravel::Application,
) {
    let service = laravel::resolve::<DispatcherService>().await.unwrap();
    let state = laravel::resolve::<State>().await.unwrap();
    laravel::db::default_connection()
        .unwrap()
        .transaction(async |_| {
            service
                .dispatch(AssembledEvent::new(Alpha { value: 1 }))
                .await
                .unwrap();
            service
                .dispatch(AssembledEvent::new(Beta { value: 10 }))
                .await
                .unwrap();
            service
                .dispatch(AssembledEvent::new(Alpha { value: 2 }))
                .await
                .unwrap();
            service.flush().await.unwrap();
            assert_eq!(&*state.delivered.lock().unwrap(), &["a:1", "a:2", "b:10"]);
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
}
