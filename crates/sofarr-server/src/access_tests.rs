//! Provider access in the web UI (spec ui-api-keys): saving with a check, the file's
//! precedence, removal, showing in full, errors, and using a saved access at once.

use std::{
    net::SocketAddr,
    sync::{Arc, Mutex},
};

use axum::{
    Json, Router,
    extract::{Query, State},
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use reqwest::Method;
use serde_json::{Value, json};

use crate::{
    access::Provider,
    app::App,
    test_secret::secret,
    testkit::{Http, Library, app},
};

/// A key the fake providers accept, refuse, or answer with a server error.
fn good() -> String {
    format!("g{}", secret())
}
fn bad() -> String {
    format!("b{}", secret())
}
fn down() -> String {
    format!("d{}", secret())
}

/// Every key the fake providers were asked with.
type Seen = Arc<Mutex<Vec<String>>>;

fn answer(seen: &Seen, key: &str) -> Response {
    seen.lock().expect("seen").push(key.to_owned());
    match key.chars().next() {
        Some('g') => Json(json!({ "data": { "token": "t" }, "token": "t" })).into_response(),
        Some('b') => StatusCode::UNAUTHORIZED.into_response(),
        _ => StatusCode::SERVICE_UNAVAILABLE.into_response(),
    }
}

async fn tmdb(
    State(seen): State<Seen>,
    Query(query): Query<std::collections::HashMap<String, String>>,
) -> Response {
    answer(&seen, query.get("api_key").map_or("", String::as_str))
}

async fn tvdb(State(seen): State<Seen>, Json(body): Json<Value>) -> Response {
    let key = body["apikey"].as_str().unwrap_or_default().to_owned();
    if let Some(pin) = body["pin"].as_str() {
        seen.lock().expect("seen").push(format!("pin:{pin}"));
    }
    answer(&seen, &key)
}

async fn opensubtitles(State(seen): State<Seen>, headers: HeaderMap) -> Response {
    let key = headers
        .get("Api-Key")
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default()
        .to_owned();
    answer(&seen, &key)
}

async fn providers() -> (Seen, SocketAddr) {
    let seen: Seen = Arc::default();
    let router = Router::new()
        .route("/3/configuration", get(tmdb))
        .route("/tvdb/login", post(tvdb))
        .route("/os/login", post(opensubtitles))
        .with_state(Arc::clone(&seen));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind");
    let addr = listener.local_addr().expect("addr");
    tokio::spawn(async move { axum::serve(listener, router).await });
    (seen, addr)
}

async fn app_with(addr: SocketAddr, toml: &str) -> App {
    let mut app = app(Library::Movies, toml).await;
    app.tmdb_api = format!("http://{addr}/3");
    app.tvdb_api = format!("http://{addr}/tvdb");
    app.opensubtitles_api = format!("http://{addr}/os");
    app
}

async fn start(toml: &str) -> (Http, Seen) {
    let (seen, addr) = providers().await;
    (Http::start(app_with(addr, toml).await).await, seen)
}

fn provider<'a>(page: &'a Value, name: &str) -> &'a Value {
    page["providers"]
        .as_array()
        .expect("providers")
        .iter()
        .find(|p| p["provider"] == name)
        .expect("provider")
}

async fn put(http: &Http, name: &str, body: Value) -> (StatusCode, Value) {
    http.send(
        Method::PUT,
        &format!("/api/settings/access/{name}"),
        Some(body),
    )
    .await
}

#[tokio::test]
async fn a_valid_access_is_stored_and_used_at_once() {
    // AC-01, AC-02, AC-03.
    let (http, seen) = start("").await;
    let (_, page) = http.get("/api/settings/access").await;
    let tmdb = provider(&page, "tmdb");
    assert_eq!(tmdb["source"], "none");
    assert_eq!(tmdb["api_key"], json!({ "set": false, "ending": null }));
    assert!(crate::metadata::tmdb(&http.app).is_err());
    assert!(!crate::status::Job::ImportLists.has_access(&http.app));

    let key = good();
    let (status, answer) = put(&http, "tmdb", json!({ "api_key": format!("  {key} ") })).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["message"], "gültig");
    assert_eq!(answer["access"]["source"], "ui");
    assert_eq!(answer["access"]["check"], "valid");
    assert!(answer["access"]["checked_at"].is_string());
    let ending = format!("…{}", &key[key.len() - 4..]);
    assert_eq!(
        answer["access"]["api_key"],
        json!({ "set": true, "ending": ending })
    );
    assert_eq!(
        seen.lock().expect("seen").last(),
        Some(&key),
        "checked trimmed"
    );
    // In use at once, without a restart.
    assert!(crate::metadata::tmdb(&http.app).is_ok());
    assert!(crate::status::Job::ImportLists.has_access(&http.app));
    let (_, discover) = http.get("/api/discover/status").await;
    assert_eq!(discover["available"], true, "{discover}");
    // TVDB for the series refresh and OpenSubtitles for the subtitle search, the same way.
    assert!(crate::metadata::tvdb(&http.app).is_none());
    put(&http, "tvdb", json!({ "api_key": good() })).await;
    assert!(crate::metadata::tvdb(&http.app).is_some());
    assert!(crate::subtitles::off_reason(&http.app).is_some());
    assert!(!crate::status::Job::Subtitles.has_access(&http.app));
    put(
        &http,
        "opensubtitles",
        json!({ "api_key": good(), "username": "anna", "password": secret() }),
    )
    .await;
    assert_eq!(crate::subtitles::off_reason(&http.app), None);
    assert!(crate::status::Job::Subtitles.has_access(&http.app));
    // Stored for the next start.
    let stored = http
        .app
        .db
        .setting("access_tmdb")
        .await
        .expect("db")
        .expect("stored");
    assert_eq!(stored["access"]["api_key"], json!(key));
}

#[tokio::test]
async fn a_refused_access_is_not_stored_and_an_unreachable_one_is() {
    // AC-02.
    let (http, _) = start("").await;
    let first = good();
    put(&http, "tvdb", json!({ "api_key": first, "pin": "1234" })).await;
    let (status, answer) = put(&http, "tvdb", json!({ "api_key": bad() })).await;
    assert_eq!(status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(answer["error"], "Zugang abgelehnt – nicht gespeichert");
    let effective = http.app.effective_access(Provider::Tvdb).expect("kept");
    assert_eq!(effective.api_key, first, "the previous access stays");
    assert_eq!(effective.pin.as_deref(), Some("1234"));
    let (_, page) = http.get("/api/settings/access").await;
    assert_eq!(
        provider(&page, "tvdb")["check"],
        "valid",
        "last check unchanged"
    );

    let unreachable = down();
    let (status, answer) = put(&http, "tvdb", json!({ "api_key": unreachable })).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        answer["message"],
        "Dienst nicht erreichbar – gespeichert, aber nicht geprüft"
    );
    assert_eq!(answer["access"]["check"], "unreachable");
    let effective = http.app.effective_access(Provider::Tvdb).expect("saved");
    assert_eq!(effective.api_key, unreachable);
    assert_eq!(
        effective.pin.as_deref(),
        Some("1234"),
        "an empty PIN keeps the stored one"
    );
}

#[tokio::test]
async fn empty_secrets_keep_stored_values_and_the_pin_has_its_own_removal() {
    // AC-02, edge cases.
    let (http, seen) = start("").await;
    let (key, password) = (good(), secret());
    let (status, _) = put(
        &http,
        "opensubtitles",
        json!({ "api_key": key, "username": "anna", "password": password }),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        http.app.opensubtitles().is_some(),
        "the subtitle client is built at once"
    );
    let (status, answer) = put(
        &http,
        "opensubtitles",
        json!({ "api_key": "", "username": "berta", "password": "  " }),
    )
    .await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    assert_eq!(answer["access"]["username"], "berta");
    let effective = http
        .app
        .effective_access(Provider::Opensubtitles)
        .expect("saved");
    assert_eq!(
        (effective.api_key, effective.password),
        (key, Some(password))
    );

    put(&http, "tvdb", json!({ "api_key": good(), "pin": "4711" })).await;
    let (_, answer) = put(&http, "tvdb", json!({ "remove_pin": true })).await;
    assert_eq!(answer["access"]["pin"]["set"], false);
    assert!(
        !seen
            .lock()
            .expect("seen")
            .iter()
            .filter(|s| s.starts_with("pin:"))
            .nth(1)
            .is_some(),
        "the second check went without the PIN"
    );
}

#[tokio::test]
async fn a_file_section_wins_and_is_locked() {
    // AC-04.
    let file_key = good();
    let toml = format!("[tmdb]\napi_key = \"{file_key}\"\n");
    let (seen, addr) = providers().await;
    let app = app_with(addr, &toml).await;
    // An access saved before, while the file had no section.
    let saved = good();
    app.db
        .put_setting(
            "access_tmdb",
            &json!({ "access": { "api_key": saved }, "check": { "result": "valid", "at": "2026-12-01T00:00:00Z" } }),
        )
        .await
        .expect("store");
    app.load_access().await.expect("load");
    let http = Http::start(app).await;
    let (_, page) = http.get("/api/settings/access").await;
    let tmdb = provider(&page, "tmdb");
    assert_eq!(tmdb["source"], "toml");
    assert_eq!(
        tmdb["check"],
        Value::Null,
        "the saved access's check is not the file's"
    );
    assert_eq!(
        http.app
            .effective_access(Provider::Tmdb)
            .expect("file")
            .api_key,
        file_key
    );
    for (method, path, body) in [
        (
            Method::PUT,
            "/api/settings/access/tmdb",
            Some(json!({ "api_key": good() })),
        ),
        (Method::DELETE, "/api/settings/access/tmdb", None),
        (
            Method::POST,
            "/api/settings/access/tmdb/reveal",
            Some(json!({ "field": "api_key" })),
        ),
    ] {
        let (status, answer) = http.send(method, path, body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{path}");
        assert!(
            answer["error"]
                .as_str()
                .is_some_and(|e| e.contains("sofarr.toml")),
            "{answer}"
        );
    }
    assert!(
        seen.lock().expect("seen").is_empty(),
        "no provider was asked"
    );
    assert!(
        http.app
            .db
            .setting("access_tmdb")
            .await
            .expect("db")
            .is_some(),
        "the saved access stays stored"
    );

    // Without the section (after a restart) the saved access is effective again.
    let (_, addr) = providers().await;
    let without = app_with(addr, "").await;
    let db = http.app.db.clone();
    let again = App::with_db(without.config, db).expect("app");
    again.load_access().await.expect("load");
    assert_eq!(
        again
            .effective_access(Provider::Tmdb)
            .expect("saved")
            .api_key,
        saved
    );
}

#[tokio::test]
async fn a_removed_access_is_gone_at_once() {
    // AC-05.
    let (http, _) = start("").await;
    put(&http, "tmdb", json!({ "api_key": good() })).await;
    let (status, answer) = http
        .send(Method::DELETE, "/api/settings/access/tmdb", None)
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(answer["access"]["source"], "none");
    assert_eq!(answer["access"]["check"], Value::Null);
    assert!(crate::metadata::tmdb(&http.app).is_err());
    assert!(
        http.app
            .db
            .setting("access_tmdb")
            .await
            .expect("db")
            .is_none()
    );
    let (_, discover) = http.get("/api/discover/status").await;
    assert_eq!(discover["available"], false);

    put(
        &http,
        "opensubtitles",
        json!({ "api_key": good(), "username": "anna", "password": secret() }),
    )
    .await;
    http.send(Method::DELETE, "/api/settings/access/opensubtitles", None)
        .await;
    assert!(http.app.opensubtitles().is_none());
}

#[tokio::test]
async fn only_the_reveal_carries_a_secret() {
    // AC-06.
    let (http, _) = start("").await;
    let (key, pin) = (good(), secret());
    put(&http, "tvdb", json!({ "api_key": key, "pin": pin })).await;
    let (os_key, password) = (good(), secret());
    let (_, saved) = put(
        &http,
        "opensubtitles",
        json!({ "api_key": os_key, "username": "anna", "password": password }),
    )
    .await;
    let (_, page) = http.get("/api/settings/access").await;
    for text in [page.to_string(), saved.to_string()] {
        for value in [&key, &pin, &os_key, &password] {
            assert!(!text.contains(value.as_str()), "an answer carries a secret");
        }
    }
    for (name, field, expected) in [
        ("tvdb", "api_key", &key),
        ("tvdb", "pin", &pin),
        ("opensubtitles", "password", &password),
    ] {
        let (status, answer) = http
            .post(
                &format!("/api/settings/access/{name}/reveal"),
                json!({ "field": field }),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
        assert_eq!(answer, json!({ "value": expected }), "{name} {field}");
    }
}

#[tokio::test]
async fn a_check_on_request_stores_its_result_only() {
    // AC-07.
    let (http, seen) = start("").await;
    let key = down();
    put(&http, "tmdb", json!({ "api_key": key })).await;
    let (status, answer) = http
        .post("/api/settings/access/tmdb/check", json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(answer["message"], "Dienst nicht erreichbar");
    assert_eq!(answer["access"]["check"], "unreachable");
    assert_eq!(seen.lock().expect("seen").len(), 2);
    assert_eq!(
        http.app
            .effective_access(Provider::Tmdb)
            .expect("kept")
            .api_key,
        key
    );
    let stored = http
        .app
        .db
        .setting("access_tmdb")
        .await
        .expect("db")
        .expect("stored");
    assert_eq!(stored["check"]["result"], "unreachable");
}

#[tokio::test]
async fn incomplete_or_malformed_saves_ask_no_provider() {
    // AC-08.
    let (http, seen) = start("").await;
    let long = "x".repeat(1_001);
    for (name, body, word) in [
        ("tmdb", json!({ "api_key": "   " }), "API-Key"),
        ("tmdb", json!({}), "API-Key"),
        (
            "opensubtitles",
            json!({ "api_key": good(), "username": "anna" }),
            "Passwort",
        ),
        (
            "opensubtitles",
            json!({ "api_key": good(), "password": secret() }),
            "Benutzername",
        ),
        ("tvdb", json!({ "api_key": long }), "länger als 1000"),
        ("tmdb", json!({ "api_key": good(), "pin": "1" }), "kennt"),
        ("tmdb", json!({ "api_key": good(), "zusatz": 1 }), "JSON"),
    ] {
        let (status, answer) = put(&http, name, body.clone()).await;
        assert_eq!(status, StatusCode::BAD_REQUEST, "{body}");
        assert!(
            answer["error"].as_str().is_some_and(|e| e.contains(word)),
            "{body}: {answer}"
        );
    }
    let response = http
        .client
        .put(format!("{}/api/settings/access/tmdb", http.base))
        .header("content-type", "application/json")
        .body("{kein json")
        .send()
        .await
        .expect("send");
    assert_eq!(response.status().as_u16(), 400);
    assert!(seen.lock().expect("seen").is_empty());
    assert!(
        http.app
            .db
            .setting("access_tmdb")
            .await
            .expect("db")
            .is_none()
    );
}

#[tokio::test]
async fn requests_that_do_not_fit_are_answered_in_german() {
    // AC-14.
    let (http, seen) = start("").await;
    let (status, answer) = put(&http, "imdb", json!({ "api_key": good() })).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(
        answer["error"]
            .as_str()
            .is_some_and(|e| e.contains("Unbekannter Dienst"))
    );
    for (method, path, body) in [
        (
            Method::POST,
            "/api/settings/access/tmdb/check",
            Some(json!({})),
        ),
        (Method::DELETE, "/api/settings/access/tmdb", None),
        (
            Method::POST,
            "/api/settings/access/tmdb/reveal",
            Some(json!({ "field": "api_key" })),
        ),
    ] {
        let (status, answer) = http.send(method, path, body).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(answer["error"], "TMDB ist nicht eingerichtet", "{path}");
    }
    put(
        &http,
        "opensubtitles",
        json!({ "api_key": good(), "username": "anna", "password": secret() }),
    )
    .await;
    put(&http, "tvdb", json!({ "api_key": good() })).await;
    for (name, field, status) in [
        ("opensubtitles", "username", StatusCode::BAD_REQUEST),
        ("opensubtitles", "pin", StatusCode::BAD_REQUEST),
        ("tvdb", "pin", StatusCode::NOT_FOUND),
    ] {
        let (got, answer) = http
            .post(
                &format!("/api/settings/access/{name}/reveal"),
                json!({ "field": field }),
            )
            .await;
        assert_eq!(got, status, "{name} {field}: {answer}");
        assert!(answer["error"].is_string());
    }
    assert_eq!(
        seen.lock().expect("seen").len(),
        2,
        "only the two saves asked"
    );
}

#[tokio::test]
async fn saves_of_one_provider_do_not_mix() {
    // AC-15.
    let (http, _) = start("").await;
    let http = Arc::new(http);
    let keys: Vec<String> = (0..6).map(|_| good()).collect();
    let mut runs = Vec::new();
    for key in keys.clone() {
        let http = Arc::clone(&http);
        runs.push(tokio::spawn(async move {
            put(&http, "tvdb", json!({ "api_key": key, "pin": key })).await
        }));
    }
    for run in runs {
        assert_eq!(run.await.expect("run").0, StatusCode::OK);
    }
    let effective = http.app.effective_access(Provider::Tvdb).expect("saved");
    assert!(keys.contains(&effective.api_key));
    assert_eq!(
        effective.pin.as_deref(),
        Some(effective.api_key.as_str()),
        "one access, complete"
    );
    let stored = http
        .app
        .db
        .setting("access_tvdb")
        .await
        .expect("db")
        .expect("stored");
    assert_eq!(stored["access"]["api_key"], json!(effective.api_key));
}

#[tokio::test]
async fn a_failed_write_changes_nothing() {
    // AC-16.
    let (http, _) = start("").await;
    let first = good();
    put(&http, "tmdb", json!({ "api_key": first })).await;
    sqlx::query("DROP TABLE settings")
        .execute(http.app.db.pool())
        .await
        .expect("drop");
    let second = good();
    let (status, answer) = put(&http, "tmdb", json!({ "api_key": second })).await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert_eq!(answer["error"], "Speichern fehlgeschlagen");
    assert!(!answer.to_string().contains(&second));
    assert_eq!(
        http.app
            .effective_access(Provider::Tmdb)
            .expect("kept")
            .api_key,
        first
    );
    let (status, _) = http
        .send(Method::DELETE, "/api/settings/access/tmdb", None)
        .await;
    assert_eq!(status, StatusCode::INTERNAL_SERVER_ERROR);
    assert!(http.app.effective_access(Provider::Tmdb).is_some());
}

#[tokio::test]
async fn shadow_mode_works_like_live_mode() {
    // AC-10.
    let (http, _) = start("[automation]\nmode = \"shadow\"\n").await;
    let (status, answer) = put(&http, "tmdb", json!({ "api_key": good() })).await;
    assert_eq!(
        (status, answer["message"].as_str()),
        (StatusCode::OK, Some("gültig"))
    );
    let (status, _) = http.get("/api/settings/access").await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_backup_carries_the_saved_access() {
    // AC-11: a backup is a copy of the database file (spec backups).
    let root = std::env::temp_dir().join(format!("sofarr-access-backup-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("folder");
    let (_, addr) = providers().await;
    let db = sofarr_db::Db::open(&root.join("sofarr.db"))
        .await
        .expect("db");
    let mut app = App::with_db(crate::config::Config::parse("").expect("config"), db).expect("app");
    app.tmdb_api = format!("http://{addr}/3");
    app.http = reqwest::Client::builder()
        .no_proxy()
        .build()
        .expect("client");
    let http = Http::start(app).await;
    let key = good();
    let (status, answer) = put(&http, "tmdb", json!({ "api_key": key })).await;
    assert_eq!(status, StatusCode::OK, "{answer}");
    let copy = root.join("backup.db");
    http.app.db.backup_into(&copy).await.expect("backup");
    let restored = sofarr_db::Db::open(&copy).await.expect("open backup");
    let app =
        App::with_db(crate::config::Config::parse("").expect("config"), restored).expect("app");
    app.load_access().await.expect("load");
    assert_eq!(
        app.effective_access(Provider::Tmdb)
            .expect("restored")
            .api_key,
        key
    );
    let _ = std::fs::remove_dir_all(&root);
}

#[tokio::test]
async fn secrets_never_reach_the_log() {
    // AC-09: also not in the message of a failed check.
    let log = crate::auth_log_tests::Captured::default();
    let _guard = log.install();
    let (http, _) = start("").await;
    let keys = [good(), bad(), down()];
    for key in &keys {
        put(&http, "tmdb", json!({ "api_key": key })).await;
    }
    let password = secret();
    put(
        &http,
        "opensubtitles",
        json!({ "api_key": down(), "username": "anna", "password": password }),
    )
    .await;
    http.post("/api/settings/access/tmdb/check", json!({}))
        .await;
    let text = log.text();
    for secret in keys.iter().chain([&password]) {
        assert!(!text.contains(secret.as_str()), "a secret reached the log");
    }
}
