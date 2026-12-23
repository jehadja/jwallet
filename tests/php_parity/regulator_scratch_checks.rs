//! Selected public scratch policies operate over real wallet/cache/SQL state.
use crate::support::users::UserFactory;
use jwallet::{
    Error, ErrorKind, ErrorOrigin, NumberInput,
    models::Wallet,
    regulator::{
        RegulatorService,
        scratch::{RegulatorScratch, ScratchContext},
    },
};
use std::sync::{Arc, Mutex};
#[derive(Clone, Debug, PartialEq)]
enum Call {
    Get,
    Sync(NumberInput),
    Increase(NumberInput),
    Forget,
}
#[derive(Default)]
struct Probe {
    calls: Mutex<Vec<Call>>,
    get: Option<Result<String, Error>>,
    sync: Option<Result<bool, Error>>,
    forget: Option<Result<bool, Error>>,
}
impl RegulatorScratch for Probe {
    fn get(&self, c: &ScratchContext) -> Result<String, Error> {
        self.calls.lock().unwrap().push(Call::Get);
        self.get.clone().unwrap_or_else(|| c.default_get())
    }
    fn sync(&self, c: &ScratchContext, v: NumberInput) -> Result<bool, Error> {
        self.calls.lock().unwrap().push(Call::Sync(v.clone()));
        self.sync.clone().unwrap_or_else(|| c.default_sync(v))
    }
    fn increase(&self, c: &ScratchContext, v: NumberInput) -> Result<String, Error> {
        self.calls.lock().unwrap().push(Call::Increase(v.clone()));
        c.default_increase(v)
    }
    fn forget(&self, c: &ScratchContext) -> Result<bool, Error> {
        self.calls.lock().unwrap().push(Call::Forget);
        self.forget.clone().unwrap_or_else(|| c.default_forget())
    }
}
fn marker() -> Error {
    Error::from_parts(
        ErrorKind::External,
        "retained scratch failure",
        "73",
        ErrorOrigin::External,
        None,
    )
}
async fn funded() -> Arc<Wallet> {
    let user = UserFactory::create().await.unwrap();
    let wallet = user.wallet().await.unwrap();
    wallet.deposit(100, None, true).await.unwrap();
    wallet
}
async fn selected(probe: Arc<Probe>) -> RegulatorService {
    (*laravel::resolve::<RegulatorService>().await.unwrap())
        .clone()
        .with_scratch(probe)
}
#[laravel::test(app=crate::support::create_app)]
async fn default_forwarding_keeps_real_delta_and_sql_deferred(_app: laravel::Application) {
    let w = funded().await;
    let p = Arc::new(Probe::default());
    let r = selected(p.clone()).await;
    assert_eq!(r.increase(&w, 10).await.unwrap(), "110");
    assert_eq!(r.diff(&w).unwrap(), "10");
    assert_eq!(jwallet::persistence::read_balance(&w).await.unwrap(), "100");
    assert!(
        p.calls
            .lock()
            .unwrap()
            .iter()
            .any(|v| matches!(v, Call::Increase(_)))
    );
}
#[laravel::test(app=crate::support::create_app)]
async fn selected_get_supplies_actual_diff_and_amount(_app: laravel::Application) {
    let w = funded().await;
    let p = Arc::new(Probe {
        get: Some(Ok("77".into())),
        ..Default::default()
    });
    let r = selected(p).await;
    assert_eq!(r.diff(&w).unwrap(), "77");
    assert_eq!(r.amount(&w).await.unwrap(), "177");
}
#[laravel::test(app=crate::support::create_app)]
async fn only_record_not_found_falls_back_to_zero(_app: laravel::Application) {
    let w = funded().await;
    let p = Arc::new(Probe {
        get: Some(Err(Error::missing_records(vec![w.uuid()]))),
        ..Default::default()
    });
    let r = selected(p).await;
    assert_eq!(r.diff(&w).unwrap(), "0");
    let error = marker();
    let p = Arc::new(Probe {
        get: Some(Err(error.clone())),
        ..Default::default()
    });
    let r = selected(p).await;
    assert!(r.diff(&w).unwrap_err().same_instance(&error));
}
#[laravel::test(app=crate::support::create_app)]
async fn selected_increase_observes_raw_negative_half_after_positive_delta(
    _app: laravel::Application,
) {
    let w = funded().await;
    let p = Arc::new(Probe::default());
    let r = selected(p.clone()).await;
    r.increase(&w, 10).await.unwrap();
    assert_eq!(r.increase(&w, -0.5).await.unwrap(), "110");
    let values = p
        .calls
        .lock()
        .unwrap()
        .iter()
        .filter_map(|c| {
            if let Call::Increase(v) = c {
                Some(v.clone())
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(values, vec![NumberInput::from(10), NumberInput::from(-0.5)]);
}
#[laravel::test(app=crate::support::create_app)]
async fn selected_sync_false_is_not_replaced_by_success(_app: laravel::Application) {
    let w = funded().await;
    let p = Arc::new(Probe {
        sync: Some(Ok(false)),
        ..Default::default()
    });
    let r = selected(p).await;
    assert!(!r.sync(&w, 200).await.unwrap());
    assert_eq!(jwallet::persistence::read_balance(&w).await.unwrap(), "100");
}
#[laravel::test(app=crate::support::create_app)]
async fn selected_sync_preserves_actual_error_identity(_app: laravel::Application) {
    let w = funded().await;
    let error = marker();
    let p = Arc::new(Probe {
        sync: Some(Err(error.clone())),
        ..Default::default()
    });
    let r = selected(p).await;
    assert!(r.sync(&w, 200).await.unwrap_err().same_instance(&error));
}
#[laravel::test(app=crate::support::create_app)]
async fn selected_forget_false_removes_participant_but_retains_scratch_delta(
    _app: laravel::Application,
) {
    let w = funded().await;
    let p = Arc::new(Probe {
        forget: Some(Ok(false)),
        ..Default::default()
    });
    let r = selected(p).await;
    r.increase(&w, 10).await.unwrap();
    assert!(!r.forget(&w).await.unwrap());
    assert_eq!(r.diff(&w).unwrap(), "10");
    r.committing().await.unwrap();
    assert_eq!(jwallet::persistence::read_balance(&w).await.unwrap(), "100");
}
#[laravel::test(app=crate::support::create_app)]
async fn selected_forget_error_is_retained_after_participant_removal(_app: laravel::Application) {
    let w = funded().await;
    let error = marker();
    let p = Arc::new(Probe {
        forget: Some(Err(error.clone())),
        ..Default::default()
    });
    let r = selected(p).await;
    r.increase(&w, 10).await.unwrap();
    assert!(r.forget(&w).await.unwrap_err().same_instance(&error));
    assert_eq!(r.diff(&w).unwrap(), "10");
    r.committing().await.unwrap();
    assert_eq!(jwallet::persistence::read_balance(&w).await.unwrap(), "100");
}
