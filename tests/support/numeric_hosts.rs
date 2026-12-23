//! Real source configuration hosts; arithmetic stays in the package service.

pub fn create_scale_two_app() -> laravel::Application {
    super::app_builder()
        .with_services(|services| {
            services.instance(jwallet::config::WalletMathConfig { scale: 2 });
        })
        .create()
}
