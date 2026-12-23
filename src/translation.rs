//! Package error messages and replaceable host translation.
use crate::Error;
use std::sync::{Arc, RwLock};
mod catalog;

/// A host may resolve messages from its own locale/context or translation store.
pub trait Translator: Send + Sync {
    fn get(&self, key: &str) -> Result<String, Error>;
}
#[derive(Clone)]
pub struct LocaleConfig {
    inner: Arc<RwLock<Locales>>,
}
struct Locales {
    primary: String,
    fallback: String,
}
impl Default for LocaleConfig {
    fn default() -> Self {
        Self::new("en", "en")
    }
}
impl LocaleConfig {
    pub fn new(primary: impl Into<String>, fallback: impl Into<String>) -> Self {
        Self {
            inner: Arc::new(RwLock::new(Locales {
                primary: primary.into(),
                fallback: fallback.into(),
            })),
        }
    }
    pub fn set_locale(&self, locale: impl Into<String>) {
        let locale = locale.into();
        self.inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .primary = locale;
    }
    pub fn set_fallback_locale(&self, locale: impl Into<String>) {
        let locale = locale.into();
        self.inner
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .fallback = locale;
    }
    pub fn locale(&self) -> String {
        self.inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .primary
            .clone()
    }
}
#[derive(Default)]
pub struct CatalogTranslator {
    locale: LocaleConfig,
}
impl CatalogTranslator {
    pub fn new(locale: LocaleConfig) -> Self {
        Self { locale }
    }
}
impl Translator for CatalogTranslator {
    fn get(&self, key: &str) -> Result<String, Error> {
        let Some(short) = key.strip_prefix("wallet::errors.") else {
            return Ok(key.to_owned());
        };
        let locale = self
            .locale
            .inner
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Ok(catalog::lookup(&locale.primary, short)
            .or_else(|| catalog::lookup(&locale.fallback, short))
            .unwrap_or(key)
            .to_owned())
    }
}
