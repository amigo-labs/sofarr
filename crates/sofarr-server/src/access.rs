//! Provider access entered in the web UI (spec ui-api-keys, D36): TMDB, TVDB and
//! OpenSubtitles. A provider's section in `sofarr.toml` takes precedence as a whole; without
//! one, an access saved in the database is used. Saving checks the access with the provider
//! first; a saved access works at once.

use std::{
    collections::HashMap,
    sync::{Arc, RwLock},
    time::Duration,
};

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
};
use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::{
    api::ApiError,
    app::{App, SharedApp},
};

/// How long a check waits for the provider.
const CHECK_TIMEOUT: Duration = Duration::from_secs(10);
/// The longest value a field takes (no provider key comes close).
const MAX_LEN: usize = 1_000;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Tmdb,
    Tvdb,
    Opensubtitles,
}

impl Provider {
    pub const ALL: [Self; 3] = [Self::Tmdb, Self::Tvdb, Self::Opensubtitles];

    fn parse(name: &str) -> Result<Self, ApiError> {
        match name {
            "tmdb" => Ok(Self::Tmdb),
            "tvdb" => Ok(Self::Tvdb),
            "opensubtitles" => Ok(Self::Opensubtitles),
            _ => Err(ApiError::new(
                StatusCode::NOT_FOUND,
                "Unbekannter Dienst – erlaubt sind tmdb, tvdb und opensubtitles",
            )),
        }
    }

    /// The name shown to the user.
    pub fn label(self) -> &'static str {
        match self {
            Self::Tmdb => "TMDB",
            Self::Tvdb => "TVDB",
            Self::Opensubtitles => "OpenSubtitles",
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Tmdb => "access_tmdb",
            Self::Tvdb => "access_tvdb",
            Self::Opensubtitles => "access_opensubtitles",
        }
    }
}

/// What a provider needs; for TMDB only the key, for TVDB the key and an optional PIN.
#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Credentials {
    pub api_key: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub username: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub password: Option<String>,
}

/// Secrets never reach a log through a debug print.
impl std::fmt::Debug for Credentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Credentials")
            .field("username", &self.username)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum CheckResult {
    Valid,
    Invalid,
    Unreachable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub result: CheckResult,
    /// RFC 3339.
    pub at: String,
}

/// One saved access with its last check, as stored in the settings table.
#[derive(Debug, Clone, Serialize, Deserialize)]
struct Stored {
    access: Credentials,
    #[serde(default)]
    check: Option<Check>,
}

/// Saved accesses and last checks of the running sofarr, with one lock per provider for
/// saves, removals and checks (AC-15).
#[derive(Default)]
pub struct Access {
    saved: RwLock<HashMap<Provider, Credentials>>,
    checks: RwLock<HashMap<Provider, Check>>,
    locks: [tokio::sync::Mutex<()>; 3],
}

impl Access {
    fn lock(&self, provider: Provider) -> &tokio::sync::Mutex<()> {
        &self.locks[provider as usize]
    }

    fn saved(&self, provider: Provider) -> Option<Credentials> {
        self.saved.read().ok()?.get(&provider).cloned()
    }

    fn check(&self, provider: Provider) -> Option<Check> {
        self.checks.read().ok()?.get(&provider).cloned()
    }

    fn set_saved(&self, provider: Provider, access: Option<Credentials>) {
        if let Ok(mut saved) = self.saved.write() {
            match access {
                Some(access) => saved.insert(provider, access),
                None => saved.remove(&provider),
            };
        }
    }

    fn set_check(&self, provider: Provider, check: Option<Check>) {
        if let Ok(mut checks) = self.checks.write() {
            match check {
                Some(check) => checks.insert(provider, check),
                None => checks.remove(&provider),
            };
        }
    }
}

/// Where a provider's effective access comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Toml,
    Ui,
    None,
}

impl App {
    /// The provider's section in `sofarr.toml` as an access.
    fn file_access(&self, provider: Provider) -> Option<Credentials> {
        match provider {
            Provider::Tmdb => self.config.tmdb.as_ref().map(|t| Credentials {
                api_key: t.api_key.clone(),
                ..Credentials::default()
            }),
            Provider::Tvdb => self.config.tvdb.as_ref().map(|t| Credentials {
                api_key: t.api_key.clone(),
                pin: t.pin.clone(),
                ..Credentials::default()
            }),
            Provider::Opensubtitles => self.config.opensubtitles.as_ref().map(|o| Credentials {
                api_key: o.api_key.clone(),
                username: Some(o.username.clone()),
                password: Some(o.password.clone()),
                ..Credentials::default()
            }),
        }
    }

    pub fn access_source(&self, provider: Provider) -> Source {
        if self.file_access(provider).is_some() {
            Source::Toml
        } else if self.access.saved(provider).is_some() {
            Source::Ui
        } else {
            Source::None
        }
    }

    /// The access sofarr uses for `provider` now: the file's section, else the saved one.
    pub fn effective_access(&self, provider: Provider) -> Option<Credentials> {
        self.file_access(provider)
            .or_else(|| self.access.saved(provider))
    }

    /// Loads the saved accesses and their last checks (at start).
    pub async fn load_access(&self) -> anyhow::Result<()> {
        for provider in Provider::ALL {
            let Some(value) = self.db.setting(provider.key()).await? else {
                continue;
            };
            let Ok(stored) = serde_json::from_value::<Stored>(value) else {
                tracing::warn!(
                    provider = provider.label(),
                    "saved access unreadable, ignored"
                );
                continue;
            };
            self.access.set_saved(provider, Some(stored.access));
            // A check belongs to the saved access only while it is the effective one.
            if self.file_access(provider).is_none() {
                self.access.set_check(provider, stored.check);
            }
        }
        self.refresh_opensubtitles();
        Ok(())
    }

    /// Rebuilds the subtitle provider's client from its effective access.
    pub fn refresh_opensubtitles(&self) {
        let client = crate::subtitles::client(self).map(Arc::new);
        if let Ok(mut slot) = self.opensubtitles.write() {
            *slot = client;
        }
    }

    /// The subtitle provider's client; `None` while subtitles are off.
    pub fn opensubtitles(&self) -> Option<Arc<sofarr_subtitles::OpenSubtitles>> {
        self.opensubtitles.read().ok()?.clone()
    }

    /// One request to the provider with `access` (AC-02, AC-07).
    async fn check_access(&self, provider: Provider, access: &Credentials) -> CheckResult {
        let request = match provider {
            Provider::Tmdb => {
                let request = self.http.get(format!("{}/configuration", self.tmdb_api));
                if access.api_key.starts_with("eyJ") {
                    request.bearer_auth(&access.api_key)
                } else {
                    request.query(&[("api_key", access.api_key.as_str())])
                }
            }
            Provider::Tvdb => {
                let mut body = serde_json::json!({ "apikey": access.api_key });
                if let Some(pin) = &access.pin {
                    body["pin"] = serde_json::json!(pin);
                }
                self.http
                    .post(format!("{}/login", self.tvdb_api))
                    .json(&body)
            }
            Provider::Opensubtitles => self
                .http
                .post(format!("{}/login", self.opensubtitles_api))
                .header("Api-Key", &access.api_key)
                .header(
                    reqwest::header::USER_AGENT,
                    concat!("amigo-sofarr v", env!("CARGO_PKG_VERSION")),
                )
                .json(&serde_json::json!({
                    "username": access.username,
                    "password": access.password,
                })),
        };
        match request.timeout(CHECK_TIMEOUT).send().await {
            Ok(response) if response.status().is_success() => CheckResult::Valid,
            Ok(response) if matches!(response.status().as_u16(), 401 | 403) => CheckResult::Invalid,
            Ok(response) => {
                tracing::info!(provider = provider.label(), status = %response.status(), "access check: no clear answer");
                CheckResult::Unreachable
            }
            Err(e) => {
                tracing::info!(provider = provider.label(), error = %e.without_url(), "access check: provider unreachable");
                CheckResult::Unreachable
            }
        }
    }
}

// --- API -------------------------------------------------------------------------------

/// Whether a secret is set and its ending.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct SecretState {
    pub set: bool,
    /// The last four characters as `…1a2b`; `None` for a secret of up to eight characters.
    pub ending: Option<String>,
}

fn secret_state(value: Option<&str>) -> SecretState {
    let value = value.unwrap_or_default();
    let chars: Vec<char> = value.chars().collect();
    SecretState {
        set: !value.is_empty(),
        ending: (chars.len() > 8).then(|| {
            let tail: String = chars[chars.len() - 4..].iter().collect();
            format!("…{tail}")
        }),
    }
}

/// One provider's box on the page (AC-01).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct ProviderAccess {
    pub provider: Provider,
    pub label: String,
    pub source: Source,
    pub api_key: SecretState,
    /// TVDB only.
    pub pin: Option<SecretState>,
    /// OpenSubtitles only.
    pub username: Option<String>,
    /// OpenSubtitles only.
    pub password: Option<SecretState>,
    pub check: Option<CheckResult>,
    /// RFC 3339.
    pub checked_at: Option<String>,
}

fn describe(app: &App, provider: Provider) -> ProviderAccess {
    let access = app.effective_access(provider);
    let field =
        |pick: fn(&Credentials) -> Option<&str>| secret_state(access.as_ref().and_then(pick));
    let check = app.access.check(provider);
    ProviderAccess {
        provider,
        label: provider.label().to_owned(),
        source: app.access_source(provider),
        api_key: field(|a| Some(a.api_key.as_str())),
        pin: (provider == Provider::Tvdb).then(|| field(|a| a.pin.as_deref())),
        username: (provider == Provider::Opensubtitles)
            .then(|| access.as_ref().and_then(|a| a.username.clone()))
            .flatten(),
        password: (provider == Provider::Opensubtitles).then(|| field(|a| a.password.as_deref())),
        check: check.as_ref().map(|c| c.result),
        checked_at: check.map(|c| c.at),
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct AccessPage {
    pub providers: Vec<ProviderAccess>,
}

/// `GET /api/settings/access`.
pub async fn page(State(app): State<SharedApp>) -> Json<AccessPage> {
    Json(AccessPage {
        providers: Provider::ALL.map(|p| describe(&app, p)).to_vec(),
    })
}

/// The answer of a save, a removal or a check: the box and a German message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct AccessAnswer {
    pub access: ProviderAccess,
    pub message: String,
}

fn bad(message: impl Into<String>) -> ApiError {
    ApiError::new(StatusCode::BAD_REQUEST, message)
}

fn locked(provider: Provider) -> ApiError {
    ApiError::new(
        StatusCode::CONFLICT,
        format!(
            "{} ist in sofarr.toml eingerichtet und kann hier nicht geändert werden",
            provider.label()
        ),
    )
}

fn not_set_up(provider: Provider) -> ApiError {
    ApiError::new(
        StatusCode::NOT_FOUND,
        format!("{} ist nicht eingerichtet", provider.label()),
    )
}

/// The fields of a save; a secret sent empty keeps the stored value (AC-02).
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SaveBody {
    #[serde(default)]
    api_key: Option<String>,
    #[serde(default)]
    pin: Option<String>,
    #[serde(default)]
    remove_pin: bool,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    password: Option<String>,
}

/// The access a save asks for, from its body and the stored access (AC-02, AC-08).
fn merged(
    provider: Provider,
    body: SaveBody,
    stored: Option<&Credentials>,
) -> Result<Credentials, ApiError> {
    let foreign = match provider {
        Provider::Tmdb => {
            body.pin.is_some()
                || body.remove_pin
                || body.username.is_some()
                || body.password.is_some()
        }
        Provider::Tvdb => body.username.is_some() || body.password.is_some(),
        Provider::Opensubtitles => body.pin.is_some() || body.remove_pin,
    };
    if foreign {
        return Err(bad(format!(
            "{} kennt eines der gesendeten Felder nicht",
            provider.label()
        )));
    }
    for (name, value) in [
        ("API-Key", &body.api_key),
        ("PIN", &body.pin),
        ("Benutzername", &body.username),
        ("Passwort", &body.password),
    ] {
        if value.as_ref().is_some_and(|v| v.chars().count() > MAX_LEN) {
            return Err(bad(format!("{name} ist länger als {MAX_LEN} Zeichen")));
        }
    }
    let given =
        |value: Option<String>| value.map(|v| v.trim().to_owned()).filter(|v| !v.is_empty());
    let keep = |value: Option<String>, old: Option<&String>| given(value).or_else(|| old.cloned());
    let api_key =
        keep(body.api_key, stored.map(|s| &s.api_key)).ok_or_else(|| bad("API-Key fehlt"))?;
    let mut access = Credentials {
        api_key,
        ..Credentials::default()
    };
    match provider {
        Provider::Tmdb => {}
        Provider::Tvdb => {
            access.pin = if body.remove_pin {
                None
            } else {
                keep(body.pin, stored.and_then(|s| s.pin.as_ref()))
            };
        }
        Provider::Opensubtitles => {
            access.username = Some(
                keep(body.username, stored.and_then(|s| s.username.as_ref()))
                    .ok_or_else(|| bad("Benutzername fehlt"))?,
            );
            access.password = Some(
                keep(body.password, stored.and_then(|s| s.password.as_ref()))
                    .ok_or_else(|| bad("Passwort fehlt"))?,
            );
        }
    }
    Ok(access)
}

async fn store(
    app: &App,
    provider: Provider,
    access: &Credentials,
    check: &Check,
) -> Result<(), ApiError> {
    let stored = Stored {
        access: access.clone(),
        check: Some(check.clone()),
    };
    let value = serde_json::to_value(&stored).map_err(|e| anyhow::anyhow!(e))?;
    app.db
        .put_setting(provider.key(), &value)
        .await
        .map_err(|e| {
            tracing::error!(provider = provider.label(), error = %e, "saved access not stored");
            ApiError::new(
                StatusCode::INTERNAL_SERVER_ERROR,
                "Speichern fehlgeschlagen",
            )
        })
}

/// `PUT /api/settings/access/{provider}` (AC-02, AC-04, AC-08, AC-16).
pub async fn save(
    State(app): State<SharedApp>,
    Path(name): Path<String>,
    body: Result<Json<SaveBody>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<AccessAnswer>, ApiError> {
    let provider = Provider::parse(&name)?;
    let Json(body) =
        body.map_err(|_| bad("Die Anfrage ist kein gültiges JSON mit bekannten Feldern"))?;
    let _one = app.access.lock(provider).lock().await;
    if app.access_source(provider) == Source::Toml {
        return Err(locked(provider));
    }
    let access = merged(provider, body, app.access.saved(provider).as_ref())?;
    let result = app.check_access(provider, &access).await;
    let check = Check {
        result,
        at: Timestamp::now().to_string(),
    };
    if result == CheckResult::Invalid {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "Zugang abgelehnt – nicht gespeichert",
        ));
    }
    store(&app, provider, &access, &check).await?;
    app.access.set_saved(provider, Some(access));
    app.access.set_check(provider, Some(check));
    if provider == Provider::Opensubtitles {
        app.refresh_opensubtitles();
    }
    let message = match result {
        CheckResult::Valid => "gültig",
        _ => "Dienst nicht erreichbar – gespeichert, aber nicht geprüft",
    };
    Ok(Json(AccessAnswer {
        access: describe(&app, provider),
        message: message.to_owned(),
    }))
}

/// `DELETE /api/settings/access/{provider}` (AC-05, AC-14).
pub async fn remove(
    State(app): State<SharedApp>,
    Path(name): Path<String>,
) -> Result<Json<AccessAnswer>, ApiError> {
    let provider = Provider::parse(&name)?;
    let _one = app.access.lock(provider).lock().await;
    match app.access_source(provider) {
        Source::Toml => return Err(locked(provider)),
        Source::None => return Err(not_set_up(provider)),
        Source::Ui => {}
    }
    app.db.remove_setting(provider.key()).await.map_err(|e| {
        tracing::error!(provider = provider.label(), error = %e, "saved access not removed");
        ApiError::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "Entfernen fehlgeschlagen",
        )
    })?;
    app.access.set_saved(provider, None);
    app.access.set_check(provider, None);
    if provider == Provider::Opensubtitles {
        app.refresh_opensubtitles();
    }
    Ok(Json(AccessAnswer {
        access: describe(&app, provider),
        message: "entfernt".to_owned(),
    }))
}

/// `POST /api/settings/access/{provider}/check` (AC-07, AC-14).
pub async fn check(
    State(app): State<SharedApp>,
    Path(name): Path<String>,
) -> Result<Json<AccessAnswer>, ApiError> {
    let provider = Provider::parse(&name)?;
    let _one = app.access.lock(provider).lock().await;
    let access = app
        .effective_access(provider)
        .ok_or_else(|| not_set_up(provider))?;
    let check = Check {
        result: app.check_access(provider, &access).await,
        at: Timestamp::now().to_string(),
    };
    if app.access_source(provider) == Source::Ui {
        // The stored row keeps the access; only its check changes.
        let _ = store(&app, provider, &access, &check).await;
    }
    app.access.set_check(provider, Some(check.clone()));
    let message = match check.result {
        CheckResult::Valid => "gültig",
        CheckResult::Invalid => "Zugang abgelehnt",
        CheckResult::Unreachable => "Dienst nicht erreichbar",
    };
    Ok(Json(AccessAnswer {
        access: describe(&app, provider),
        message: message.to_owned(),
    }))
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RevealBody {
    field: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
pub struct Revealed {
    pub value: String,
}

/// `POST /api/settings/access/{provider}/reveal` (AC-06, AC-14): one secret of a saved
/// access in full.
pub async fn reveal(
    State(app): State<SharedApp>,
    Path(name): Path<String>,
    body: Result<Json<Value>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Revealed>, ApiError> {
    let provider = Provider::parse(&name)?;
    let Json(body) = body.map_err(|_| bad("Die Anfrage ist kein gültiges JSON"))?;
    let RevealBody { field } =
        serde_json::from_value(body).map_err(|_| bad("Die Anfrage nennt kein Feld"))?;
    if app.access_source(provider) == Source::Toml {
        return Err(locked(provider));
    }
    let saved = app
        .access
        .saved(provider)
        .ok_or_else(|| not_set_up(provider))?;
    let value = match (provider, field.as_str()) {
        (_, "api_key") => Some(saved.api_key),
        (Provider::Tvdb, "pin") => saved.pin,
        (Provider::Opensubtitles, "password") => saved.password,
        _ => {
            return Err(bad(format!(
                "{field} ist kein Geheimnis von {}",
                provider.label()
            )));
        }
    };
    let value = value.ok_or_else(|| {
        ApiError::new(StatusCode::NOT_FOUND, format!("{field} ist nicht gesetzt"))
    })?;
    Ok(Json(Revealed { value }))
}
