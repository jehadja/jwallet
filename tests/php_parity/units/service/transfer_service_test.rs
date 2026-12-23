// Ported from bavix/laravel-wallet (MIT), commit 8d1b74ba3d24e98821fe4391633b7d910a91159a.
// Source: tests/Units/Service/TransferServiceTest.php.
// Five source constructor mocks have no calls/expectations in these status-only cases;
// the agreed Rust status use case receives the two relevant repository ports.
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use jwallet::Error;
use jwallet::transfer::{PurchaseRepository, TransferRepository, TransferService, TransferStatus};

#[derive(Default)]
struct TransferRepositorySpy {
    calls: Mutex<Vec<(TransferStatus, Vec<i64>)>>,
    updated: usize,
}

#[async_trait]
impl TransferRepository for TransferRepositorySpy {
    async fn update_status_by_ids(
        &self,
        status: TransferStatus,
        ids: &[i64],
    ) -> Result<usize, Error> {
        self.calls.lock().unwrap().push((status, ids.to_vec()));
        Ok(self.updated)
    }
}

#[derive(Default)]
struct PurchaseRepositorySpy {
    calls: Mutex<Vec<(TransferStatus, Vec<i64>)>>,
}

#[async_trait]
impl PurchaseRepository for PurchaseRepositorySpy {
    async fn update_status_by_transfer_ids(
        &self,
        status: TransferStatus,
        ids: &[i64],
    ) -> Result<usize, Error> {
        self.calls.lock().unwrap().push((status, ids.to_vec()));
        Ok(0)
    }
}

#[laravel::test(app = crate::support::create_app)]
async fn test_update_status_by_ids_returns_false_for_empty_ids(_app: laravel::Application) {
    let transfer_repository = Arc::new(TransferRepositorySpy::default());
    let purchase_repository = Arc::new(PurchaseRepositorySpy::default());
    let service = TransferService::new(transfer_repository.clone(), purchase_repository.clone());

    assert!(
        !service
            .update_status_by_ids(TransferStatus::Refund, &[])
            .await
            .unwrap()
    );
    assert!(transfer_repository.calls.lock().unwrap().is_empty());
    assert!(purchase_repository.calls.lock().unwrap().is_empty());
}

#[laravel::test(app = crate::support::create_app)]
async fn test_update_status_by_ids_returns_false_when_transfer_count_mismatch(
    _app: laravel::Application,
) {
    let transfer_repository = Arc::new(TransferRepositorySpy {
        calls: Mutex::new(vec![]),
        updated: 1,
    });
    let purchase_repository = Arc::new(PurchaseRepositorySpy::default());
    let service = TransferService::new(transfer_repository.clone(), purchase_repository.clone());

    assert!(
        !service
            .update_status_by_ids(TransferStatus::Refund, &[1, 2])
            .await
            .unwrap()
    );
    assert_eq!(
        *transfer_repository.calls.lock().unwrap(),
        vec![(TransferStatus::Refund, vec![1, 2])]
    );
    assert!(purchase_repository.calls.lock().unwrap().is_empty());
}
