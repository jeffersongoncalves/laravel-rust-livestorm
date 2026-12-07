use laravel::config::Env;
use laravel::http::client;
use laravel::testing::prelude::*;
use laravel_rust_livestorm::{Livestorm, LivestormConfig, LivestormError, Page};
use serde_json::{Value, json};

fn livestorm() -> Livestorm {
    Livestorm::new(LivestormConfig {
        api_token: "tok".into(),
        ..LivestormConfig::default()
    })
}

fn app() -> Application {
    Application::configure()
        .replace_env(Env::default())
        .create()
}

#[tokio::test]
async fn calls_the_api() {
    app()
        .scope(async || {
            let http = client::fake()
                .with("*/events?*", json!({ "data": [{ "id": "e1" }, { "id": "e2" }], "meta": {} }))
                .with("*", json!({ "data": { "id": "p1", "type": "people" } }));
            let livestorm = livestorm();
            let events = livestorm.events(Some("Demo"), Page::default()).await?;
            assert_eq!(events.len(), 2);
            let person = livestorm.register_to_session("s1", "ann@acme.com", Some("Ann"), None).await?;
            assert_eq!(person["id"], "p1");
            livestorm.unregister_from_session("s1", "ann@acme.com").await?;

            let sent = http.sent();
            assert_eq!(
                sent[0].url(),
                "https://api.livestorm.co/v1/events?page%5Bnumber%5D=1&page%5Bsize%5D=25&filter%5Btitle%5D=Demo"
            );
            assert_eq!(sent[0].header("authorization"), Some("Bearer tok"));
            assert_eq!(sent[1].header("content-type"), Some("application/vnd.api+json"));
            assert_eq!(
                sent[1].json::<Value>().unwrap(),
                json!({ "data": { "type": "people", "attributes": { "fields": { "email": "ann@acme.com", "first_name": "Ann" } } } })
            );
            assert_eq!(sent[2].method(), "DELETE");
            assert_eq!(sent[2].url(), "https://api.livestorm.co/v1/sessions/s1/people?filter%5Bemail%5D=ann%40acme.com");
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
}

#[tokio::test]
async fn errors() {
    app()
        .scope(async || {
            let _http = client::fake()
                .with("*/ping", client::response().status(401))
                .with(
                    "*",
                    client::response().status(404).json(json!({ "errors": [{ "title": "Not Found", "detail": "Event not found" }] })),
                );
            let livestorm = livestorm();
            assert!(matches!(livestorm.ping().await, Err(LivestormError::Authentication)));
            match livestorm.event("nope").await {
                Err(LivestormError::Api { status, message, .. }) => {
                    assert_eq!((status, message.as_str()), (404, "Event not found"));
                }
                other => panic!("{other:?}"),
            }
            Ok::<(), laravel::Error>(())
        })
        .await
        .unwrap();
}
