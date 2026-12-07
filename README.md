![Laravel Rust Livestorm](banners/laravel-rust-livestorm.png)

# Laravel Rust Livestorm

[![Release](https://img.shields.io/github/v/release/jeffersongoncalves/laravel-rust-livestorm?style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-livestorm/releases)
[![Tests](https://img.shields.io/github/actions/workflow/status/jeffersongoncalves/laravel-rust-livestorm/tests.yml?branch=main&label=tests&style=flat-square)](https://github.com/jeffersongoncalves/laravel-rust-livestorm/actions/workflows/tests.yml)
[![License](https://img.shields.io/github/license/jeffersongoncalves/laravel-rust-livestorm?style=flat-square)](LICENSE.md)

[Livestorm](https://livestorm.co/) API v1 client for [Laravel for Rust](https://laravel.com/rust): organization, events, sessions, registrations, people, chat messages, questions, recordings and webhooks.

Rust port of [jeffersongoncalves/laravel-livestorm](https://github.com/jeffersongoncalves/laravel-livestorm). The PHP package logs and returns `null`, `[]` or `false` on failure and throws only on 401; here every failure is an `Err`, with `LivestormError::Authentication` for 401.

> Laravel for Rust is in beta (0.x). This crate follows it and may break with it until 1.0.

## Installation

```toml
[dependencies]
laravel-rust-livestorm = { git = "https://github.com/jeffersongoncalves/laravel-rust-livestorm" }
```

```rust
providers.add(laravel_rust_livestorm::LivestormServiceProvider);
```

| Env | Default | |
|---|---|---|
| `LIVESTORM_API_TOKEN` | empty | API token |
| `LIVESTORM_BASE_URL` | `https://api.livestorm.co/v1` | |
| `LIVESTORM_TIMEOUT` | `8` | Seconds |

## Usage

```rust
use laravel::container::Inject;
use laravel_rust_livestorm::{Livestorm, Page};

async fn webinar(livestorm: Inject<Livestorm>) -> laravel::Result<()> {
    let event = livestorm.create_event("Product demo", None, Some("Monthly demo"), Some(45)).await?;
    let event_id = event["id"].as_str().unwrap_or_default();
    let session = livestorm.create_session(event_id, Some("2026-12-15T15:00:00Z"), Some("America/Sao_Paulo")).await?;
    let session_id = session["id"].as_str().unwrap_or_default();
    livestorm.register_to_session(session_id, "ann@acme.com", Some("Ann"), None).await?;
    let questions = livestorm.session_questions(session_id, Page::default()).await?;
    Ok(())
}
```

| Call | |
|---|---|
| `ping()`, `organization()` | |
| `events(title, page)`, `event(id)`, `create_event`, `update_event`, `delete_event`, `event_people(id, page)` | |
| `sessions(page)`, `session(id)`, `create_session(event, starts_at, tz)`, `delete_session(id)` | |
| `session_people`, `register_to_session(id, email, first, last)`, `unregister_from_session(id, email)` | |
| `session_chat_messages`, `session_questions`, `session_recordings` | |
| `people(email, page)`, `person(id)` | |
| `webhooks()`, `create_webhook(url, event)`, `delete_webhook(id)` | |

Single resources come back as the JSON:API `data` object, lists as `Vec<Value>` (page 1 of 25 by default), deletes as `()`. `request(method, path, query, body)` reaches any other endpoint.

## Errors

`Result<_, LivestormError>`: `Authentication` (401), `Api { status, message, body }`, `Http(..)`.

## Testing

```bash
cargo test
```

## License

The MIT License (MIT). See [LICENSE](LICENSE.md).
