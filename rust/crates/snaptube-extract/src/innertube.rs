//! Innertube player client — port of `InnertubeClient.kt` (EXTRACTOR-RE
//! §2.2), plus the `YtcfgProvider` and `VisitorDataProvider` from the same
//! file (§2.1/§2.2). Behaviour-faithful: JSON is `serde_json::Value`, and
//! all HTTP goes through the [`HttpTransport`] seam.
//!
//! Only two Innertube endpoints live in this layer: `player` and
//! `reel/reel_item_watch`. There is no `key=` query parameter; browse /
//! search / next belong to the data-adapter layer.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use regex::Regex;
use serde_json::{Map, Value};
use sha1::{Digest, Sha1};

use crate::clients::YouTubeClientConfig;
use crate::cookies;
use crate::error::{codes, ExtractError, ExtractResult, ExtractionException};
use crate::framework::PageContext;
use crate::transport::HttpTransport;

/// The Innertube player client, generic over its HTTP transport.
pub struct InnertubeClient<T: HttpTransport> {
    transport: T,
}

impl<T: HttpTransport> InnertubeClient<T> {
    /// Header seed UA from §2.2 (clients without a UA override keep this).
    /// The double space in `Linux;  Android` is verbatim from the Kotlin
    /// source.
    pub const SEED_USER_AGENT: &str = "Mozilla/5.0 (Linux;  Android 6.0; Nexus 5 Build/MRA58N) AppleWebKit/537.36 (KHTML, like Gecko) Version/4.0 Chrome/79.0.3945.116 Mobile Safari/537.36";

    pub const DEFAULT_HOST: &str = "www.youtube.com";

    pub fn new(transport: T) -> Self {
        Self { transport }
    }

    /// Player endpoint per §2.2; REEL_API_ANDROID uses the reel endpoint
    /// on youtubei.googleapis.com.
    pub fn player_endpoint(&self, config: &YouTubeClientConfig) -> String {
        if matches!(config, YouTubeClientConfig::ReelApiAndroid) {
            // `$fields` is a literal query key, not a format placeholder.
            return "https://youtubei.googleapis.com/youtubei/v1/reel/reel_item_watch?prettyPrint=false&$fields=playerResponse"
                .to_string();
        }
        let host = config.spec().host.unwrap_or(Self::DEFAULT_HOST);
        format!("https://{host}/youtubei/v1/player?prettyPrint=false")
    }

    /// Request context per §2.2 (`getRequestContext` +
    /// `updateContextLanguage`): for WEB_EMBEDDED / TV_API / ONESIE_TV_API
    /// the ytcfg `INNERTUBE_CONTEXT` is used verbatim, then `hl` is patched
    /// and `adSignalsInfo: {}` ensured. Otherwise a minimal
    /// `{client:{clientName, clientVersion, hl, +contextFields}}` is built.
    /// `gl` is never set by the extractor (§2.1).
    pub fn build_context(
        &self,
        config: &YouTubeClientConfig,
        ytcfg_context: Option<&Value>,
        language_tag: &str,
    ) -> Value {
        let hl = if language_tag.trim().is_empty() {
            "en"
        } else {
            language_tag
        };
        let spec = config.spec();
        let use_ytcfg_verbatim = ytcfg_context.is_some()
            && matches!(
                config,
                YouTubeClientConfig::WebEmbedded
                    | YouTubeClientConfig::TvApi
                    | YouTubeClientConfig::OnesieTvApi
            );
        let base: Map<String, Value> = if use_ytcfg_verbatim {
            ytcfg_context
                .and_then(Value::as_object)
                .cloned()
                .unwrap_or_default()
        } else {
            let mut client = Map::new();
            client.insert(
                "clientName".to_string(),
                Value::String(spec.client_name.to_string()),
            );
            client.insert(
                "clientVersion".to_string(),
                Value::String(spec.client_version.to_string()),
            );
            client.insert("hl".to_string(), Value::String(hl.to_string()));
            for (key, value) in spec.context_fields {
                client.insert(key.to_string(), Value::String(value.to_string()));
            }
            let mut base = Map::new();
            base.insert("client".to_string(), Value::Object(client));
            base
        };
        // Patch hl inside client and ensure adSignalsInfo:{} at the
        // context level.
        let client_obj = base.get("client").and_then(Value::as_object);
        let mut out = Map::new();
        for (key, value) in &base {
            if key != "client" && key != "adSignalsInfo" {
                out.insert(key.clone(), value.clone());
            }
        }
        let mut client = Map::new();
        if let Some(client_obj) = client_obj {
            for (key, value) in client_obj {
                if key != "hl" {
                    client.insert(key.clone(), value.clone());
                }
            }
        } else {
            client.insert(
                "clientName".to_string(),
                Value::String(spec.client_name.to_string()),
            );
            client.insert(
                "clientVersion".to_string(),
                Value::String(spec.client_version.to_string()),
            );
            for (key, value) in spec.context_fields {
                client.insert(key.to_string(), Value::String(value.to_string()));
            }
        }
        client.insert("hl".to_string(), Value::String(hl.to_string()));
        out.insert("client".to_string(), Value::Object(client));
        out.insert("adSignalsInfo".to_string(), Value::Object(Map::new()));
        Value::Object(out)
    }

    /// Player request body per §2.2 (`preparePlayerApiBody`).
    ///
    /// `ytcfg_context` / `language_tag` route the ytcfg context through
    /// [`Self::build_context`] for [`Self::fetch_player`]; direct callers
    /// may omit them.
    #[allow(clippy::too_many_arguments)]
    pub fn build_player_body(
        &self,
        video_id: &str,
        config: &YouTubeClientConfig,
        visitor_data: Option<&str>,
        signature_timestamp: Option<i64>,
        po_token: Option<&str>,
        encrypted_host_flags: Option<&str>,
        ytcfg_context: Option<&Value>,
        language_tag: &str,
    ) -> Value {
        let mut context_obj = self.build_context(config, ytcfg_context, language_tag);
        // §2.5A: when a player PO token is attached, visitorData is also
        // written into body.context.client.visitorData.
        if let (Some(_), Some(visitor)) = (po_token, visitor_data) {
            if !visitor.trim().is_empty() {
                if let Some(context_map) = context_obj.as_object() {
                    let client_obj = context_map.get("client").and_then(Value::as_object);
                    let mut new_context = Map::new();
                    for (key, value) in context_map {
                        if key != "client" {
                            new_context.insert(key.clone(), value.clone());
                        }
                    }
                    let mut new_client = Map::new();
                    if let Some(client_obj) = client_obj {
                        for (key, value) in client_obj {
                            if key != "visitorData" {
                                new_client.insert(key.clone(), value.clone());
                            }
                        }
                    }
                    new_client.insert(
                        "visitorData".to_string(),
                        Value::String(visitor.to_string()),
                    );
                    new_context.insert("client".to_string(), Value::Object(new_client));
                    context_obj = Value::Object(new_context);
                }
            }
        }
        let spec = config.spec();
        let mut content_playback = Map::new();
        if let Some(sts) = signature_timestamp {
            content_playback.insert("signatureTimestamp".to_string(), Value::from(sts));
        }
        content_playback.insert(
            "html5Preference".to_string(),
            Value::String("HTML5_PREF_WANTS".to_string()),
        );
        if let Some(flags) = encrypted_host_flags {
            if !flags.is_empty() {
                content_playback.insert(
                    "encryptedHostFlags".to_string(),
                    Value::String(flags.to_string()),
                );
            }
        }
        // isInlinePlaybackNoAd: TV_SAMSUNG only (§2.2).
        if matches!(config, YouTubeClientConfig::TvSamsung) {
            content_playback.insert("isInlinePlaybackNoAd".to_string(), Value::Bool(true));
        }
        let mut playback_context = Map::new();
        playback_context.insert(
            "contentPlaybackContext".to_string(),
            Value::Object(content_playback),
        );
        let mut body = Map::new();
        body.insert("context".to_string(), context_obj);
        body.insert(
            "videoId".to_string(),
            Value::String(video_id.to_string()),
        );
        // params only when playerParams is non-empty (only
        // ONESIE_ANDROID_X86, §2.1).
        if let Some(params) = spec.player_params {
            if !params.is_empty() {
                body.insert("params".to_string(), Value::String(params.to_string()));
            }
        }
        body.insert("contentCheckOk".to_string(), Value::Bool(true));
        body.insert("racyCheckOk".to_string(), Value::Bool(true));
        body.insert(
            "playbackContext".to_string(),
            Value::Object(playback_context),
        );
        if matches!(config, YouTubeClientConfig::ReelApiAndroid) {
            let mut player_request = Map::new();
            player_request.insert(
                "videoId".to_string(),
                Value::String(video_id.to_string()),
            );
            body.insert("playerRequest".to_string(), Value::Object(player_request));
            body.insert("disablePlayerResponse".to_string(), Value::Bool(false));
        }
        // serviceIntegrityDimensions is the player-POT slot (§2.5A).
        if let Some(token) = po_token {
            let mut dimensions = Map::new();
            dimensions.insert("poToken".to_string(), Value::String(token.to_string()));
            body.insert(
                "serviceIntegrityDimensions".to_string(),
                Value::Object(dimensions),
            );
        }
        Value::Object(body)
    }

    /// API headers per §2.2 (`generateApiHeaders` + `ClientConfig.getHeaders`),
    /// in the Kotlin LinkedHashMap insertion order. `sapisid_hash` is
    /// `(unix_seconds, sapisid)`; the SAPISIDHASH value is computed here
    /// and only sent when the client supports login auth.
    pub fn build_headers(
        &self,
        config: &YouTubeClientConfig,
        cookie_header: Option<&str>,
        visitor_data: Option<&str>,
        sapisid_hash: Option<(i64, String)>,
    ) -> Vec<(String, String)> {
        let spec = config.spec();
        let host = spec.host.unwrap_or(Self::DEFAULT_HOST);
        let mut headers: Vec<(String, String)> = Vec::new();
        // Seed UA first; the client UA overrides only when non-empty, so
        // DESKTOP / WEB_CREATOR etc. keep the Nexus 5 seed (§2.2).
        let mut user_agent = Self::SEED_USER_AGENT;
        if let Some(client_ua) = spec.user_agent {
            if !client_ua.is_empty() {
                user_agent = client_ua;
            }
        }
        headers.push(("User-Agent".to_string(), user_agent.to_string()));
        if let Some(cookie) = cookie_header {
            if !cookie.trim().is_empty() {
                headers.push(("Cookie".to_string(), cookie.to_string()));
            }
        }
        headers.push((
            "Content-Type".to_string(),
            "application/json".to_string(),
        ));
        headers.push(("Origin".to_string(), format!("https://{host}")));
        if spec.innertube_client_name > 0 {
            headers.push((
                "X-Youtube-Client-Name".to_string(),
                spec.innertube_client_name.to_string(),
            ));
            headers.push((
                "X-Youtube-Client-Version".to_string(),
                spec.client_version.to_string(),
            ));
        }
        let mut sent_auth = false;
        if spec.login_auth_support {
            if let Some((unix_seconds, sapisid)) = &sapisid_hash {
                headers.push((
                    "Authorization".to_string(),
                    format!(
                        "SAPISIDHASH {}",
                        Self::sapisid_hash(*unix_seconds, sapisid, host)
                    ),
                ));
                headers.push(("X-Origin".to_string(), format!("https://{host}")));
                sent_auth = true;
            }
        }
        if config.need_visitor_data_header() && !sent_auth {
            if let Some(visitor) = visitor_data {
                if !visitor.trim().is_empty() {
                    headers.push(("X-Goog-Visitor-Id".to_string(), visitor.to_string()));
                }
            }
        }
        headers
    }

    /// SAPISIDHASH per §2.2: `"<ts>_<sha1hex("<ts> <sapisid> https://<host>")>"`.
    pub fn sapisid_hash(unix_seconds: i64, sapisid: &str, host: &str) -> String {
        let input = format!("{unix_seconds} {sapisid} https://{host}");
        let mut hasher = Sha1::new();
        hasher.update(input.as_bytes());
        let digest = hasher.finalize();
        let mut hex = String::with_capacity(digest.len() * 2);
        for byte in digest {
            hex.push_str(&format!("{byte:02x}"));
        }
        format!("{unix_seconds}_{hex}")
    }

    /// POST the player request and return the parsed response.
    /// Non-2xx -> [`ExtractionException`] with ERR_HTTP_ERROR (18);
    /// an unparseable body -> ERR_PARSE (6).
    pub async fn fetch_player(
        &self,
        video_id: &str,
        config: &YouTubeClientConfig,
        ctx: &PageContext,
        ytcfg: Option<&YtcfgSnapshot>,
        visitor_data: Option<&str>,
        po_token: Option<&str>,
    ) -> ExtractResult<Value> {
        let cookie_header = cookies::read_cookie_header(&ctx.cookies_path);
        let sapisid = cookie_header.as_deref().and_then(cookies::extract_sapisid);
        let sapisid_pair = sapisid.map(|value| (unix_now_seconds(), value));
        let headers = self.build_headers(
            config,
            cookie_header.as_deref(),
            visitor_data,
            sapisid_pair,
        );
        let body = self.build_player_body(
            video_id,
            config,
            visitor_data,
            ytcfg.and_then(|snapshot| snapshot.signature_timestamp),
            po_token,
            ytcfg.and_then(|snapshot| snapshot.encrypted_host_flags.as_deref()),
            ytcfg.and_then(|snapshot| snapshot.context_client.as_ref()),
            &ctx.locale_language_tag,
        );
        let response = self
            .transport
            .post(&self.player_endpoint(config), headers, body.to_string())
            .await?;
        if !(200..=299).contains(&response.status) {
            return Err(ExtractionException {
                error: ExtractError::IoException,
                code: codes::ERR_HTTP_ERROR,
                message: format!(
                    "Innertube player HTTP {} for client {}",
                    response.status,
                    config.spec().client_name
                ),
            });
        }
        match serde_json::from_str::<Value>(&response.body) {
            Ok(value) if value.is_object() => Ok(value),
            _ => Err(ExtractionException {
                error: ExtractError::Other,
                code: codes::ERR_PARSE,
                message: format!(
                    "Innertube player response is not JSON for client {}",
                    config.spec().client_name
                ),
            }),
        }
    }
}

/// Current unix time in whole seconds (Kotlin `System.currentTimeMillis() / 1000`).
fn unix_now_seconds() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs() as i64)
        .unwrap_or(0)
}

/// Snapshot of one client's ytcfg page (§2.2). `context_client` holds the
/// raw `INNERTUBE_CONTEXT` object.
#[derive(Debug, Clone, PartialEq)]
pub struct YtcfgSnapshot {
    pub raw_json: Value,
    pub context_client: Option<Value>,
    pub visitor_data: Option<String>,
    pub encrypted_host_flags: Option<String>,
    pub signature_timestamp: Option<i64>,
}

fn ytcfg_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| {
        Regex::new(r"(?s)ytcfg\.set\s*\(\s*(\{.+?\})\s*\)\s*;").expect("static ytcfg regex")
    })
}

fn sts_json_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN.get_or_init(|| Regex::new(r#""STS"\s*:\s*(\d+)"#).expect("static STS regex"))
}

fn sts_assignment_pattern() -> &'static Regex {
    static PATTERN: OnceLock<Regex> = OnceLock::new();
    PATTERN
        .get_or_init(|| Regex::new(r"signatureTimestamp[=:](\d+)").expect("static STS regex"))
}

/// Kotlin `JsonPrimitive.contentOrNull`: the string content of a string /
/// number / boolean primitive, `None` for null, objects and arrays.
fn str_or_null(value: Option<&Value>) -> Option<String> {
    match value {
        Some(Value::String(text)) => Some(text.clone()),
        Some(Value::Number(number)) => Some(number.to_string()),
        Some(Value::Bool(flag)) => Some(flag.to_string()),
        _ => None,
    }
}

/// Cache key for a client config: the enum is not required to be `Hash`,
/// so the cache is keyed by a fingerprint of the full client spec (two
/// configs with identical specs would issue identical ytcfg requests).
fn ytcfg_cache_key(config: &YouTubeClientConfig) -> String {
    let spec = config.spec();
    format!(
        "{}|{}|{:?}|{}|{}|{}|{}|{}|{}|{}|{}|{}|{:?}|{:?}|{:?}",
        spec.client_name,
        spec.client_version,
        spec.host,
        spec.require_js_player,
        spec.gvs_pot_required,
        spec.login_auth_support,
        spec.innertube_client_name,
        spec.support_multi_audio_tracks,
        spec.player_pot_required,
        spec.player_pot_recommended,
        spec.deprecated,
        spec.use_sabr_link,
        spec.player_params,
        spec.user_agent,
        spec.context_fields,
    )
}

/// ytcfg sourcing per §2.2: DESKTOP -> youtube.com home, WEB_EMBEDDED ->
/// embed page (Referer reddit), WEB_MUSIC_API -> music.youtube.com,
/// TV_API / ONESIE_TV_API -> youtube.com/tv; every other client falls
/// back to DESKTOP's ytcfg. Results are cached per client config.
pub struct YtcfgProvider<T: HttpTransport> {
    transport: T,
    cache: Mutex<HashMap<String, YtcfgSnapshot>>,
}

impl<T: HttpTransport> YtcfgProvider<T> {
    /// Referer sent when fetching the WEB_EMBEDDED ytcfg page (§2.2).
    pub const EMBEDDED_REFERER_URL: &str = "https://www.reddit.com/";

    pub fn new(transport: T) -> Self {
        Self {
            transport,
            cache: Mutex::new(HashMap::new()),
        }
    }

    /// ytcfg page URL for a client; `None` means "fall back to DESKTOP" (§2.2).
    pub fn ytcfg_url(&self, config: &YouTubeClientConfig, video_id: &str) -> Option<String> {
        match config {
            YouTubeClientConfig::Desktop => Some("https://www.youtube.com".to_string()),
            YouTubeClientConfig::WebEmbedded => {
                Some(format!("https://www.youtube.com/embed/{video_id}?html5=1"))
            }
            YouTubeClientConfig::WebMusicApi => Some("https://music.youtube.com".to_string()),
            YouTubeClientConfig::TvApi | YouTubeClientConfig::OnesieTvApi => {
                Some("https://www.youtube.com/tv".to_string())
            }
            _ => None,
        }
    }

    /// Fetch (and cache) the ytcfg snapshot for a client; any failure
    /// yields `None`, as in the Kotlin `runCatching` chain.
    pub async fn fetch(
        &self,
        video_id: &str,
        config: &YouTubeClientConfig,
    ) -> Option<YtcfgSnapshot> {
        let key = ytcfg_cache_key(config);
        if let Some(snapshot) = self.cache.lock().unwrap().get(&key).cloned() {
            return Some(snapshot);
        }
        let Some(url) = self.ytcfg_url(config, video_id) else {
            // Fall back to DESKTOP's ytcfg (§2.2), but cache it under
            // this client too.
            let desktop = Box::pin(self.fetch(video_id, &YouTubeClientConfig::Desktop)).await?;
            self.cache.lock().unwrap().insert(key, desktop.clone());
            return Some(desktop);
        };
        let mut headers = vec![(
            "User-Agent".to_string(),
            InnertubeClient::<T>::SEED_USER_AGENT.to_string(),
        )];
        if matches!(config, YouTubeClientConfig::WebEmbedded) {
            headers.push(("Referer".to_string(), Self::EMBEDDED_REFERER_URL.to_string()));
        }
        let html = self.transport.get_text(&url, headers).await.ok()?;
        let snapshot = self.parse_ytcfg(&html, config)?;
        self.cache.lock().unwrap().insert(key, snapshot.clone());
        Some(snapshot)
    }

    /// Pure ytcfg extraction from a page's HTML (§2.2).
    pub fn parse_ytcfg(&self, html: &str, config: &YouTubeClientConfig) -> Option<YtcfgSnapshot> {
        let captures = ytcfg_pattern().captures(html)?;
        let raw_value: Value = serde_json::from_str(captures.get(1)?.as_str()).ok()?;
        let raw = raw_value.as_object()?.clone();
        let mut context = raw
            .get("INNERTUBE_CONTEXT")
            .and_then(Value::as_object)
            .cloned();
        // For TV_API, INNERTUBE_CONTEXT.client.configInfo.appInstallData
        // is stripped before caching (§2.2).
        if matches!(config, YouTubeClientConfig::TvApi) {
            if let Some(context_obj) = context.take() {
                context = Some(strip_app_install_data(&context_obj));
            }
        }
        let visitor_data = extract_visitor_data(&raw, context.as_ref());
        let encrypted_host_flags = str_or_null(raw.get("encryptedHostFlags")).or_else(|| {
            str_or_null(
                context
                    .as_ref()
                    .and_then(|context_obj| context_obj.get("encryptedHostFlags")),
            )
        });
        let signature_timestamp = [sts_json_pattern(), sts_assignment_pattern()]
            .into_iter()
            .find_map(|pattern| {
                pattern
                    .captures(html)
                    .and_then(|caps| caps.get(1))
                    .and_then(|group| group.as_str().parse::<i64>().ok())
            });
        Some(YtcfgSnapshot {
            raw_json: Value::Object(raw),
            context_client: context.map(Value::Object),
            visitor_data,
            encrypted_host_flags,
            signature_timestamp,
        })
    }
}

/// visitorData extraction order (§2.1): VISITOR_DATA ->
/// INNERTUBE_CONTEXT.client.visitorData -> responseContext.visitorData.
fn extract_visitor_data(
    raw: &Map<String, Value>,
    context: Option<&Map<String, Value>>,
) -> Option<String> {
    if let Some(value) = str_or_null(raw.get("VISITOR_DATA")) {
        return Some(value);
    }
    if let Some(context_obj) = context {
        let client = context_obj.get("client").and_then(Value::as_object);
        if let Some(value) = str_or_null(client.and_then(|client| client.get("visitorData"))) {
            return Some(value);
        }
    }
    let response_context = raw.get("responseContext").and_then(Value::as_object);
    str_or_null(response_context.and_then(|ctx| ctx.get("visitorData")))
}

/// Removes `client.configInfo.appInstallData` from a ytcfg context
/// (TV_API only, §2.2); contexts without that path are returned unchanged.
fn strip_app_install_data(context: &Map<String, Value>) -> Map<String, Value> {
    let Some(client) = context.get("client").and_then(Value::as_object) else {
        return context.clone();
    };
    let Some(config_info) = client.get("configInfo").and_then(Value::as_object) else {
        return context.clone();
    };
    let mut new_config_info = config_info.clone();
    new_config_info.remove("appInstallData");
    let mut new_client = client.clone();
    new_client.insert("configInfo".to_string(), Value::Object(new_config_info));
    let mut out = context.clone();
    out.insert("client".to_string(), Value::Object(new_client));
    out
}

/// Process-global cached visitorData (§2.1 step 1 / YoutubeParsingHelper.f()).
static GLOBAL_VISITOR_DATA: OnceLock<Mutex<Option<String>>> = OnceLock::new();

fn global_visitor_data() -> &'static Mutex<Option<String>> {
    GLOBAL_VISITOR_DATA.get_or_init(|| Mutex::new(None))
}

fn global_visitor_data_get() -> Option<String> {
    global_visitor_data().lock().unwrap().clone()
}

/// Fills the global cache only when it is still empty (Kotlin:
/// `if (globalCachedVisitorData == null) globalCachedVisitorData = vd`).
fn global_visitor_data_fill(value: &str) {
    let mut slot = global_visitor_data().lock().unwrap();
    if slot.is_none() {
        *slot = Some(value.to_string());
    }
}

/// visitorData resolution per §2.1 (`Parser.obtainVisitorData`):
///  1. GVS-POT-required clients -> process-global cached value only, no fetch.
///  2. ONESIE_ANDROID_X86 -> fetch with a 3 s lock timeout.
///  3. Embedded clients -> from that client's ytcfg.
///  4. Otherwise a per-instance cache filled from ytcfg extraction.
pub struct VisitorDataProvider<T: HttpTransport> {
    transport: T,
    instance_cache: Mutex<Option<String>>,
    fetch_mutex: tokio::sync::Mutex<()>,
}

impl<T: HttpTransport> VisitorDataProvider<T> {
    const CHROME_127_MAC_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/127.0.0.0 Safari/537.36";

    const VISITOR_ID_URL: &str = "https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false";

    pub fn new(transport: T) -> Self {
        Self {
            transport,
            instance_cache: Mutex::new(None),
            fetch_mutex: tokio::sync::Mutex::new(()),
        }
    }

    pub async fn obtain_visitor_data(
        &self,
        config: &YouTubeClientConfig,
        ytcfg: Option<&YtcfgSnapshot>,
    ) -> Option<String> {
        // (1) GVS-required: global cache only, never triggers a fetch.
        if config.spec().gvs_pot_required {
            return global_visitor_data_get();
        }
        // (2) ONESIE_ANDROID_X86: fetch-with-lock (3 s timeout, §2.1).
        if matches!(config, YouTubeClientConfig::OnesieAndroidX86) {
            return self.fetch_fresh_visitor_data().await;
        }
        // (3) Embedded clients: from their own ytcfg.
        if matches!(
            config,
            YouTubeClientConfig::WebEmbedded
                | YouTubeClientConfig::TvEmbedded
                | YouTubeClientConfig::YoutubewebEmbedPlayer
        ) {
            let visitor = ytcfg.and_then(|snapshot| snapshot.visitor_data.clone());
            if let Some(visitor) = &visitor {
                *self.instance_cache.lock().unwrap() = Some(visitor.clone());
                global_visitor_data_fill(visitor);
            }
            return visitor;
        }
        // (4) Per-instance cache, filled from ytcfg extraction.
        if let Some(cached) = self.instance_cache.lock().unwrap().clone() {
            return Some(cached);
        }
        let visitor = ytcfg.and_then(|snapshot| snapshot.visitor_data.clone());
        if let Some(visitor) = &visitor {
            *self.instance_cache.lock().unwrap() = Some(visitor.clone());
            global_visitor_data_fill(visitor);
        }
        visitor
    }

    /// Fresh visitorData via POST /youtubei/v1/visitor_id with the
    /// synthetic WEB body/headers from §2.1 (`YoutubeParsingHelper.h()`),
    /// cached behind a lock with a 3 s timeout.
    pub async fn fetch_fresh_visitor_data(&self) -> Option<String> {
        if let Some(visitor) = global_visitor_data_get() {
            return Some(visitor);
        }
        let outcome = tokio::time::timeout(Duration::from_millis(3_000), async {
            let _guard = self.fetch_mutex.lock().await;
            self.fetch_fresh_locked().await
        })
        .await;
        outcome.ok().flatten()
    }

    /// The lock-held half of [`Self::fetch_fresh_visitor_data`]; the
    /// caller holds `fetch_mutex` and applies the timeout.
    async fn fetch_fresh_locked(&self) -> Option<String> {
        if let Some(visitor) = global_visitor_data_get() {
            return Some(visitor);
        }
        let body = visitor_id_body();
        let headers = vec![
            ("User-Agent".to_string(), Self::CHROME_127_MAC_UA.to_string()),
            ("Origin".to_string(), "https://www.youtube.com".to_string()),
            ("Referer".to_string(), "https://www.youtube.com".to_string()),
            ("X-YouTube-Client-Name".to_string(), "1".to_string()),
            (
                "X-YouTube-Client-Version".to_string(),
                "2.20240718.01.00".to_string(),
            ),
            ("Cookie".to_string(), "SOCS=CAE=".to_string()),
            ("Content-Type".to_string(), "application/json".to_string()),
        ];
        let response = self
            .transport
            .post(Self::VISITOR_ID_URL, headers, body.to_string())
            .await
            .ok()?;
        let parsed: Value = serde_json::from_str(&response.body).ok()?;
        let visitor = parsed
            .get("responseContext")?
            .get("visitorData")?
            .as_str()?
            .to_string();
        *global_visitor_data().lock().unwrap() = Some(visitor.clone());
        *self.instance_cache.lock().unwrap() = Some(visitor.clone());
        Some(visitor)
    }
}

/// The synthetic WEB visitor_id request body from §2.1.
fn visitor_id_body() -> Value {
    serde_json::json!({
        "context": {
            "client": {
                "clientName": "WEB",
                "clientVersion": "2.20240718.01.00",
                "clientScreen": "WATCH",
                "platform": "DESKTOP",
                "hl": "en",
                "gl": "US",
                "utcOffsetMinutes": 0
            },
            "request": {
                "internalExperimentFlags": [],
                "useSsl": true
            },
            "user": {
                "lockedSafetyMode": false
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::transport::HttpResponse;
    use std::future::Future;
    use std::pin::Pin;

    /// Scripted fake transport: records every call, serves canned bodies.
    #[derive(Default)]
    struct FakeTransport {
        gets: Mutex<Vec<(String, Vec<(String, String)>)>>,
        posts: Mutex<Vec<(String, Vec<(String, String)>, String)>>,
        get_body: Mutex<String>,
        post_status: Mutex<u16>,
        post_body: Mutex<String>,
    }

    impl FakeTransport {
        fn new() -> Self {
            Self {
                post_status: Mutex::new(200),
                ..Self::default()
            }
        }

        fn get_count(&self) -> usize {
            self.gets.lock().unwrap().len()
        }

        fn post_count(&self) -> usize {
            self.posts.lock().unwrap().len()
        }
    }

    impl HttpTransport for FakeTransport {
        fn get_text<'a>(
            &'a self,
            url: &'a str,
            headers: Vec<(String, String)>,
        ) -> Pin<Box<dyn Future<Output = ExtractResult<String>> + Send + 'a>> {
            Box::pin(async move {
                self.gets
                    .lock()
                    .unwrap()
                    .push((url.to_string(), headers));
                Ok(self.get_body.lock().unwrap().clone())
            })
        }

        fn post<'a>(
            &'a self,
            url: &'a str,
            headers: Vec<(String, String)>,
            body: String,
        ) -> Pin<Box<dyn Future<Output = ExtractResult<HttpResponse>> + Send + 'a>> {
            Box::pin(async move {
                self.posts
                    .lock()
                    .unwrap()
                    .push((url.to_string(), headers, body));
                Ok(HttpResponse {
                    status: *self.post_status.lock().unwrap(),
                    body: self.post_body.lock().unwrap().clone(),
                })
            })
        }
    }

    fn block_on<F: Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("test runtime")
            .block_on(future)
    }

    fn header<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
        headers
            .iter()
            .find(|(key, _)| key == name)
            .map(|(_, value)| value.as_str())
    }

    fn page_context() -> PageContext {
        PageContext {
            url: "https://www.youtube.com/watch?v=abc".to_string(),
            from: "desktop".to_string(),
            request_partial_info: false,
            extras: HashMap::new(),
            cookies_path: String::new(),
            locale_language_tag: "en".to_string(),
            logged_in: false,
            music_mode: false,
            extract_position: String::new(),
            local_decipher_available: true,
            js_manager_succeeded_once: false,
        }
    }

    fn snapshot_with_visitor(visitor: &str) -> YtcfgSnapshot {
        YtcfgSnapshot {
            raw_json: serde_json::json!({}),
            context_client: None,
            visitor_data: Some(visitor.to_string()),
            encrypted_host_flags: None,
            signature_timestamp: None,
        }
    }

    fn set_global_visitor(value: Option<&str>) {
        *global_visitor_data().lock().unwrap() = value.map(str::to_string);
    }

    // -- player_endpoint -------------------------------------------------

    #[test]
    fn player_endpoint_reel_special_case_and_default_host() {
        let client = InnertubeClient::new(FakeTransport::new());
        assert_eq!(
            client.player_endpoint(&YouTubeClientConfig::ReelApiAndroid),
            "https://youtubei.googleapis.com/youtubei/v1/reel/reel_item_watch?prettyPrint=false&$fields=playerResponse"
        );
        assert_eq!(
            client.player_endpoint(&YouTubeClientConfig::Desktop),
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false"
        );
    }

    // -- build_context ---------------------------------------------------

    #[test]
    fn build_context_minimal_client() {
        let client = InnertubeClient::new(FakeTransport::new());
        let context = client.build_context(&YouTubeClientConfig::Desktop, None, "en");
        let client_obj = &context["client"];
        let version = YouTubeClientConfig::Desktop.spec().client_version;
        assert_eq!(client_obj["clientName"], serde_json::json!("WEB"));
        assert_eq!(client_obj["clientVersion"], serde_json::json!(version));
        assert_eq!(client_obj["hl"], serde_json::json!("en"));
        // DESKTOP contextFields carry platform=DESKTOP (§2.1).
        assert_eq!(client_obj["platform"], serde_json::json!("DESKTOP"));
        assert_eq!(context["adSignalsInfo"], serde_json::json!({}));
    }

    #[test]
    fn build_context_hl_defaults_to_en_when_blank() {
        let client = InnertubeClient::new(FakeTransport::new());
        let context = client.build_context(&YouTubeClientConfig::Desktop, None, "  ");
        assert_eq!(context["client"]["hl"], serde_json::json!("en"));
        let context = client.build_context(&YouTubeClientConfig::Desktop, None, "fr");
        assert_eq!(context["client"]["hl"], serde_json::json!("fr"));
    }

    #[test]
    fn build_context_ytcfg_verbatim_with_hl_patch() {
        let client = InnertubeClient::new(FakeTransport::new());
        let ytcfg_context = serde_json::json!({
            "client": {
                "clientName": "WEB_EMBEDDED_PLAYER",
                "clientVersion": "9.9",
                "hl": "de",
                "customField": "kept"
            },
            "extraTop": "kept-too"
        });
        let context = client.build_context(
            &YouTubeClientConfig::WebEmbedded,
            Some(&ytcfg_context),
            "fr",
        );
        let client_obj = &context["client"];
        // Verbatim fields survive; only hl is patched.
        assert_eq!(
            client_obj["clientName"],
            serde_json::json!("WEB_EMBEDDED_PLAYER")
        );
        assert_eq!(client_obj["clientVersion"], serde_json::json!("9.9"));
        assert_eq!(client_obj["customField"], serde_json::json!("kept"));
        assert_eq!(client_obj["hl"], serde_json::json!("fr"));
        assert_eq!(context["extraTop"], serde_json::json!("kept-too"));
        assert_eq!(context["adSignalsInfo"], serde_json::json!({}));
    }

    #[test]
    fn build_context_ytcfg_ignored_for_non_verbatim_client() {
        let client = InnertubeClient::new(FakeTransport::new());
        let ytcfg_context = serde_json::json!({
            "client": { "clientName": "WEB_EMBEDDED_PLAYER", "hl": "de" }
        });
        // DESKTOP is not in the verbatim set: the minimal context is built.
        let context = client.build_context(
            &YouTubeClientConfig::Desktop,
            Some(&ytcfg_context),
            "en",
        );
        assert_eq!(context["client"]["clientName"], serde_json::json!("WEB"));
        assert_eq!(context["client"]["hl"], serde_json::json!("en"));
    }

    // -- build_player_body -----------------------------------------------

    #[test]
    fn build_player_body_params_only_when_non_empty() {
        let client = InnertubeClient::new(FakeTransport::new());
        let body = client.build_player_body(
            "abc",
            &YouTubeClientConfig::Desktop,
            None,
            None,
            None,
            None,
            None,
            "en",
        );
        assert!(body.get("params").is_none());
        assert_eq!(body["videoId"], serde_json::json!("abc"));
        assert_eq!(body["contentCheckOk"], serde_json::json!(true));
        assert_eq!(body["racyCheckOk"], serde_json::json!(true));

        let config = YouTubeClientConfig::OnesieAndroidX86;
        let body = client.build_player_body("abc", &config, None, None, None, None, None, "en");
        assert_eq!(
            body["params"],
            serde_json::json!(config.spec().player_params.expect("params"))
        );
    }

    #[test]
    fn build_player_body_pot_slot_and_visitor_data_into_context() {
        let client = InnertubeClient::new(FakeTransport::new());
        let body = client.build_player_body(
            "abc",
            &YouTubeClientConfig::Desktop,
            Some("VD-1"),
            None,
            Some("token-1"),
            None,
            None,
            "en",
        );
        assert_eq!(
            body["serviceIntegrityDimensions"]["poToken"],
            serde_json::json!("token-1")
        );
        assert_eq!(
            body["context"]["client"]["visitorData"],
            serde_json::json!("VD-1")
        );

        // Without a PO token there is no slot and no visitorData graft.
        let body = client.build_player_body(
            "abc",
            &YouTubeClientConfig::Desktop,
            Some("VD-1"),
            None,
            None,
            None,
            None,
            "en",
        );
        assert!(body.get("serviceIntegrityDimensions").is_none());
        assert!(body["context"]["client"].get("visitorData").is_none());
    }

    #[test]
    fn build_player_body_reel_block() {
        let client = InnertubeClient::new(FakeTransport::new());
        let body = client.build_player_body(
            "abc",
            &YouTubeClientConfig::ReelApiAndroid,
            None,
            None,
            None,
            None,
            None,
            "en",
        );
        assert_eq!(body["playerRequest"]["videoId"], serde_json::json!("abc"));
        assert_eq!(body["disablePlayerResponse"], serde_json::json!(false));
    }

    #[test]
    fn build_player_body_playback_context_fields() {
        let client = InnertubeClient::new(FakeTransport::new());
        let body = client.build_player_body(
            "abc",
            &YouTubeClientConfig::TvSamsung,
            None,
            Some(4242),
            None,
            Some("flags-1"),
            None,
            "en",
        );
        let playback = &body["playbackContext"]["contentPlaybackContext"];
        assert_eq!(playback["signatureTimestamp"], serde_json::json!(4242));
        assert_eq!(
            playback["html5Preference"],
            serde_json::json!("HTML5_PREF_WANTS")
        );
        assert_eq!(playback["encryptedHostFlags"], serde_json::json!("flags-1"));
        // TV_SAMSUNG only.
        assert_eq!(playback["isInlinePlaybackNoAd"], serde_json::json!(true));

        let body = client.build_player_body(
            "abc",
            &YouTubeClientConfig::Desktop,
            None,
            None,
            None,
            None,
            None,
            "en",
        );
        let playback = &body["playbackContext"]["contentPlaybackContext"];
        assert!(playback.get("signatureTimestamp").is_none());
        assert!(playback.get("encryptedHostFlags").is_none());
        assert!(playback.get("isInlinePlaybackNoAd").is_none());
    }

    // -- build_headers -----------------------------------------------------

    #[test]
    fn build_headers_seed_ua_and_client_name_gating() {
        let client = InnertubeClient::new(FakeTransport::new());
        // DESKTOP has no UA override: the seed UA is kept, and its
        // innertubeClientName (1) emits the client name/version headers.
        let headers = client.build_headers(&YouTubeClientConfig::Desktop, None, None, None);
        assert_eq!(
            header(&headers, "User-Agent"),
            Some(InnertubeClient::<FakeTransport>::SEED_USER_AGENT)
        );
        assert_eq!(header(&headers, "X-Youtube-Client-Name"), Some("1"));
        assert_eq!(
            header(&headers, "X-Youtube-Client-Version"),
            Some(YouTubeClientConfig::Desktop.spec().client_version)
        );
        assert_eq!(header(&headers, "Cookie"), None);
        assert_eq!(header(&headers, "Authorization"), None);

        // WEB_EMBEDDED overrides the UA and has innertubeClientName 0:
        // no client-name headers at all.
        let config = YouTubeClientConfig::WebEmbedded;
        let headers = client.build_headers(&config, None, None, None);
        assert_eq!(
            header(&headers, "User-Agent"),
            config.spec().user_agent
        );
        assert_eq!(header(&headers, "X-Youtube-Client-Name"), None);
        assert_eq!(header(&headers, "X-Youtube-Client-Version"), None);
    }

    #[test]
    fn build_headers_cookie_and_origin() {
        let client = InnertubeClient::new(FakeTransport::new());
        let headers = client.build_headers(
            &YouTubeClientConfig::Desktop,
            Some("SID=abc"),
            None,
            None,
        );
        assert_eq!(header(&headers, "Cookie"), Some("SID=abc"));
        assert_eq!(
            header(&headers, "Origin"),
            Some("https://www.youtube.com")
        );
        assert_eq!(
            header(&headers, "Content-Type"),
            Some("application/json")
        );
    }

    #[test]
    fn build_headers_auth_excludes_visitor_id() {
        let client = InnertubeClient::new(FakeTransport::new());
        // TV_API supports login auth and needs the visitor-data header.
        let config = YouTubeClientConfig::TvApi;
        let headers = client.build_headers(
            &config,
            None,
            Some("VD-9"),
            Some((1_700_000_000, "sapid".to_string())),
        );
        let authorization = header(&headers, "Authorization").expect("auth header");
        assert!(authorization.starts_with("SAPISIDHASH 1700000000_"));
        assert_eq!(
            header(&headers, "X-Origin"),
            Some("https://www.youtube.com")
        );
        // Auth was sent, so the visitor id header is suppressed.
        assert_eq!(header(&headers, "X-Goog-Visitor-Id"), None);

        // Without a SAPISID pair the visitor id header is sent instead.
        let headers = client.build_headers(&config, None, Some("VD-9"), None);
        assert_eq!(header(&headers, "Authorization"), None);
        assert_eq!(header(&headers, "X-Goog-Visitor-Id"), Some("VD-9"));
    }

    #[test]
    fn build_headers_no_auth_for_non_login_client() {
        let client = InnertubeClient::new(FakeTransport::new());
        // DESKTOP has loginAuthSupport=false: a SAPISID pair is ignored.
        let headers = client.build_headers(
            &YouTubeClientConfig::Desktop,
            None,
            None,
            Some((1_700_000_000, "sapid".to_string())),
        );
        assert_eq!(header(&headers, "Authorization"), None);
        assert_eq!(header(&headers, "X-Origin"), None);
    }

    // -- sapisid_hash ------------------------------------------------------

    #[test]
    fn sapisid_hash_format() {
        // Spec: "<ts>_<sha1hex("<ts> <sapisid> https://<host>")>". The
        // expected hex for ts=1700000000, sapisid="test",
        // host="www.youtube.com" is sha1("1700000000 test
        // https://www.youtube.com"); rather than inventing a hex constant
        // that cannot be derived by hand, this asserts the exact format:
        // the "<ts>_" prefix plus 40 lowercase hex characters.
        let hash = InnertubeClient::<FakeTransport>::sapisid_hash(
            1_700_000_000,
            "test",
            "www.youtube.com",
        );
        let (prefix, hex) = hash.split_once('_').expect("underscore separator");
        assert_eq!(prefix, "1700000000");
        assert_eq!(hex.len(), 40);
        assert!(
            hex.chars()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
        );
        // Deterministic, and input-sensitive.
        assert_eq!(
            hash,
            InnertubeClient::<FakeTransport>::sapisid_hash(
                1_700_000_000,
                "test",
                "www.youtube.com"
            )
        );
        assert_ne!(
            hash,
            InnertubeClient::<FakeTransport>::sapisid_hash(
                1_700_000_000,
                "other",
                "www.youtube.com"
            )
        );
    }

    // -- fetch_player ------------------------------------------------------

    #[test]
    fn fetch_player_success_posts_player_endpoint() {
        let transport = FakeTransport::new();
        *transport.post_body.lock().unwrap() =
            "{\"playabilityStatus\":{\"status\":\"OK\"}}".to_string();
        let client = InnertubeClient::new(transport);
        let value = block_on(client.fetch_player(
            "abc",
            &YouTubeClientConfig::Desktop,
            &page_context(),
            None,
            None,
            None,
        ))
        .expect("player response");
        assert_eq!(value["playabilityStatus"]["status"], serde_json::json!("OK"));
        let posts = client.transport.posts.lock().unwrap();
        assert_eq!(posts.len(), 1);
        assert_eq!(
            posts[0].0,
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false"
        );
        assert!(posts[0].2.contains("\"videoId\":\"abc\""));
    }

    #[test]
    fn fetch_player_http_error_maps_to_err_http_error() {
        let transport = FakeTransport::new();
        *transport.post_status.lock().unwrap() = 403;
        let client = InnertubeClient::new(transport);
        let error = block_on(client.fetch_player(
            "abc",
            &YouTubeClientConfig::Desktop,
            &page_context(),
            None,
            None,
            None,
        ))
        .expect_err("http error");
        assert_eq!(error.code, codes::ERR_HTTP_ERROR);
        assert!(matches!(error.error, ExtractError::IoException));
    }

    #[test]
    fn fetch_player_unparseable_body_maps_to_err_parse() {
        let transport = FakeTransport::new();
        *transport.post_body.lock().unwrap() = "not json".to_string();
        let client = InnertubeClient::new(transport);
        let error = block_on(client.fetch_player(
            "abc",
            &YouTubeClientConfig::Desktop,
            &page_context(),
            None,
            None,
            None,
        ))
        .expect_err("parse error");
        assert_eq!(error.code, codes::ERR_PARSE);
        assert!(matches!(error.error, ExtractError::Other));
    }

    // -- YtcfgProvider -----------------------------------------------------

    const YTCFG_HTML: &str = concat!(
        "<html><script>ytcfg.set({",
        "\"INNERTUBE_CONTEXT\":{\"client\":{\"clientName\":\"WEB\",",
        "\"clientVersion\":\"2.0\",\"visitorData\":\"CTX-VD\"},",
        "\"encryptedHostFlags\":\"flags-ctx\"},",
        "\"VISITOR_DATA\":\"VD123\",\"STS\":456});</script></html>"
    );

    #[test]
    fn ytcfg_url_per_client() {
        let provider = YtcfgProvider::new(FakeTransport::new());
        assert_eq!(
            provider.ytcfg_url(&YouTubeClientConfig::Desktop, "abc"),
            Some("https://www.youtube.com".to_string())
        );
        assert_eq!(
            provider.ytcfg_url(&YouTubeClientConfig::WebEmbedded, "abc"),
            Some("https://www.youtube.com/embed/abc?html5=1".to_string())
        );
        assert_eq!(
            provider.ytcfg_url(&YouTubeClientConfig::WebMusicApi, "abc"),
            Some("https://music.youtube.com".to_string())
        );
        assert_eq!(
            provider.ytcfg_url(&YouTubeClientConfig::TvApi, "abc"),
            Some("https://www.youtube.com/tv".to_string())
        );
        assert_eq!(
            provider.ytcfg_url(&YouTubeClientConfig::OnesieTvApi, "abc"),
            Some("https://www.youtube.com/tv".to_string())
        );
        assert_eq!(
            provider.ytcfg_url(&YouTubeClientConfig::TvSamsung, "abc"),
            None
        );
    }

    #[test]
    fn parse_ytcfg_extracts_snapshot_fields() {
        let provider = YtcfgProvider::new(FakeTransport::new());
        let snapshot = provider
            .parse_ytcfg(YTCFG_HTML, &YouTubeClientConfig::Desktop)
            .expect("snapshot");
        // VISITOR_DATA wins over context.client.visitorData.
        assert_eq!(snapshot.visitor_data.as_deref(), Some("VD123"));
        // encryptedHostFlags falls back to the context object.
        assert_eq!(snapshot.encrypted_host_flags.as_deref(), Some("flags-ctx"));
        assert_eq!(snapshot.signature_timestamp, Some(456));
        let context = snapshot.context_client.expect("context");
        assert_eq!(context["client"]["clientName"], serde_json::json!("WEB"));
    }

    #[test]
    fn parse_ytcfg_visitor_fallback_order() {
        let provider = YtcfgProvider::new(FakeTransport::new());
        // No VISITOR_DATA: context.client.visitorData is used.
        let html = "ytcfg.set({\"INNERTUBE_CONTEXT\":{\"client\":{\"visitorData\":\"CTX-VD\"}}});";
        let snapshot = provider
            .parse_ytcfg(html, &YouTubeClientConfig::Desktop)
            .expect("snapshot");
        assert_eq!(snapshot.visitor_data.as_deref(), Some("CTX-VD"));
        // Neither: responseContext.visitorData is used.
        let html = "ytcfg.set({\"responseContext\":{\"visitorData\":\"RC-VD\"}});";
        let snapshot = provider
            .parse_ytcfg(html, &YouTubeClientConfig::Desktop)
            .expect("snapshot");
        assert_eq!(snapshot.visitor_data.as_deref(), Some("RC-VD"));
        // No ytcfg.set at all: None.
        assert!(provider
            .parse_ytcfg("<html></html>", &YouTubeClientConfig::Desktop)
            .is_none());
    }

    #[test]
    fn parse_ytcfg_sts_assignment_pattern_fallback() {
        let provider = YtcfgProvider::new(FakeTransport::new());
        let html = concat!(
            "ytcfg.set({\"INNERTUBE_CONTEXT\":{\"client\":{}}});",
            "<script>var signatureTimestamp=789;</script>"
        );
        let snapshot = provider
            .parse_ytcfg(html, &YouTubeClientConfig::Desktop)
            .expect("snapshot");
        assert_eq!(snapshot.signature_timestamp, Some(789));
    }

    #[test]
    fn parse_ytcfg_tv_strips_app_install_data() {
        let provider = YtcfgProvider::new(FakeTransport::new());
        let html = concat!(
            "ytcfg.set({\"INNERTUBE_CONTEXT\":{\"client\":{",
            "\"clientName\":\"TVHTML5\",",
            "\"configInfo\":{\"appInstallData\":\"secret\",\"other\":\"kept\"}}}});"
        );
        let snapshot = provider
            .parse_ytcfg(html, &YouTubeClientConfig::TvApi)
            .expect("snapshot");
        let context = snapshot.context_client.expect("context");
        let config_info = &context["client"]["configInfo"];
        assert!(config_info.get("appInstallData").is_none());
        assert_eq!(config_info["other"], serde_json::json!("kept"));

        // Non-TV clients keep appInstallData untouched.
        let snapshot = provider
            .parse_ytcfg(html, &YouTubeClientConfig::Desktop)
            .expect("snapshot");
        let context = snapshot.context_client.expect("context");
        assert_eq!(
            context["client"]["configInfo"]["appInstallData"],
            serde_json::json!("secret")
        );
    }

    #[test]
    fn ytcfg_fetch_caches_and_falls_back_to_desktop() {
        let transport = FakeTransport::new();
        *transport.get_body.lock().unwrap() = YTCFG_HTML.to_string();
        let provider = YtcfgProvider::new(transport);
        let snapshot = block_on(provider.fetch("abc", &YouTubeClientConfig::Desktop))
            .expect("desktop snapshot");
        assert_eq!(snapshot.visitor_data.as_deref(), Some("VD123"));
        // Second fetch is served from the cache: still one GET.
        let _ = block_on(provider.fetch("abc", &YouTubeClientConfig::Desktop))
            .expect("cached snapshot");
        assert_eq!(provider.transport.get_count(), 1);

        // TV_SAMSUNG has no ytcfg URL of its own: DESKTOP fallback, and
        // the request goes to the DESKTOP home URL.
        let transport = FakeTransport::new();
        *transport.get_body.lock().unwrap() = YTCFG_HTML.to_string();
        let provider = YtcfgProvider::new(transport);
        let snapshot = block_on(provider.fetch("abc", &YouTubeClientConfig::TvSamsung))
            .expect("fallback snapshot");
        assert_eq!(snapshot.visitor_data.as_deref(), Some("VD123"));
        let gets = provider.transport.gets.lock().unwrap();
        assert_eq!(gets.len(), 1);
        assert_eq!(gets[0].0, "https://www.youtube.com");
    }

    #[test]
    fn ytcfg_fetch_embedded_sends_reddit_referer() {
        let transport = FakeTransport::new();
        *transport.get_body.lock().unwrap() = YTCFG_HTML.to_string();
        let provider = YtcfgProvider::new(transport);
        let _ = block_on(provider.fetch("abc", &YouTubeClientConfig::WebEmbedded))
            .expect("embedded snapshot");
        let gets = provider.transport.gets.lock().unwrap();
        assert_eq!(gets.len(), 1);
        assert_eq!(gets[0].0, "https://www.youtube.com/embed/abc?html5=1");
        assert_eq!(
            header(&gets[0].1, "Referer"),
            Some(YtcfgProvider::<FakeTransport>::EMBEDDED_REFERER_URL)
        );
        assert_eq!(
            header(&gets[0].1, "User-Agent"),
            Some(InnertubeClient::<FakeTransport>::SEED_USER_AGENT)
        );
    }

    // -- VisitorDataProvider -----------------------------------------------

    #[test]
    fn obtain_visitor_data_branches() {
        // (1) GVS-POT-required clients (DESKTOP): the process-global value
        // only; the transport is never touched.
        set_global_visitor(Some("global-vd"));
        let provider = VisitorDataProvider::new(FakeTransport::new());
        let visitor = block_on(provider.obtain_visitor_data(&YouTubeClientConfig::Desktop, None));
        assert_eq!(visitor.as_deref(), Some("global-vd"));
        assert_eq!(provider.transport.get_count(), 0);
        assert_eq!(provider.transport.post_count(), 0);

        // (3) Embedded clients take visitorData from their own ytcfg.
        let snapshot = snapshot_with_visitor("embedded-vd");
        let visitor = block_on(
            provider.obtain_visitor_data(&YouTubeClientConfig::WebEmbedded, Some(&snapshot)),
        );
        assert_eq!(visitor.as_deref(), Some("embedded-vd"));

        // (4) Other clients: per-instance cache filled from ytcfg; a
        // second call ignores a different ytcfg value.
        let provider = VisitorDataProvider::new(FakeTransport::new());
        let snapshot = snapshot_with_visitor("plain-vd");
        let visitor = block_on(
            provider.obtain_visitor_data(&YouTubeClientConfig::TvSamsung, Some(&snapshot)),
        );
        assert_eq!(visitor.as_deref(), Some("plain-vd"));
        let other = snapshot_with_visitor("other-vd");
        let visitor = block_on(
            provider.obtain_visitor_data(&YouTubeClientConfig::TvSamsung, Some(&other)),
        );
        assert_eq!(visitor.as_deref(), Some("plain-vd"));

        // (2) ONESIE_ANDROID_X86 fetches fresh visitorData; the global
        // cache is cleared first so the fetch actually runs.
        set_global_visitor(None);
        let transport = FakeTransport::new();
        *transport.post_body.lock().unwrap() =
            "{\"responseContext\":{\"visitorData\":\"fresh-vd\"}}".to_string();
        let provider = VisitorDataProvider::new(transport);
        let visitor = block_on(
            provider.obtain_visitor_data(&YouTubeClientConfig::OnesieAndroidX86, None),
        );
        assert_eq!(visitor.as_deref(), Some("fresh-vd"));
        assert_eq!(provider.transport.post_count(), 1);
        {
            let posts = provider.transport.posts.lock().unwrap();
            assert_eq!(
                posts[0].0,
                "https://www.youtube.com/youtubei/v1/visitor_id?prettyPrint=false"
            );
            assert!(posts[0].2.contains("\"clientVersion\":\"2.20240718.01.00\""));
            assert_eq!(header(&posts[0].1, "Cookie"), Some("SOCS=CAE="));
            assert_eq!(header(&posts[0].1, "X-YouTube-Client-Name"), Some("1"));
        }
        // The fresh value is now globally cached: no second POST.
        let visitor = block_on(provider.fetch_fresh_visitor_data());
        assert_eq!(visitor.as_deref(), Some("fresh-vd"));
        assert_eq!(provider.transport.post_count(), 1);
        set_global_visitor(None);
    }
}
