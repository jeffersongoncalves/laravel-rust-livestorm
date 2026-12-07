//! Livestorm API v1 client for Laravel for Rust: organization, events, sessions, registrations,
//! people, chat messages, questions, recordings and webhooks (JSON:API).

use std::fmt;
use std::time::Duration;

use laravel::config::{Config, Env};
use laravel::container::Registrar;
use laravel::foundation::ServiceProvider;
use laravel::http::client::{self, PendingRequest};
use serde_json::{Map, Value, json};

const JSON_API: &str = "application/vnd.api+json";

/// Package config, read from `LIVESTORM_*` env vars.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LivestormConfig {
    /// `LIVESTORM_API_TOKEN`.
    pub api_token: String,
    /// `LIVESTORM_BASE_URL`, default `https://api.livestorm.co/v1`.
    pub base_url: String,
    /// `LIVESTORM_TIMEOUT` (seconds), default 8.
    pub timeout: Duration,
}

impl Default for LivestormConfig {
    fn default() -> Self {
        Self {
            api_token: String::new(),
            base_url: "https://api.livestorm.co/v1".into(),
            timeout: Duration::from_secs(8),
        }
    }
}

/// A failed call.
#[derive(Debug)]
pub enum LivestormError {
    /// Livestorm answered 401: check `LIVESTORM_API_TOKEN`.
    Authentication,
    /// Livestorm refused the call: its first error's `title`/`detail` (or `message`), the HTTP
    /// status and the whole body.
    Api {
        status: u16,
        message: String,
        body: Value,
    },
    Http(client::Error),
}

impl fmt::Display for LivestormError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Authentication => f.write_str(
                "Livestorm API authentication failed. Check the LIVESTORM_API_TOKEN credential.",
            ),
            Self::Api { message, .. } => f.write_str(message),
            Self::Http(error) => write!(f, "Livestorm request failed: {error}"),
        }
    }
}

impl std::error::Error for LivestormError {}

pub type Result<T> = std::result::Result<T, LivestormError>;

/// JSON:API paging (`page[number]`, `page[size]`); default page 1 of 25.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Page {
    pub number: u32,
    pub size: u32,
}

impl Default for Page {
    fn default() -> Self {
        Self {
            number: 1,
            size: 25,
        }
    }
}

impl Page {
    fn query(self) -> Vec<(&'static str, String)> {
        vec![
            ("page[number]", self.number.to_string()),
            ("page[size]", self.size.to_string()),
        ]
    }
}

/// The `data` member when there is one, else the whole document.
fn data(mut body: Value) -> Value {
    match body.get_mut("data").map(Value::take) {
        Some(data @ (Value::Object(_) | Value::Array(_))) => data,
        _ => body,
    }
}

fn list(body: Value) -> Vec<Value> {
    match data(body) {
        Value::Array(items) => items,
        Value::Object(map) => map.into_iter().map(|(_, v)| v).collect(),
        _ => Vec::new(),
    }
}

fn attributes(pairs: &[(&str, Option<&str>)]) -> Map<String, Value> {
    pairs
        .iter()
        .filter_map(|(k, v)| Some(((*k).to_owned(), json!((*v)?))))
        .collect()
}

/// Livestorm API v1 client.
#[derive(Debug, Clone, Default)]
pub struct Livestorm {
    config: LivestormConfig,
}

#[allow(clippy::missing_errors_doc)]
impl Livestorm {
    #[must_use]
    pub fn new(config: LivestormConfig) -> Self {
        Self { config }
    }

    /// Any call; returns the whole JSON:API document.
    pub async fn request(
        &self,
        method: &str,
        path: &str,
        query: Vec<(&str, String)>,
        body: Option<Value>,
    ) -> Result<Value> {
        let http = PendingRequest::new()
            .base_url(self.config.base_url.trim_end_matches('/'))
            .timeout(self.config.timeout)
            .header("Authorization", format!("Bearer {}", self.config.api_token))
            .header("Accept", JSON_API);
        let mut request = match method {
            "POST" => http.post(path),
            "PATCH" => http.patch(path),
            "DELETE" => http.delete(path),
            _ => http.get(path),
        }
        .query(query);
        if let Some(body) = body {
            request = request.body(body.to_string(), JSON_API);
        }
        let response = request.send().await.map_err(LivestormError::Http)?;
        let status = response.status().as_u16();
        if status == 401 {
            return Err(LivestormError::Authentication);
        }
        let body: Value = response.json().unwrap_or(Value::Null);
        if response.failed() {
            let error = &body["errors"][0];
            let message = error["detail"]
                .as_str()
                .or_else(|| error["title"].as_str())
                .or_else(|| body["message"].as_str())
                .map_or_else(
                    || format!("Livestorm API error (HTTP {status})."),
                    str::to_owned,
                );
            return Err(LivestormError::Api {
                status,
                message,
                body,
            });
        }
        Ok(body)
    }

    async fn one(&self, path: &str) -> Result<Value> {
        self.request("GET", path, Vec::new(), None).await.map(data)
    }

    async fn many(&self, path: &str, query: Vec<(&str, String)>) -> Result<Vec<Value>> {
        self.request("GET", path, query, None).await.map(list)
    }

    async fn write(&self, method: &str, path: &str, body: Value) -> Result<Value> {
        self.request(method, path, Vec::new(), Some(body))
            .await
            .map(data)
    }

    async fn remove(&self, path: &str, query: Vec<(&str, String)>) -> Result<()> {
        self.request("DELETE", path, query, None).await.map(drop)
    }

    pub async fn ping(&self) -> Result<Value> {
        self.one("/ping").await
    }

    pub async fn organization(&self) -> Result<Value> {
        self.one("/organization").await
    }

    /// Events, optionally filtered by title.
    pub async fn events(&self, title: Option<&str>, page: Page) -> Result<Vec<Value>> {
        let mut query = page.query();
        if let Some(title) = title {
            query.push(("filter[title]", title.to_owned()));
        }
        self.many("/events", query).await
    }

    pub async fn event(&self, id: &str) -> Result<Value> {
        self.one(&format!("/events/{id}")).await
    }

    /// `estimated_duration` in minutes.
    pub async fn create_event(
        &self,
        title: &str,
        slug: Option<&str>,
        description: Option<&str>,
        estimated_duration: Option<u32>,
    ) -> Result<Value> {
        let mut attrs = attributes(&[
            ("title", Some(title)),
            ("slug", slug),
            ("description", description),
        ]);
        if let Some(minutes) = estimated_duration {
            attrs.insert("estimated_duration".into(), json!(minutes));
        }
        self.write(
            "POST",
            "/events",
            json!({ "data": { "type": "events", "attributes": attrs } }),
        )
        .await
    }

    pub async fn update_event(
        &self,
        id: &str,
        title: Option<&str>,
        description: Option<&str>,
        slug: Option<&str>,
    ) -> Result<Value> {
        let attrs = attributes(&[
            ("title", title),
            ("description", description),
            ("slug", slug),
        ]);
        self.write(
            "PATCH",
            &format!("/events/{id}"),
            json!({ "data": { "type": "events", "id": id, "attributes": attrs } }),
        )
        .await
    }

    pub async fn delete_event(&self, id: &str) -> Result<()> {
        self.remove(&format!("/events/{id}"), Vec::new()).await
    }

    pub async fn event_people(&self, id: &str, page: Page) -> Result<Vec<Value>> {
        self.many(&format!("/events/{id}/people"), page.query())
            .await
    }

    pub async fn sessions(&self, page: Page) -> Result<Vec<Value>> {
        self.many("/sessions", page.query()).await
    }

    pub async fn session(&self, id: &str) -> Result<Value> {
        self.one(&format!("/sessions/{id}")).await
    }

    /// `estimated_started_at`: ISO 8601; `timezone`: IANA name.
    pub async fn create_session(
        &self,
        event_id: &str,
        estimated_started_at: Option<&str>,
        timezone: Option<&str>,
    ) -> Result<Value> {
        let attrs = attributes(&[
            ("estimated_started_at", estimated_started_at),
            ("timezone", timezone),
        ]);
        self.write(
            "POST",
            &format!("/events/{event_id}/sessions"),
            json!({ "data": { "type": "sessions", "attributes": attrs } }),
        )
        .await
    }

    pub async fn delete_session(&self, id: &str) -> Result<()> {
        self.remove(&format!("/sessions/{id}"), Vec::new()).await
    }

    pub async fn session_people(&self, id: &str, page: Page) -> Result<Vec<Value>> {
        self.many(&format!("/sessions/{id}/people"), page.query())
            .await
    }

    pub async fn register_to_session(
        &self,
        id: &str,
        email: &str,
        first_name: Option<&str>,
        last_name: Option<&str>,
    ) -> Result<Value> {
        let fields = attributes(&[
            ("email", Some(email)),
            ("first_name", first_name),
            ("last_name", last_name),
        ]);
        self.write(
            "POST",
            &format!("/sessions/{id}/people"),
            json!({ "data": { "type": "people", "attributes": { "fields": fields } } }),
        )
        .await
    }

    pub async fn unregister_from_session(&self, id: &str, email: &str) -> Result<()> {
        self.remove(
            &format!("/sessions/{id}/people"),
            vec![("filter[email]", email.to_owned())],
        )
        .await
    }

    pub async fn session_chat_messages(&self, id: &str, page: Page) -> Result<Vec<Value>> {
        self.many(&format!("/sessions/{id}/chat-messages"), page.query())
            .await
    }

    pub async fn session_questions(&self, id: &str, page: Page) -> Result<Vec<Value>> {
        self.many(&format!("/sessions/{id}/questions"), page.query())
            .await
    }

    pub async fn session_recordings(&self, id: &str) -> Result<Vec<Value>> {
        self.many(&format!("/sessions/{id}/recordings"), Vec::new())
            .await
    }

    /// People, optionally filtered by email.
    pub async fn people(&self, email: Option<&str>, page: Page) -> Result<Vec<Value>> {
        let mut query = page.query();
        if let Some(email) = email {
            query.push(("filter[email]", email.to_owned()));
        }
        self.many("/people", query).await
    }

    pub async fn person(&self, id: &str) -> Result<Value> {
        self.one(&format!("/people/{id}")).await
    }

    pub async fn webhooks(&self) -> Result<Vec<Value>> {
        self.many("/webhooks", Vec::new()).await
    }

    /// `event`: `attendance`, `registration`, `session.started`, ...
    pub async fn create_webhook(&self, url: &str, event: &str) -> Result<Value> {
        self.write(
            "POST",
            "/webhooks",
            json!({ "data": { "type": "webhooks", "attributes": { "target_url": url, "event_name": event } } }),
        )
        .await
    }

    pub async fn delete_webhook(&self, id: &str) -> Result<()> {
        self.remove(&format!("/webhooks/{id}"), Vec::new()).await
    }
}

/// Reads `LIVESTORM_*` and registers a shared [`Livestorm`] (`Inject<Livestorm>`).
pub struct LivestormServiceProvider;

impl ServiceProvider for LivestormServiceProvider {
    fn config(&self, config: &mut Config, env: &Env) {
        let defaults = LivestormConfig::default();
        config.set(LivestormConfig {
            api_token: env.get("LIVESTORM_API_TOKEN").unwrap_or_default(),
            base_url: env
                .get::<String>("LIVESTORM_BASE_URL")
                .filter(|v| !v.is_empty())
                .unwrap_or(defaults.base_url),
            timeout: env
                .get::<u64>("LIVESTORM_TIMEOUT")
                .map_or(defaults.timeout, Duration::from_secs),
        });
    }

    fn register(&self, app: &mut Registrar) {
        let config = app.config().section::<LivestormConfig>().clone();
        app.instance(Livestorm::new(config));
    }
}
