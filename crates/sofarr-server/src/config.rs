//! Configuration loaded from a TOML file. A missing file means "all defaults".

use std::{
    net::{IpAddr, Ipv4Addr, SocketAddr},
    path::{Path, PathBuf},
};

use anyhow::Context;
use serde::{Deserialize, Serialize};

pub const DEFAULT_PORT: u16 = 7676;

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub server: ServerConfig,
    pub log: LogConfig,
    pub database: DatabaseConfig,
    pub automation: AutomationConfig,
    pub rss: RssConfig,
    pub tmdb: Option<TmdbConfig>,
    pub radarr: Option<RadarrConfig>,
    /// The Sonarr instance for series import and comparisons (Phase 5).
    pub sonarr: Option<RadarrConfig>,
    pub tvdb: Option<TvdbConfig>,
    #[serde(rename = "indexer")]
    pub indexers: Vec<IndexerConfig>,
    pub nzbget: Option<NzbgetConfig>,
    pub download: DownloadConfig,
    pub import_lists: ImportListConfig,
    pub library: LibraryConfig,
    pub backup: BackupConfig,
    pub auth: AuthConfig,
    pub imdb: ImdbConfig,
    pub subtitles: SubtitlesConfig,
    /// The OpenSubtitles.com account (spec subtitles); without it no subtitles are fetched.
    pub opensubtitles: Option<OpenSubtitlesConfig>,
    /// `[trailers]` (spec trailers).
    pub trailers: TrailersConfig,
    /// `[reencode]` (spec reencode-rule).
    pub reencode: ReencodeConfig,
}

/// `[reencode]`: which library files count as too large for their resolution (spec
/// reencode-rule). Sizes per minute are binary megabytes; 0 switches a resolution off.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ReencodeConfig {
    /// Largest size per minute up to 1280×720 (SD included).
    pub max_mb_per_minute_720p: f64,
    /// Largest size per minute up to 1920×1080.
    pub max_mb_per_minute_1080p: f64,
    /// Largest size per minute above 1920×1080.
    pub max_mb_per_minute_2160p: f64,
    /// libx265 constant rate factor, 0–51 (spec reencode-file).
    pub crf: u8,
    /// One of x265's presets.
    pub preset: String,
    /// Encoder threads; 0 uses every core.
    pub threads: u32,
    /// How much smaller (percent) a result must be, 1–99.
    pub min_saving_percent: u8,
    /// Longest an encode may run, in hours (at least 1).
    pub timeout_hours: u32,
    /// The background job works through the candidates (spec reencode-job).
    pub enabled: bool,
    /// Lossless audio without object audio becomes E-AC-3 (spec reencode-audio).
    pub convert_lossless_audio: bool,
    /// E-AC-3 rate of converted tracks with 3 and more channels, in kbit/s.
    pub audio_bitrate_kbps: u32,
    /// Files with Dolby Vision or HDR10+ are encoded with it kept (spec
    /// reencode-dynamic-hdr); `false` leaves them out as before.
    pub keep_dynamic_hdr: bool,
}

/// The E-AC-3 rates `audio_bitrate_kbps` allows.
pub const AUDIO_BITRATES: [u32; 5] = [384, 448, 640, 768, 1024];

/// x265's presets, fastest first.
pub const X265_PRESETS: [&str; 10] = [
    "ultrafast",
    "superfast",
    "veryfast",
    "faster",
    "fast",
    "medium",
    "slow",
    "slower",
    "veryslow",
    "placebo",
];

impl Default for ReencodeConfig {
    fn default() -> Self {
        let defaults = sofarr_core::reencode::Thresholds::default();
        Self {
            max_mb_per_minute_720p: defaults.p720,
            max_mb_per_minute_1080p: defaults.p1080,
            max_mb_per_minute_2160p: defaults.p2160,
            crf: 22,
            preset: "medium".to_owned(),
            threads: 0,
            min_saving_percent: 20,
            timeout_hours: 24,
            enabled: false,
            convert_lossless_audio: true,
            audio_bitrate_kbps: 640,
            keep_dynamic_hdr: true,
        }
    }
}

impl ReencodeConfig {
    /// The thresholds for the rule.
    pub fn thresholds(&self) -> sofarr_core::reencode::Thresholds {
        sofarr_core::reencode::Thresholds {
            p720: self.max_mb_per_minute_720p,
            p1080: self.max_mb_per_minute_1080p,
            p2160: self.max_mb_per_minute_2160p,
        }
    }

    /// Every threshold is a number of at least 0 (German messages naming the key).
    fn check(&self) -> anyhow::Result<()> {
        for (key, value) in [
            ("max_mb_per_minute_720p", self.max_mb_per_minute_720p),
            ("max_mb_per_minute_1080p", self.max_mb_per_minute_1080p),
            ("max_mb_per_minute_2160p", self.max_mb_per_minute_2160p),
        ] {
            anyhow::ensure!(
                value.is_finite() && value >= 0.0,
                "[reencode] {key} muss eine Zahl ab 0 sein (0 schaltet die Auflösung aus)"
            );
        }
        anyhow::ensure!(
            self.crf <= 51,
            "[reencode] crf muss zwischen 0 und 51 liegen"
        );
        anyhow::ensure!(
            X265_PRESETS.contains(&self.preset.as_str()),
            "[reencode] preset muss eines von {} sein",
            X265_PRESETS.join(", ")
        );
        anyhow::ensure!(
            (1..=99).contains(&self.min_saving_percent),
            "[reencode] min_saving_percent muss zwischen 1 und 99 liegen"
        );
        anyhow::ensure!(
            self.timeout_hours >= 1,
            "[reencode] timeout_hours muss mindestens 1 sein"
        );
        anyhow::ensure!(
            AUDIO_BITRATES.contains(&self.audio_bitrate_kbps),
            "[reencode] audio_bitrate_kbps muss eine von {} sein",
            AUDIO_BITRATES.map(|r| r.to_string()).join(", ")
        );
        Ok(())
    }
}

/// `[subtitles]`: which subtitles sofarr fetches and how often it searches (spec subtitles).
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct SubtitlesConfig {
    /// Unset: on when `[opensubtitles]` is set; `false` switches subtitles off (AC-15).
    pub enabled: Option<bool>,
    /// Wanted languages, ISO 639-1.
    pub languages: Vec<String>,
    /// Hours between scheduled searches; 0 leaves only the search after imports.
    pub interval_hours: u64,
}

impl Default for SubtitlesConfig {
    fn default() -> Self {
        Self {
            enabled: None,
            languages: vec!["de".to_owned(), "en".to_owned()],
            interval_hours: 12,
        }
    }
}

/// `[trailers]`: trailers from TMDB via yt-dlp into the item's `trailers` folder (spec
/// trailers).
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct TrailersConfig {
    /// `false`: no trailer is downloaded (AC-12).
    pub enabled: bool,
    /// Wanted trailer languages (ISO 639-1), best first; videos without language come
    /// after them.
    pub languages: Vec<String>,
    /// Highest video resolution (lines) downloaded.
    pub max_height: u32,
    /// Trailers the daily run downloads at most; 0 switches the daily run off.
    pub per_day: u32,
    /// The yt-dlp program (looked up on `PATH` without a folder).
    pub yt_dlp: PathBuf,
}

impl Default for TrailersConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            languages: vec!["de".to_owned(), "en".to_owned()],
            max_height: 1080,
            per_day: 20,
            yt_dlp: PathBuf::from("yt-dlp"),
        }
    }
}

impl SubtitlesConfig {
    /// Every language is an ISO 639-1 code (German messages naming the key).
    fn check(&self) -> anyhow::Result<()> {
        for language in &self.languages {
            anyhow::ensure!(
                language.len() == 2
                    && language.chars().all(|c| c.is_ascii_lowercase())
                    && sofarr_mediainfo::language_code(language) != "und",
                "[subtitles] languages: „{language}“ ist kein ISO-639-1-Code (z. B. \"de\")"
            );
        }
        Ok(())
    }
}

pub(crate) fn default_opensubtitles_url() -> String {
    "https://api.opensubtitles.com/api/v1".to_owned()
}

pub(crate) fn default_pause_ms() -> u64 {
    250
}

/// `[opensubtitles]`: the account for the OpenSubtitles.com REST API.
#[derive(Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct OpenSubtitlesConfig {
    pub api_key: String,
    pub username: String,
    pub password: String,
    /// The API base (tests use a local one).
    #[serde(default = "default_opensubtitles_url")]
    pub url: String,
    /// Milliseconds between two requests (the API limits requests per second).
    #[serde(default = "default_pause_ms")]
    pub pause_ms: u64,
}

/// Secrets never go to the log, not even through a debug print of the config.
impl std::fmt::Debug for OpenSubtitlesConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OpenSubtitlesConfig")
            .field("url", &self.url)
            .field("pause_ms", &self.pause_ms)
            .finish_non_exhaustive()
    }
}

impl TrailersConfig {
    /// Languages are two lower-case letters, the height is above 0 (German messages
    /// naming the key).
    fn check(&self) -> anyhow::Result<()> {
        for code in &self.languages {
            anyhow::ensure!(
                code.len() == 2 && code.bytes().all(|b| b.is_ascii_lowercase()),
                "[trailers] languages: „{code}“ ist kein Sprachcode aus zwei Kleinbuchstaben (ISO 639-1)"
            );
        }
        anyhow::ensure!(
            self.max_height > 0,
            "[trailers] max_height muss größer als 0 sein"
        );
        anyhow::ensure!(
            !self.yt_dlp.as_os_str().is_empty(),
            "[trailers] yt_dlp ist leer"
        );
        Ok(())
    }
}

/// `[imdb]`: the daily IMDb ratings dataset (spec imdb-ratings).
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ImdbConfig {
    /// `false`: nothing is downloaded from IMDb and no ratings are shown (AC-09).
    pub enabled: bool,
    /// Where the dataset comes from (tests use a local one).
    pub url: String,
}

impl Default for ImdbConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            url: "https://datasets.imdbws.com/title.ratings.tsv.gz".to_owned(),
        }
    }
}

/// The longest session lifetime: ten years, far below where timestamps overflow.
const MAX_SESSION_DAYS: u32 = 3650;

/// `[auth] session_days` as written: anything but an integer that fits becomes 0, which
/// [`AuthConfig::check`] refuses with a German message naming the key.
fn lenient_days<'de, D: serde::Deserializer<'de>>(d: D) -> Result<u32, D::Error> {
    let value = toml::Value::deserialize(d)?;
    Ok(value
        .as_integer()
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0))
}

/// `[auth]`: optional login, API key, trusted networks and proxies (spec auth).
#[derive(Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct AuthConfig {
    pub enabled: bool,
    pub username: Option<String>,
    /// Argon2id PHC string (`amigo-sofarr hash-password`).
    pub password_hash: Option<String>,
    pub api_key: Option<String>,
    #[serde(deserialize_with = "lenient_days")]
    pub session_days: u32,
    pub trusted_networks: Vec<String>,
    pub trusted_proxies: Vec<String>,
}

/// Secrets never go to the log, not even through a debug print of the config.
impl std::fmt::Debug for AuthConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AuthConfig")
            .field("enabled", &self.enabled)
            .field("username", &self.username.as_ref().map(|_| "…"))
            .field("password_hash", &self.password_hash.as_ref().map(|_| "…"))
            .field("api_key", &self.api_key.as_ref().map(|_| "…"))
            .field("session_days", &self.session_days)
            .field("trusted_networks", &self.trusted_networks)
            .field("trusted_proxies", &self.trusted_proxies)
            .finish()
    }
}

impl Default for AuthConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            username: None,
            password_hash: None,
            api_key: None,
            session_days: 30,
            trusted_networks: Vec::new(),
            trusted_proxies: Vec::new(),
        }
    }
}

impl AuthConfig {
    /// While auth is on: everything needed is there and well-formed (German messages
    /// naming the key).
    fn check(&self) -> anyhow::Result<()> {
        if !self.enabled {
            return Ok(());
        }
        anyhow::ensure!(
            self.username.as_deref().is_some_and(|u| !u.is_empty()),
            "[auth] username fehlt"
        );
        let hash = self
            .password_hash
            .as_deref()
            .ok_or_else(|| anyhow::anyhow!("[auth] password_hash fehlt"))?;
        anyhow::ensure!(
            crate::auth::is_argon2id(hash),
            "[auth] password_hash ist kein gültiger Argon2id-Hash (amigo-sofarr hash-password)"
        );
        anyhow::ensure!(
            self.api_key.as_deref().is_none_or(|k| !k.is_empty()),
            "[auth] api_key ist leer"
        );
        anyhow::ensure!(
            (1..=MAX_SESSION_DAYS).contains(&self.session_days),
            "[auth] session_days muss eine ganze Zahl zwischen 1 und {MAX_SESSION_DAYS} sein"
        );
        for (key, list) in [
            ("trusted_networks", &self.trusted_networks),
            ("trusted_proxies", &self.trusted_proxies),
        ] {
            for entry in list {
                anyhow::ensure!(
                    entry.parse::<crate::auth_net::Cidr>().is_ok(),
                    "[auth] {key}: „{entry}“ ist keine gültige Adresse oder Adressbereich"
                );
            }
        }
        Ok(())
    }
}

/// `[backup]`: where backups go, how often and how many scheduled ones are kept.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(try_from = "RawBackupConfig")]
pub struct BackupConfig {
    pub dir: PathBuf,
    /// Hours between scheduled backups; 0 disables them.
    pub interval_hours: u64,
    /// Scheduled backups kept (at least 1).
    pub keep: u32,
}

impl Default for BackupConfig {
    fn default() -> Self {
        Self {
            dir: PathBuf::from("/config/backups"),
            interval_hours: 24,
            keep: 7,
        }
    }
}

/// `[backup]` as written, checked with German messages that name the key.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawBackupConfig {
    dir: Option<PathBuf>,
    interval_hours: Option<toml::Value>,
    keep: Option<toml::Value>,
}

impl TryFrom<RawBackupConfig> for BackupConfig {
    type Error = String;

    fn try_from(raw: RawBackupConfig) -> Result<Self, Self::Error> {
        let defaults = Self::default();
        let whole = |value: Option<toml::Value>, min: i64, key: &str, rule: &str| match value {
            None => Ok(None),
            Some(toml::Value::Integer(n)) if n >= min => Ok(Some(n)),
            Some(_) => Err(format!("[backup] {key} muss {rule} sein")),
        };
        let interval_hours = whole(
            raw.interval_hours,
            0,
            "interval_hours",
            "eine ganze Zahl ab 0",
        )?
        .map_or(Ok(defaults.interval_hours), |n| {
            u64::try_from(n).map_err(|_| "[backup] interval_hours ist zu groß".to_owned())
        })?;
        let keep = whole(raw.keep, 1, "keep", "eine ganze Zahl ab 1")?
            .map_or(Ok(defaults.keep), |n| {
                u32::try_from(n).map_err(|_| "[backup] keep ist zu groß".to_owned())
            })?;
        Ok(Self {
            dir: raw.dir.unwrap_or(defaults.dir),
            interval_hours,
            keep,
        })
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct LibraryConfig {
    /// Hours between metadata refreshes (TMDB/TVDB, if configured) with the disk scan
    /// that `rescanAfterRefresh` asks for; 0 disables them.
    pub refresh_interval_hours: u64,
}

impl Default for LibraryConfig {
    fn default() -> Self {
        Self {
            refresh_interval_hours: 24,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct NzbgetConfig {
    /// Base URL, e.g. `http://nzbget:6789`.
    pub url: String,
    pub username: String,
    pub password: String,
    #[serde(default = "default_category")]
    pub category: String,
    #[serde(default = "default_tv_category")]
    pub tv_category: String,
}

fn default_tv_category() -> String {
    "tv".to_owned()
}

fn default_category() -> String {
    "movies".to_owned()
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct DownloadConfig {
    /// Minutes between checks of the download client.
    pub check_interval_minutes: u64,
    /// Path translations between the download client's view and sofarr's.
    pub path_map: Vec<PathMap>,
    /// After an import, remove the download from the client's history and delete what
    /// is left of its folder (only if no video remains), like "Remove Completed".
    pub remove_completed: bool,
    /// Search a movie again after its grab failed; unset: Radarr's imported
    /// `autoRedownloadFailed`, without one off.
    pub redownload_failed_movies: Option<bool>,
    /// The same for series (Sonarr's imported setting).
    pub redownload_failed_series: Option<bool>,
}

impl Default for DownloadConfig {
    fn default() -> Self {
        Self {
            check_interval_minutes: 2,
            path_map: Vec::new(),
            remove_completed: true,
            redownload_failed_movies: None,
            redownload_failed_series: None,
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PathMap {
    /// Prefix as the download client reports it.
    pub remote: String,
    /// The same folder inside the sofarr container.
    pub local: String,
}

impl DownloadConfig {
    /// Translates a path reported by the download client.
    pub fn map_path(&self, remote: &str) -> PathBuf {
        for map in &self.path_map {
            let prefix = map.remote.trim_end_matches('/');
            if let Some(rest) = remote.strip_prefix(prefix)
                && (rest.is_empty() || rest.starts_with('/'))
            {
                return PathBuf::from(format!("{}{rest}", map.local.trim_end_matches('/')));
            }
        }
        PathBuf::from(remote)
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ImportListConfig {
    /// Hours between import list syncs; 0 disables them.
    pub interval_hours: u64,
}

impl Default for ImportListConfig {
    fn default() -> Self {
        Self { interval_hours: 24 }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct DatabaseConfig {
    pub path: PathBuf,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            path: PathBuf::from("/config/sofarr.db"),
        }
    }
}

/// Whether sofarr acts or only logs what it would do.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[cfg_attr(test, derive(ts_rs::TS))]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// Read-only: decisions are logged and stored, nothing is sent or moved.
    #[default]
    Shadow,
    /// Grabs go to the download client, finished downloads are imported.
    Live,
}

#[derive(Debug, Clone, Default, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct AutomationConfig {
    pub mode: Mode,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct RssConfig {
    /// Minutes between RSS syncs; 0 disables the scheduler.
    pub interval_minutes: u64,
}

impl Default for RssConfig {
    fn default() -> Self {
        Self {
            interval_minutes: 30,
        }
    }
}

fn default_tmdb_url() -> String {
    sofarr_metadata::TMDB_API.to_owned()
}

fn default_tvdb_url() -> String {
    sofarr_metadata::tvdb::TVDB_API.to_owned()
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TmdbConfig {
    /// TMDB v3 API key or v4 read access token.
    pub api_key: String,
    /// The API root (test setups use a local one).
    #[serde(default = "default_tmdb_url")]
    pub url: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct TvdbConfig {
    pub api_key: String,
    /// Subscriber PIN, if the key needs one.
    pub pin: Option<String>,
    /// The API root (test setups use a local one).
    #[serde(default = "default_tvdb_url")]
    pub url: String,
}

/// The Radarr instance sofarr imports from and compares against.
#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RadarrConfig {
    pub url: String,
    pub api_key: String,
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct IndexerConfig {
    pub name: String,
    /// Full Newznab API endpoint, e.g. `https://indexer.example/api`.
    pub url: String,
    pub api_key: String,
    #[serde(default = "default_categories")]
    pub categories: Vec<u32>,
    /// Series categories, fetched together with the movie categories.
    #[serde(default = "default_tv_categories")]
    pub tv_categories: Vec<u32>,
    #[serde(default = "default_limit")]
    pub limit: u32,
    /// Tag labels (as in Radarr/Sonarr): if set, the indexer only serves movies and
    /// series with one of these tags.
    #[serde(default)]
    pub tags: Vec<String>,
}

fn default_tv_categories() -> Vec<u32> {
    vec![5000]
}

fn default_categories() -> Vec<u32> {
    vec![2000]
}

fn default_limit() -> u32 {
    100
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    pub bind: SocketAddr,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: SocketAddr::new(IpAddr::V4(Ipv4Addr::UNSPECIFIED), DEFAULT_PORT),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Serialize)]
#[serde(default, deny_unknown_fields)]
pub struct LogConfig {
    /// Default filter if `RUST_LOG` is not set, e.g. `info` or `sofarr_server=debug`.
    pub level: String,
    pub format: LogFormat,
}

impl Default for LogConfig {
    fn default() -> Self {
        Self {
            level: "info".to_owned(),
            format: LogFormat::Pretty,
        }
    }
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LogFormat {
    #[default]
    Pretty,
    Json,
}

impl Config {
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("Konfiguration {} nicht lesbar", path.display()))?;
        Self::parse(&raw).with_context(|| format!("Konfiguration {} ungültig", path.display()))
    }

    pub fn parse(raw: &str) -> anyhow::Result<Self> {
        let config: Self = toml::from_str(raw)?;
        let mut names: Vec<&str> = config.indexers.iter().map(|i| i.name.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        anyhow::ensure!(
            names.len() == config.indexers.len(),
            "Indexer-Namen müssen eindeutig sein"
        );
        config.auth.check()?;
        config.subtitles.check()?;
        config.trailers.check()?;
        config.reencode.check()?;
        Ok(config)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_file_yields_defaults() {
        let config = Config::parse("").expect("empty config must parse");
        assert_eq!(config.server.bind.port(), DEFAULT_PORT);
        assert_eq!(config.log.format, LogFormat::Pretty);
    }

    #[test]
    fn example_config_is_valid() {
        let raw = include_str!("../../../config/sofarr.example.toml");
        Config::parse(raw).expect("config/sofarr.example.toml must stay valid");
    }

    #[test]
    fn full_config_parses() {
        let config = Config::parse(
            "[automation]\nmode = \"live\"\n[rss]\ninterval_minutes = 15\n\
             [tmdb]\napi_key = \"k\"\n[[indexer]]\nname = \"a\"\nurl = \"http://i/api\"\napi_key = \"k\"\n",
        )
        .expect("valid");
        assert_eq!(config.automation.mode, Mode::Live);
        assert_eq!(config.rss.interval_minutes, 15);
        assert_eq!(config.indexers[0].categories, [2000]);
        assert!(
            Config::parse("[[indexer]]\nname = \"a\"\nurl = \"u\"\napi_key = \"k\"\n[[indexer]]\nname = \"a\"\nurl = \"u\"\napi_key = \"k\"\n")
                .is_err()
        );
    }

    #[test]
    fn maps_download_paths() {
        let config = Config::parse(
            "[[download.path_map]]\nremote = \"/downloads/\"\nlocal = \"/data/usenet\"\n",
        )
        .expect("valid");
        assert_eq!(
            config.download.map_path("/downloads/completed/movies/A"),
            PathBuf::from("/data/usenet/completed/movies/A")
        );
        assert_eq!(
            config.download.map_path("/downloadsx/a"),
            PathBuf::from("/downloadsx/a")
        );
        assert_eq!(config.download.check_interval_minutes, 2);
    }

    #[test]
    fn backup_settings_are_checked() {
        let config = Config::parse("").expect("defaults");
        assert_eq!(config.backup.interval_hours, 24);
        assert_eq!(config.backup.keep, 7);
        assert_eq!(config.backup.dir, PathBuf::from("/config/backups"));
        let config =
            Config::parse("[backup]\ninterval_hours = 0\nkeep = 1\ndir = \"/b\"\n").expect("valid");
        assert_eq!((config.backup.interval_hours, config.backup.keep), (0, 1));
        for (raw, key) in [
            ("keep = 0", "keep"),
            ("keep = -3", "keep"),
            ("keep = 2.5", "keep"),
            ("interval_hours = -1", "interval_hours"),
            ("interval_hours = 1.5", "interval_hours"),
            ("interval_hours = \"24\"", "interval_hours"),
        ] {
            let error = Config::parse(&format!("[backup]\n{raw}\n"))
                .err()
                .unwrap_or_else(|| panic!("{raw} must be rejected"));
            let message = format!("{error:#}");
            assert!(
                message.contains(&format!("[backup] {key} muss")),
                "{raw}: {message}"
            );
        }
    }

    #[test]
    fn subtitle_settings_have_defaults_and_are_checked() {
        let config = Config::parse("").expect("defaults");
        assert_eq!(config.subtitles.languages, ["de", "en"]);
        assert_eq!(config.subtitles.interval_hours, 12);
        assert_eq!(config.subtitles.enabled, None);
        assert!(config.opensubtitles.is_none());
        let config = Config::parse(
            "[subtitles]
languages = [\"de\"]
interval_hours = 6
enabled = false
             [opensubtitles]
api_key = \"k\"
username = \"u\"
password = \"p\"
",
        )
        .expect("valid");
        assert_eq!(config.subtitles.languages, ["de"]);
        assert_eq!(config.subtitles.enabled, Some(false));
        let account = config.opensubtitles.expect("account");
        assert_eq!(account.url, "https://api.opensubtitles.com/api/v1");
        assert_eq!(account.pause_ms, 250);
        assert!(!format!("{account:?}").contains("\"p\""));
        for bad in ["\"deu\"", "\"DE\"", "\"xx\""] {
            let error = Config::parse(&format!(
                "[subtitles]
languages = [{bad}]
"
            ))
            .err()
            .unwrap_or_else(|| panic!("{bad} must be rejected"));
            assert!(
                format!("{error:#}").contains("[subtitles] languages"),
                "{error:#}"
            );
        }
        assert!(
            Config::parse(
                "[opensubtitles]
api_key = \"k\"
"
            )
            .is_err()
        );
        assert!(
            Config::parse(
                "[subtitles]
sprachen = []
"
            )
            .is_err()
        );
    }

    #[test]
    fn tmdb_and_tvdb_api_roots_default_to_the_real_ones() {
        let config = Config::parse(
            "[tmdb]
api_key = \"k\"
[tvdb]
api_key = \"k\"
",
        )
        .expect("valid");
        assert_eq!(
            config.tmdb.expect("tmdb").url,
            "https://api.themoviedb.org/3"
        );
        assert_eq!(
            config.tvdb.expect("tvdb").url,
            "https://api4.thetvdb.com/v4"
        );
        let config = Config::parse(
            "[tmdb]
api_key = \"k\"
url = \"http://127.0.0.1:9/3\"
             [tvdb]
api_key = \"k\"
url = \"http://127.0.0.1:9/tvdb\"
",
        )
        .expect("valid");
        assert_eq!(config.tmdb.expect("tmdb").url, "http://127.0.0.1:9/3");
        assert_eq!(config.tvdb.expect("tvdb").url, "http://127.0.0.1:9/tvdb");
    }

    #[test]
    fn reencode_thresholds_have_defaults_and_are_checked() {
        // Spec reencode-rule AC-09, AC-10.
        let config = Config::parse("").expect("defaults");
        let thresholds = config.reencode.thresholds();
        assert_eq!(
            (thresholds.p720, thresholds.p1080, thresholds.p2160),
            (30.0, 60.0, 150.0)
        );
        let example = Config::parse(include_str!("../../../config/sofarr.example.toml"))
            .expect("example config");
        assert_eq!(example.reencode.thresholds(), thresholds);
        assert!(
            include_str!("../../../config/sofarr.example.toml").contains("[reencode]"),
            "the example shows the section"
        );
        let config = Config::parse(
            "[reencode]\nmax_mb_per_minute_720p = 12.5\nmax_mb_per_minute_1080p = 45\n\
             max_mb_per_minute_2160p = 0\n",
        )
        .expect("valid");
        let thresholds = config.reencode.thresholds();
        assert_eq!(
            (thresholds.p720, thresholds.p1080, thresholds.p2160),
            (12.5, 45.0, 0.0)
        );
        for key in [
            "max_mb_per_minute_720p",
            "max_mb_per_minute_1080p",
            "max_mb_per_minute_2160p",
        ] {
            for value in ["-1", "-0.5", "nan", "inf", "\"viel\"", "true"] {
                let raw = format!("[reencode]\n{key} = {value}\n");
                let error = Config::parse(&raw)
                    .err()
                    .unwrap_or_else(|| panic!("{key} = {value} must be rejected"));
                let message = format!("{error:#}");
                assert!(message.contains(key), "{key} = {value}: {message}");
            }
        }
        let error = Config::parse("[reencode]\nmax_mb_per_minute = 3\n").expect_err("unknown key");
        assert!(format!("{error:#}").contains("max_mb_per_minute"));
    }

    #[test]
    fn reencode_encoder_settings_have_defaults_and_are_checked() {
        // Spec reencode-file AC-16.
        let r = Config::parse("").expect("defaults").reencode;
        assert_eq!(
            (
                r.crf,
                r.preset.as_str(),
                r.threads,
                r.min_saving_percent,
                r.timeout_hours
            ),
            (22, "medium", 0, 20, 24)
        );
        let example = Config::parse(include_str!("../../../config/sofarr.example.toml"))
            .expect("example config")
            .reencode;
        assert_eq!(
            (example.crf, example.preset.as_str(), example.threads),
            (22, "medium", 0)
        );
        assert_eq!(
            (example.min_saving_percent, example.timeout_hours),
            (20, 24)
        );
        // Spec reencode-job AC-07: the job is off unless switched on.
        assert!(!r.enabled);
        assert!(!example.enabled);
        assert!(
            include_str!("../../../config/sofarr.example.toml").contains("enabled = false   "),
            "the example shows the switch"
        );
        assert!(
            Config::parse("[reencode]\nenabled = true\n")
                .expect("valid")
                .reencode
                .enabled
        );
        for key in [
            "crf",
            "preset",
            "threads",
            "min_saving_percent",
            "timeout_hours",
        ] {
            assert!(
                include_str!("../../../config/sofarr.example.toml").contains(&format!("{key} =")),
                "the example shows {key}"
            );
        }
        let r = Config::parse(
            "[reencode]\ncrf = 0\npreset = \"placebo\"\nthreads = 4\nmin_saving_percent = 99\n\
             timeout_hours = 1\n",
        )
        .expect("valid")
        .reencode;
        assert_eq!((r.crf, r.preset.as_str(), r.threads), (0, "placebo", 4));
        assert_eq!((r.min_saving_percent, r.timeout_hours), (99, 1));
        for (raw, key) in [
            ("crf = 52", "crf"),
            ("crf = -1", "crf"),
            ("preset = \"schnell\"", "preset"),
            ("preset = \"Medium\"", "preset"),
            ("threads = -2", "threads"),
            ("min_saving_percent = 0", "min_saving_percent"),
            ("min_saving_percent = 100", "min_saving_percent"),
            ("timeout_hours = 0", "timeout_hours"),
        ] {
            let error = Config::parse(&format!("[reencode]\n{raw}\n"))
                .err()
                .unwrap_or_else(|| panic!("{raw} must be rejected"));
            let message = format!("{error:#}");
            assert!(message.contains(key), "{raw}: {message}");
        }
    }

    #[test]
    fn reencode_audio_settings_have_defaults_and_are_checked() {
        // Spec reencode-audio AC-01, AC-03, AC-04.
        let r = Config::parse("").expect("defaults").reencode;
        assert!(r.convert_lossless_audio);
        assert_eq!(r.audio_bitrate_kbps, 640);
        let example = Config::parse(include_str!("../../../config/sofarr.example.toml"))
            .expect("example config")
            .reencode;
        assert!(example.convert_lossless_audio);
        assert_eq!(example.audio_bitrate_kbps, 640);
        for key in ["convert_lossless_audio =", "audio_bitrate_kbps ="] {
            assert!(
                include_str!("../../../config/sofarr.example.toml").contains(key),
                "{key}"
            );
        }
        let r = Config::parse(
            "[reencode]\nconvert_lossless_audio = false\naudio_bitrate_kbps = 1024\n",
        )
        .expect("valid")
        .reencode;
        assert!(!r.convert_lossless_audio);
        assert_eq!(r.audio_bitrate_kbps, 1024);
        for value in ["0", "500", "6144", "-1"] {
            let error = Config::parse(&format!("[reencode]\naudio_bitrate_kbps = {value}\n"))
                .err()
                .unwrap_or_else(|| panic!("{value} must be rejected"));
            assert!(
                format!("{error:#}").contains("audio_bitrate_kbps"),
                "{value}"
            );
        }
    }

    #[test]
    fn keep_dynamic_hdr_is_on_by_default_and_checked() {
        // Spec reencode-dynamic-hdr AC-11.
        assert!(
            Config::parse("")
                .expect("defaults")
                .reencode
                .keep_dynamic_hdr
        );
        let example = include_str!("../../../config/sofarr.example.toml");
        assert!(example.contains("keep_dynamic_hdr = true"));
        assert!(
            Config::parse(example)
                .expect("example config")
                .reencode
                .keep_dynamic_hdr
        );
        let off = Config::parse("[reencode]\nkeep_dynamic_hdr = false\n").expect("valid");
        assert!(!off.reencode.keep_dynamic_hdr);
        for value in ["\"ja\"", "1", "\"true\""] {
            let error = Config::parse(&format!("[reencode]\nkeep_dynamic_hdr = {value}\n"))
                .err()
                .unwrap_or_else(|| panic!("{value} must be rejected"));
            assert!(
                format!("{error:#}").contains("keep_dynamic_hdr"),
                "{value}: {error:#}"
            );
        }
    }

    #[test]
    fn trailer_settings_have_defaults_and_are_checked() {
        let config = Config::parse("").expect("defaults");
        let t = &config.trailers;
        assert!(t.enabled);
        assert_eq!(t.languages, ["de", "en"]);
        assert_eq!((t.max_height, t.per_day), (1080, 20));
        assert_eq!(t.yt_dlp, PathBuf::from("yt-dlp"));
        let config = Config::parse(
            "[trailers]\nenabled = false\nlanguages = [\"en\"]\nmax_height = 720\n\
             per_day = 0\nyt_dlp = \"/usr/bin/yt-dlp\"\n",
        )
        .expect("valid");
        assert!(!config.trailers.enabled);
        assert_eq!(config.trailers.per_day, 0);
        for (raw, key) in [
            ("languages = [\"DE\"]", "languages"),
            ("languages = [\"de-DE\"]", "languages"),
            ("languages = [\"de,null\"]", "languages"),
            ("max_height = 0", "max_height"),
            ("yt_dlp = \"\"", "yt_dlp"),
        ] {
            let error = Config::parse(&format!("[trailers]\n{raw}\n"))
                .err()
                .unwrap_or_else(|| panic!("{raw} must be rejected"));
            let message = format!("{error:#}");
            assert!(
                message.contains(&format!("[trailers] {key}")),
                "{raw}: {message}"
            );
        }
        assert!(Config::parse("[trailers]\nper_dya = 3\n").is_err());
    }

    #[test]
    fn unknown_keys_are_rejected() {
        assert!(Config::parse("[server]\nbnid = \"0.0.0.0:1\"").is_err());
    }
}
