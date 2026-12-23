use super::*;
impl Wallet {
    pub(crate) fn set_holder(&self, holder: std::sync::Arc<dyn PayableModel>) {
        self.relations.lock().expect("wallet relation cache").holder = Some(Some(holder));
    }
}
