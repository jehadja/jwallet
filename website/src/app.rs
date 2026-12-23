use laravel::{
    Application,
    config::Env,
    crypt::{Cipher, Encrypter},
    foundation::ApplicationBuilder,
};

pub(crate) fn configure() -> ApplicationBuilder {
    Application::configure()
        .replace_env(Env::from_iter([
            ("APP_ENV", "local"),
            ("APP_DEBUG", "false"),
            ("APP_URL", "http://127.0.0.1:8741"),
            ("DB_CONNECTION", "sqlite"),
            ("DATABASE_URL", "sqlite::memory:"),
            ("DB_MAX_CONNECTIONS", "1"),
            ("CACHE_STORE", "memory"),
            ("SESSION_DRIVER", "memory"),
            ("OTEL_SDK_DISABLED", "true"),
        ]))
        .with_env("APP_KEY", Encrypter::generate_key(Cipher::Aes256Cbc))
        .with_providers(|providers| {
            providers.add(jwallet::JwalletServiceProvider);
        })
}

pub fn create() -> Application {
    configure()
        .with_routing(|router, _| {
            router.routes(crate::routes::pages).api(crate::routes::api);
        })
        .create()
}
