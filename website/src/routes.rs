use crate::examples::{self, Example};
use laravel::{prelude::*, view::Html};
use serde_json::{Value, json};

pub fn pages(router: &mut Router) {
    router.get("/", home);
    router.get("/jwallet.svg", async || {
        include_str!("../../docs/assets/jwallet.svg").with_header("content-type", "image/svg+xml")
    });
    router.get("/site.css", async || {
        include_str!("../resources/site.css").with_header("content-type", "text/css")
    });
    router.get("/site.js", async || {
        include_str!("../resources/site.js").with_header("content-type", "text/javascript")
    });
}

pub fn api(router: &mut Router) {
    router.post("/examples/{example}/{amount}", store);
}

async fn home() -> Html {
    Html::raw(
        include_str!("../resources/index.html")
            .replace("{{guide}}", include_str!("../resources/guide.html"))
            .replace("{{version}}", env!("CARGO_PKG_VERSION")),
    )
}

async fn store(Params((name, amount)): Params<(String, String)>) -> (StatusCode, Json<Value>) {
    static SLOTS: tokio::sync::Semaphore = tokio::sync::Semaphore::const_new(4);
    let Some(example) = Example::from_name(&name) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({"error":"Unknown example."})),
        );
    };
    if !example.accepts(&amount) {
        return (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(json!({"error":"Check the deposit amount for this example."})),
        );
    }
    let Ok(_permit) = SLOTS.try_acquire() else {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({"error":"The playground is busy. Try again shortly."})),
        );
    };
    match examples::run(example, &amount).await {
        Ok(result) => (StatusCode::OK, Json(result)),
        Err(error) => {
            eprintln!("Playground error: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({"error":"The example failed. Its temporary database was discarded."})),
            )
        }
    }
}
