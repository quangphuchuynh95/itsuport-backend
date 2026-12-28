//! Shared setup: the full app over a temporary database, with fake adapters and a clock that tests move.

mod chat;

use std::collections::VecDeque;
use std::sync::Arc;

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, header};
use http_body_util::BodyExt;
use itsuport_backend::state::{Adapters, AppState};
use itsuport_core::auth::{SESSION_COOKIE, secret_token};
use itsuport_core::clock::{Clock, FakeClock, SystemClock};
use itsuport_core::config::AppConfig;
use itsuport_core::db::{Db, new_id};
use itsuport_core::jobs::Worker;
use itsuport_core::mail::LogMailer;
use itsuport_core::storage::LocalStorage;
use itsuport_integrations::ai::FakeAi;
use serde_json::{Value, json};
use tower::ServiceExt;

pub use chat::ChatClient;

pub const ORIGIN: &str = "http://localhost:5173";
/// Every test user is a member of this project.
pub const PROJECT: &str = "project-main";
pub const EMPLOYEE: &[&str] = &["report.create", "report.view_own"];
pub const HANDLER: &[&str] = &[
    "ticket.view_all",
    "ticket.edit_fields",
    "ticket.change_status",
    "ticket.view_activity",
];

pub struct TestApp {
    pub state: AppState,
    pub router: Router,
    pub worker: Arc<Worker>,
    pub clock: Arc<FakeClock>,
    pub ai: Arc<FakeAi>,
    /// Removed with the test.
    pub folder: tempfile::TempDir,
}

/// A signed-in user.
#[derive(Debug, Clone)]
pub struct User {
    pub id: String,
    pub cookie: String,
}

impl TestApp {
    /// An app over an empty database, before `app migrate`.
    pub async fn unmigrated(change: impl FnOnce(&mut AppConfig)) -> anyhow::Result<Self> {
        let folder = tempfile::tempdir()?;
        let mut config = AppConfig::at(folder.path().join("app.db"));
        config.rate_limit.enabled = false;
        change(&mut config);
        let db = Db::open(&config.database).await?;
        let clock = Arc::new(FakeClock::new(SystemClock.now()));
        let ai = Arc::new(FakeAi::new());
        let adapters = Adapters {
            clock: clock.clone(),
            storage: Arc::new(LocalStorage::new(folder.path().join("files"))),
            mailer: Arc::new(LogMailer),
            ai: ai.clone(),
        };
        let state = AppState::new(config, db, adapters);
        Ok(Self {
            router: itsuport_backend::app::router(&state),
            worker: state.worker(),
            state,
            clock,
            ai,
            folder,
        })
    }

    pub async fn with(change: impl FnOnce(&mut AppConfig)) -> anyhow::Result<Self> {
        let app = Self::unmigrated(change).await?;
        itsuport_migration::up(app.state.db.writer()).await?;
        app.project(PROJECT, "main").await?;
        Ok(app)
    }

    pub async fn new() -> anyhow::Result<Self> {
        Self::with(|_| ()).await
    }

    /// Another project, without members.
    pub async fn project(&self, id: &str, key: &str) -> anyhow::Result<()> {
        sqlx::query("INSERT INTO projects VALUES (?1, ?2, ?2, '', '', 0, 1, ?3, ?3)")
            .bind(id)
            .bind(key)
            .bind(self.clock.now())
            .execute(self.state.db.writer())
            .await?;
        Ok(())
    }

    /// A new member of [`PROJECT`] whose role has exactly these permissions.
    pub async fn user(&self, permissions: &[&str]) -> anyhow::Result<User> {
        let (id, now) = (new_id(), self.clock.now());
        let mut tx = self.state.db.begin_write().await?;
        sqlx::query("INSERT INTO roles (id, name, created_at, updated_at) VALUES (?1, ?1, ?2, ?2)")
            .bind(&id)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        sqlx::query("INSERT INTO role_permissions SELECT ?, value FROM json_each(?)")
            .bind(&id)
            .bind(serde_json::to_string(permissions)?)
            .execute(&mut *tx)
            .await?;
        sqlx::query(
            "INSERT INTO users (id, email, display_name, role_id, state, created_at, updated_at)
             VALUES (?1, ?1 || '@example.com', 'User', ?1, 'active', ?2, ?2)",
        )
        .bind(&id)
        .bind(now)
        .execute(&mut *tx)
        .await?;
        sqlx::query("INSERT INTO project_members VALUES (?, ?, ?)")
            .bind(PROJECT)
            .bind(&id)
            .bind(now)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
        self.sign_in(&id).await
    }

    /// Another session of a user.
    pub async fn sign_in(&self, user_id: &str) -> anyhow::Result<User> {
        let (token, now) = (secret_token::generate(), self.clock.now());
        sqlx::query(
            "INSERT INTO sessions (id, user_id, token_hash, created_at, last_seen_at, expires_at)
             VALUES (?1, ?2, ?3, ?4, ?4, ?5)",
        )
        .bind(new_id())
        .bind(user_id)
        .bind(secret_token::sha256_hex(&token))
        .bind(now)
        .bind(now.plus(time::Duration::days(365)))
        .execute(self.state.db.writer())
        .await?;
        Ok(User {
            id: user_id.to_owned(),
            cookie: format!("{SESSION_COOKIE}={token}"),
        })
    }

    pub async fn send(&self, request: Request<Body>) -> anyhow::Result<(u16, Value)> {
        let response = self.router.clone().oneshot(request).await?;
        let status = response.status().as_u16();
        let body = response.into_body().collect().await?.to_bytes();
        Ok((status, serde_json::from_slice(&body).unwrap_or(Value::Null)))
    }

    /// Status and JSON body of a call from our own web page.
    pub async fn call(
        &self,
        method: Method,
        path: &str,
        user: Option<&User>,
        body: Value,
    ) -> anyhow::Result<(u16, Value)> {
        let mut request = Request::builder()
            .method(method)
            .uri(path)
            .header(header::ORIGIN, ORIGIN)
            .header(header::CONTENT_TYPE, "application/json")
            .header("idempotency-key", new_id());
        if let Some(user) = user {
            request = request.header(header::COOKIE, &user.cookie);
        }
        self.send(request.body(Body::from(body.to_string()))?).await
    }

    pub async fn get(&self, path: &str, user: Option<&User>) -> anyhow::Result<(u16, Value)> {
        self.call(Method::GET, path, user, Value::Null).await
    }

    /// Uploads a text file and answers its id or the error.
    pub async fn upload(&self, user: &User, conversation: &str, text: &str) -> anyhow::Result<(u16, Value)> {
        let part = |name: &str, content: &str| {
            format!("--xx\r\nContent-Disposition: form-data; name={name}\r\n\r\n{content}\r\n")
        };
        let body = format!(
            "{}{}--xx--\r\n",
            part("\"conversation_id\"", conversation),
            part("\"file\"; filename=\"app.log\"", text)
        );
        let request = Request::post("/api/v1/attachments")
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, &user.cookie)
            .header(header::CONTENT_TYPE, "multipart/form-data; boundary=xx")
            .body(Body::from(body))?;
        self.send(request).await
    }

    /// Runs jobs until none is due.
    pub async fn work(&self) -> anyhow::Result<()> {
        while self.worker.run_once().await? {}
        Ok(())
    }

    /// Runs every periodic job once.
    pub async fn work_schedule(&self) -> anyhow::Result<()> {
        self.worker.enqueue_schedule().await?;
        self.work().await
    }

    /// Starts a report and answers the conversation id.
    pub async fn conversation(&self, user: &User) -> anyhow::Result<String> {
        let request = json!({ "project_id": PROJECT });
        let (status, body) = self
            .call(Method::POST, "/api/v1/conversations", Some(user), request)
            .await?;
        anyhow::ensure!(status == 201, "{status} {body}");
        Ok(body["id"].as_str().unwrap_or_default().to_owned())
    }

    /// Serves the app on a local port and answers the address.
    pub async fn serve(&self) -> anyhow::Result<String> {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let address = listener.local_addr()?.to_string();
        tokio::spawn(axum::serve(listener, self.router.clone()).into_future());
        Ok(address)
    }

    /// Opens the chat and resumes after `last_seq`.
    pub async fn chat(&self, user: &User, conversation: &str, last_seq: i64) -> anyhow::Result<ChatClient> {
        let address = self.serve().await?;
        let mut client = ChatClient::connect(&address, user, conversation, ORIGIN).await?;
        client.resume(last_seq).await?;
        Ok(client)
    }

    /// The types of the durable events of a conversation, in order.
    pub async fn events(&self, conversation: &str) -> anyhow::Result<VecDeque<String>> {
        let query = "SELECT event ->> 'type' FROM conversation_events WHERE conversation_id = ? ORDER BY seq";
        let events: Vec<String> = sqlx::query_scalar(query)
            .bind(conversation)
            .fetch_all(self.state.db.reader())
            .await?;
        Ok(events.into())
    }
}

/// An extraction of the AI with these fields and nothing else known.
pub fn extraction(fields: Value) -> Value {
    let mut value = json!({
        "scope": "on_topic", "reply_language": "en", "title": "", "description": "", "area_id": null,
        "category_id": null, "priority_id": null, "impact": "", "environment": null, "reproduction_steps": [],
        "expected_behavior": null, "actual_behavior": null, "error_details": null, "attempted_solutions": [],
        "missing_information": [], "new_facts": null, "wants_human": false, "next_step": "ask",
        "questions": [],
    });
    if let (Value::Object(all), Value::Object(fields)) = (&mut value, fields) {
        all.extend(fields);
    }
    value
}
