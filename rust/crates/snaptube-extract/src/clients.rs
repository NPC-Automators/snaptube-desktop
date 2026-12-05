//! The exact YouTube Innertube client table of the original SnapTube
//! extractor (EXTRACTOR-RE.md §2.1, decompiled `youtube/ClientConfig.java`):
//! all 32 clients, in the source table's order. Faithful transcription of
//! the Kotlin `YouTubeClientConfig.kt`.
//!
//! RE finding: there is **no apiKey anywhere** in this table, and no `key=`
//! query parameter is ever sent — the player URL is only
//! `https://<host>/youtubei/v1/player?prettyPrint=false` (see
//! [`YouTubeClientConfig::player_url`]).
//!
//! Dynamic device values: in the original, parts of some user agents and
//! client fields come from the host device (`sy7.b()` = Android release
//! string, `sy7.a()` = Android SDK int, `sy7.d()` = OS version string).
//! Those are kept here as literal templates with the tokens
//! `{androidRelease}` (sy7.b), `{androidSdk}` (sy7.a) and
//! `{androidOsVersion}` (sy7.d) instead of any fabricated device value;
//! callers substitute real values before sending.

// addClientFields user agents shared by several clients (verbatim strings).
const IPAD_UA: &str = "Mozilla/5.0 (iPad; CPU OS 16_7_10 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/16.6 Mobile/15E148 Safari/604.1,gzip(gfe)";
const SAFARI_MAC_UA: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/15.5 Safari/605.1.15,gzip(gfe)";
const COBALT_UA: &str = "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version";

// addAndroidFields(): androidSdkVersion = sy7.a(), osName, osVersion = sy7.d().
const ANDROID_DYNAMIC_FIELDS: &[(&str, &str)] = &[
    ("androidSdkVersion", "{androidSdk}"),
    ("osName", "Android"),
    ("osVersion", "{androidOsVersion}"),
];

// addIOSFields(), verbatim.
const IOS_FIELDS: &[(&str, &str)] = &[
    ("deviceMake", "Apple"),
    ("deviceModel", "iPhone16,2"),
    ("osName", "iPhone"),
    ("osVersion", "18.3.2.22D82"),
];

const VR_FIELDS: &[(&str, &str)] = &[
    ("deviceMake", "Oculus"),
    ("deviceModel", "Quest 3"),
    ("androidSdkVersion", "32"),
    ("osName", "Android"),
    ("osVersion", "12L"),
];

const ANDROID_11_SDK30_FIELDS: &[(&str, &str)] = &[
    ("androidSdkVersion", "30"),
    ("osName", "Android"),
    ("osVersion", "11"),
];

const NO_FIELDS: &[(&str, &str)] = &[];

/// One row of the client table (the Kotlin enum constructor parameters).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ClientSpec {
    pub client_name: &'static str,
    pub client_version: &'static str,
    pub host: Option<&'static str>,
    pub require_js_player: bool,
    pub gvs_pot_required: bool,
    pub login_auth_support: bool,
    pub innertube_client_name: i32,
    pub support_multi_audio_tracks: bool,
    pub player_pot_required: bool,
    pub player_pot_recommended: bool,
    pub deprecated: bool,
    pub use_sabr_link: bool,
    pub player_params: Option<&'static str>,
    pub user_agent: Option<&'static str>,
    pub context_fields: &'static [(&'static str, &'static str)],
}

/// The 32 Innertube clients, in the source table's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum YouTubeClientConfig {
    Mweb,
    OnesieMweb,
    WebEmbedded,
    AndroidCreator,
    IosApi,
    Visionos,
    AndroidMusicApi,
    WebMusicApi,
    Desktop,
    TvEmbedded,
    TvApi,
    TvSimply,
    TvDowngraded,
    TvSamsung,
    OnesieTvApi,
    WebSafari,
    WebCreator,
    AndroidVr,
    AndroidVrUpgraded,
    AndroidTestsuite,
    AndroidProducer,
    IosMusic,
    IosCreator,
    Mediaconnect,
    YoutubewebHtmlPc,
    YoutubewebHtmlMobile,
    Youtubeapi,
    YoutubewebEmbedPlayer,
    AndroidApi,
    OnesieAndroidApi,
    OnesieAndroidX86,
    ReelApiAndroid,
}

const MWEB_SPEC: ClientSpec = ClientSpec {
    client_name: "MWEB",
    client_version: "2.20260708.05.00",
    host: Some("m.youtube.com"),
    require_js_player: true,
    gvs_pot_required: true,
    login_auth_support: true,
    innertube_client_name: 2,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(IPAD_UA),
    context_fields: NO_FIELDS,
};

const ONESIE_MWEB_SPEC: ClientSpec = ClientSpec {
    client_name: "MWEB",
    client_version: "2.20260708.05.00",
    host: Some("m.youtube.com"),
    require_js_player: true,
    gvs_pot_required: true,
    login_auth_support: true,
    innertube_client_name: 0,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(IPAD_UA),
    context_fields: NO_FIELDS,
};

const WEB_EMBEDDED_SPEC: ClientSpec = ClientSpec {
    client_name: "WEB_EMBEDDED_PLAYER",
    client_version: "2.20260708.00.00",
    host: Some("www.youtube.com"),
    require_js_player: true,
    gvs_pot_required: false,
    login_auth_support: true,
    innertube_client_name: 0,
    support_multi_audio_tracks: true,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(SAFARI_MAC_UA),
    context_fields: NO_FIELDS,
};

const ANDROID_CREATOR_SPEC: ClientSpec = ClientSpec {
    client_name: "ANDROID_CREATOR",
    client_version: "24.30.100",
    host: Some("m.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 0,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(
        "com.google.android.apps.youtube.creator/24.30.100 (Linux; U; {androidRelease}) gzip",
    ),
    context_fields: ANDROID_DYNAMIC_FIELDS,
};

const IOS_API_SPEC: ClientSpec = ClientSpec {
    client_name: "IOS",
    client_version: "21.26.4",
    host: Some("m.youtube.com"),
    require_js_player: false,
    gvs_pot_required: true,
    login_auth_support: false,
    innertube_client_name: 5,
    support_multi_audio_tracks: true,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(
        "com.google.ios.youtube/21.26.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)",
    ),
    context_fields: IOS_FIELDS,
};

const VISIONOS_SPEC: ClientSpec = ClientSpec {
    // innertube_client_name is written in the source as
    // ExtractException.ERR_LOGIN_REQUIRED_BOT, i.e. 101 (quoted as-is).
    client_name: "VISIONOS",
    client_version: "1.03",
    host: Some("www.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 101,
    support_multi_audio_tracks: true,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(
        "com.google.visionosyoutube/1.03 (RealityDevice17,1; U; CPU visionOS 26_6_1 like Mac OS X; en_US) gzip",
    ),
    context_fields: &[
        ("deviceMake", "Apple"),
        ("deviceModel", "RealityDevice17,1"),
        ("osName", "visionOS"),
        ("osVersion", "26.6.1"),
    ],
};

const ANDROID_MUSIC_API_SPEC: ClientSpec = ClientSpec {
    client_name: "ANDROID_MUSIC",
    client_version: "7.11.50",
    host: Some("music.youtube.com"),
    require_js_player: false,
    gvs_pot_required: true,
    login_auth_support: false,
    innertube_client_name: 0,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(
        "com.google.android.apps.youtube.music/7.11.50 (Linux; U; {androidRelease}) gzip",
    ),
    context_fields: ANDROID_DYNAMIC_FIELDS,
};

const WEB_MUSIC_API_SPEC: ClientSpec = ClientSpec {
    client_name: "WEB_REMIX",
    client_version: "1.20260707.12.00",
    host: Some("music.youtube.com"),
    require_js_player: true,
    gvs_pot_required: true,
    login_auth_support: true,
    innertube_client_name: 67,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: false,
    player_params: None,
    user_agent: None,
    context_fields: NO_FIELDS,
};

const DESKTOP_SPEC: ClientSpec = ClientSpec {
    client_name: "WEB",
    client_version: "2.20260708.00.00",
    host: Some("www.youtube.com"),
    require_js_player: true,
    gvs_pot_required: true,
    login_auth_support: false,
    innertube_client_name: 1,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: true,
    player_params: None,
    user_agent: None,
    context_fields: &[("platform", "DESKTOP")],
};

const TV_EMBEDDED_SPEC: ClientSpec = ClientSpec {
    client_name: "TVHTML5_SIMPLY_EMBEDDED_PLAYER",
    client_version: "2.0",
    host: Some("www.youtube.com"),
    require_js_player: true,
    gvs_pot_required: false,
    login_auth_support: true,
    innertube_client_name: 0,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: false,
    player_params: None,
    user_agent: None,
    context_fields: NO_FIELDS,
};

const TV_API_SPEC: ClientSpec = ClientSpec {
    client_name: "TVHTML5",
    client_version: "7.20260707.07.00",
    host: Some("www.youtube.com"),
    require_js_player: true,
    gvs_pot_required: false,
    login_auth_support: true,
    innertube_client_name: 7,
    support_multi_audio_tracks: true,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(COBALT_UA),
    context_fields: NO_FIELDS,
};

const TV_SIMPLY_SPEC: ClientSpec = ClientSpec {
    client_name: "TVHTML5_SIMPLY",
    client_version: "1.0",
    host: Some("www.youtube.com"),
    require_js_player: true,
    gvs_pot_required: true,
    login_auth_support: false,
    innertube_client_name: 75,
    support_multi_audio_tracks: true,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(
        "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Safari/537.36",
    ),
    context_fields: NO_FIELDS,
};

const TV_DOWNGRADED_SPEC: ClientSpec = ClientSpec {
    client_name: "TVHTML5",
    client_version: "5.20260707",
    host: Some("www.youtube.com"),
    require_js_player: true,
    gvs_pot_required: false,
    login_auth_support: true,
    innertube_client_name: 75,
    support_multi_audio_tracks: true,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(COBALT_UA),
    context_fields: NO_FIELDS,
};

const TV_SAMSUNG_SPEC: ClientSpec = ClientSpec {
    client_name: "TVHTML5",
    client_version: "5.20260707",
    host: Some("www.youtube.com"),
    require_js_player: true,
    gvs_pot_required: false,
    login_auth_support: true,
    innertube_client_name: 7,
    support_multi_audio_tracks: true,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(
        "Mozilla/5.0 (SMART-TV; Linux; Tizen 2.4.0) AppleWebKit/538.1 (KHTML, like Gecko) Version/2.4.0 TV Safari/538.1",
    ),
    context_fields: &[
        ("deviceMake", "Samsung"),
        ("deviceModel", "UKS9800"),
        ("osName", "Tizen"),
        ("osVersion", "2.4.0"),
    ],
};

const ONESIE_TV_API_SPEC: ClientSpec = ClientSpec {
    client_name: "TVHTML5",
    client_version: "7.20260707.07.00",
    host: Some("www.youtube.com"),
    require_js_player: true,
    gvs_pot_required: false,
    login_auth_support: true,
    innertube_client_name: 7,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(COBALT_UA),
    context_fields: NO_FIELDS,
};

const WEB_SAFARI_SPEC: ClientSpec = ClientSpec {
    client_name: "WEB",
    client_version: "2.20260708.00.00",
    host: Some("www.youtube.com"),
    require_js_player: true,
    gvs_pot_required: true,
    login_auth_support: true,
    innertube_client_name: 0,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: true,
    player_params: None,
    user_agent: Some(SAFARI_MAC_UA),
    context_fields: NO_FIELDS,
};

const WEB_CREATOR_SPEC: ClientSpec = ClientSpec {
    client_name: "WEB_CREATOR",
    client_version: "1.20260708.06.00",
    host: Some("www.youtube.com"),
    require_js_player: true,
    gvs_pot_required: true,
    login_auth_support: true,
    innertube_client_name: 0,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: false,
    player_params: None,
    user_agent: None,
    context_fields: NO_FIELDS,
};

const ANDROID_VR_SPEC: ClientSpec = ClientSpec {
    client_name: "ANDROID_VR",
    client_version: "1.65.10",
    host: Some("www.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 28,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: true,
    player_params: None,
    user_agent: Some(
        "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
    ),
    context_fields: VR_FIELDS,
};

const ANDROID_VR_UPGRADED_SPEC: ClientSpec = ClientSpec {
    client_name: "ANDROID_VR",
    client_version: "1.71.26",
    host: Some("www.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 28,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: true,
    player_params: None,
    user_agent: Some(
        "com.google.android.apps.youtube.vr.oculus/1.71.26 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip",
    ),
    context_fields: VR_FIELDS,
};

const ANDROID_TESTSUITE_SPEC: ClientSpec = ClientSpec {
    client_name: "ANDROID_TESTSUITE",
    client_version: "1.9",
    host: Some("www.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 0,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some("com.google.android.youtube/1.9 (Linux; U; Android 11) gzip"),
    context_fields: ANDROID_11_SDK30_FIELDS,
};

const ANDROID_PRODUCER_SPEC: ClientSpec = ClientSpec {
    client_name: "ANDROID_PRODUCER",
    client_version: "0.111.1",
    host: Some("www.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 0,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(
        "com.google.android.apps.youtube.producer/0.111.1 (Linux; U; Android 11) gzip",
    ),
    context_fields: ANDROID_11_SDK30_FIELDS,
};

const IOS_MUSIC_SPEC: ClientSpec = ClientSpec {
    client_name: "IOS_MUSIC",
    client_version: "7.08.2",
    host: Some("www.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 0,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(
        "com.google.ios.youtubemusic/7.08.2 (iPhone16,2; U; CPU iOS 17_5_1 like Mac OS X;)",
    ),
    context_fields: IOS_FIELDS,
};

const IOS_CREATOR_SPEC: ClientSpec = ClientSpec {
    // The missing "(" after the version in the user agent is in the
    // source, verbatim.
    client_name: "IOS_CREATOR",
    client_version: "24.30.100",
    host: Some("www.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 0,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some(
        "com.google.ios.ytcreator/24.30.100iPhone16,2; U; CPU iOS 17_5_1 like Mac OS X;)",
    ),
    context_fields: IOS_FIELDS,
};

const MEDIACONNECT_SPEC: ClientSpec = ClientSpec {
    client_name: "MEDIA_CONNECT_FRONTEND",
    client_version: "0.1",
    host: Some("www.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 0,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: false,
    player_params: None,
    user_agent: None,
    context_fields: NO_FIELDS,
};

const YOUTUBEWEB_HTML_PC_SPEC: ClientSpec = ClientSpec {
    // Page-scrape pseudo-client: is_player_api() == false.
    client_name: "WEB",
    client_version: "2.20240718.01.00",
    host: Some("www.youtube.com"),
    require_js_player: true,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 0,
    support_multi_audio_tracks: true,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: false,
    player_params: None,
    user_agent: None,
    context_fields: NO_FIELDS,
};

const YOUTUBEWEB_HTML_MOBILE_SPEC: ClientSpec = ClientSpec {
    // Page-scrape pseudo-client: is_player_api() == false. Host is
    // "www.youtube.com" (K5-A correction: the audit recovered the source
    // host value; it is not null).
    client_name: "MWEB",
    client_version: "2.20260708.05.00",
    host: Some("www.youtube.com"),
    require_js_player: true,
    gvs_pot_required: true,
    login_auth_support: false,
    innertube_client_name: 0,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: false,
    player_params: None,
    user_agent: None,
    context_fields: NO_FIELDS,
};

const YOUTUBEAPI_SPEC: ClientSpec = ClientSpec {
    // Not an Innertube call (official-API path): is_player_api() == false.
    // Host is "www.youtube.com" (K5-A correction, as above).
    client_name: "ANDROID",
    client_version: "19.28.35",
    host: Some("www.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 0,
    support_multi_audio_tracks: true,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: true,
    player_params: None,
    user_agent: None,
    context_fields: NO_FIELDS,
};

const YOUTUBEWEB_EMBED_PLAYER_SPEC: ClientSpec = ClientSpec {
    client_name: "ANDROID_EMBEDDED_PLAYER",
    client_version: "19.28.35",
    host: Some("m.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 0,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: false,
    player_params: None,
    user_agent: None,
    context_fields: NO_FIELDS,
};

const ANDROID_API_SPEC: ClientSpec = ClientSpec {
    // Double space in "(Linux; U;  Android 11)" is in the source.
    client_name: "ANDROID",
    client_version: "21.26.364",
    host: Some("m.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 3,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some("com.google.android.youtube/21.26.364 (Linux; U;  Android 11) gzip"),
    context_fields: &[("osVersion", "11"), ("osName", "Android")],
};

const ONESIE_ANDROID_API_SPEC: ClientSpec = ClientSpec {
    // Despite the name, is_onesie_request() is false for this entry (§2.1).
    // Double space in "(Linux; U;  Android 11)" is in the source.
    client_name: "ANDROID",
    client_version: "21.26.364",
    host: Some("m.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 3,
    support_multi_audio_tracks: false,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: true,
    use_sabr_link: false,
    player_params: None,
    user_agent: Some("com.google.android.youtube/21.26.364 (Linux; U;  Android 11) gzip"),
    context_fields: &[("osVersion", "11"), ("osName", "Android")],
};

const ONESIE_ANDROID_X86_SPEC: ClientSpec = ClientSpec {
    // The only entry with a non-null player_params, the only
    // player_pot_required entry, and the only is_onesie_skip_encrypt entry.
    client_name: "ANDROID",
    client_version: "20.51",
    host: Some("m.youtube.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 3,
    support_multi_audio_tracks: false,
    player_pot_required: true,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: false,
    player_params: Some("YAHIAQHwBAH4BAGiBhUBRjgLxeEsOtiCEU04oesIlhrQEA8%3D"),
    user_agent: Some("com.google.android.youtube/20.51 (Linux; U; Android 14) gzip"),
    context_fields: &[
        ("osVersion", "14"),
        ("osName", "Android"),
        ("deviceMake", "Google"),
        ("deviceModel", "Android SDK built for x86"),
        ("deviceCodename", "ranchu;"),
    ],
};

const REEL_API_ANDROID_SPEC: ClientSpec = ClientSpec {
    client_name: "ANDROID",
    client_version: "21.03.36",
    host: Some("youtubei.googleapis.com"),
    require_js_player: false,
    gvs_pot_required: false,
    login_auth_support: false,
    innertube_client_name: 0,
    support_multi_audio_tracks: true,
    player_pot_required: false,
    player_pot_recommended: false,
    deprecated: false,
    use_sabr_link: true,
    player_params: None,
    user_agent: None,
    context_fields: &[("androidSdkVersion", "{androidSdk}")],
};

const ALL: &[YouTubeClientConfig] = &[
    YouTubeClientConfig::Mweb,
    YouTubeClientConfig::OnesieMweb,
    YouTubeClientConfig::WebEmbedded,
    YouTubeClientConfig::AndroidCreator,
    YouTubeClientConfig::IosApi,
    YouTubeClientConfig::Visionos,
    YouTubeClientConfig::AndroidMusicApi,
    YouTubeClientConfig::WebMusicApi,
    YouTubeClientConfig::Desktop,
    YouTubeClientConfig::TvEmbedded,
    YouTubeClientConfig::TvApi,
    YouTubeClientConfig::TvSimply,
    YouTubeClientConfig::TvDowngraded,
    YouTubeClientConfig::TvSamsung,
    YouTubeClientConfig::OnesieTvApi,
    YouTubeClientConfig::WebSafari,
    YouTubeClientConfig::WebCreator,
    YouTubeClientConfig::AndroidVr,
    YouTubeClientConfig::AndroidVrUpgraded,
    YouTubeClientConfig::AndroidTestsuite,
    YouTubeClientConfig::AndroidProducer,
    YouTubeClientConfig::IosMusic,
    YouTubeClientConfig::IosCreator,
    YouTubeClientConfig::Mediaconnect,
    YouTubeClientConfig::YoutubewebHtmlPc,
    YouTubeClientConfig::YoutubewebHtmlMobile,
    YouTubeClientConfig::Youtubeapi,
    YouTubeClientConfig::YoutubewebEmbedPlayer,
    YouTubeClientConfig::AndroidApi,
    YouTubeClientConfig::OnesieAndroidApi,
    YouTubeClientConfig::OnesieAndroidX86,
    YouTubeClientConfig::ReelApiAndroid,
];

impl YouTubeClientConfig {
    pub fn spec(&self) -> &'static ClientSpec {
        match self {
            YouTubeClientConfig::Mweb => &MWEB_SPEC,
            YouTubeClientConfig::OnesieMweb => &ONESIE_MWEB_SPEC,
            YouTubeClientConfig::WebEmbedded => &WEB_EMBEDDED_SPEC,
            YouTubeClientConfig::AndroidCreator => &ANDROID_CREATOR_SPEC,
            YouTubeClientConfig::IosApi => &IOS_API_SPEC,
            YouTubeClientConfig::Visionos => &VISIONOS_SPEC,
            YouTubeClientConfig::AndroidMusicApi => &ANDROID_MUSIC_API_SPEC,
            YouTubeClientConfig::WebMusicApi => &WEB_MUSIC_API_SPEC,
            YouTubeClientConfig::Desktop => &DESKTOP_SPEC,
            YouTubeClientConfig::TvEmbedded => &TV_EMBEDDED_SPEC,
            YouTubeClientConfig::TvApi => &TV_API_SPEC,
            YouTubeClientConfig::TvSimply => &TV_SIMPLY_SPEC,
            YouTubeClientConfig::TvDowngraded => &TV_DOWNGRADED_SPEC,
            YouTubeClientConfig::TvSamsung => &TV_SAMSUNG_SPEC,
            YouTubeClientConfig::OnesieTvApi => &ONESIE_TV_API_SPEC,
            YouTubeClientConfig::WebSafari => &WEB_SAFARI_SPEC,
            YouTubeClientConfig::WebCreator => &WEB_CREATOR_SPEC,
            YouTubeClientConfig::AndroidVr => &ANDROID_VR_SPEC,
            YouTubeClientConfig::AndroidVrUpgraded => &ANDROID_VR_UPGRADED_SPEC,
            YouTubeClientConfig::AndroidTestsuite => &ANDROID_TESTSUITE_SPEC,
            YouTubeClientConfig::AndroidProducer => &ANDROID_PRODUCER_SPEC,
            YouTubeClientConfig::IosMusic => &IOS_MUSIC_SPEC,
            YouTubeClientConfig::IosCreator => &IOS_CREATOR_SPEC,
            YouTubeClientConfig::Mediaconnect => &MEDIACONNECT_SPEC,
            YouTubeClientConfig::YoutubewebHtmlPc => &YOUTUBEWEB_HTML_PC_SPEC,
            YouTubeClientConfig::YoutubewebHtmlMobile => &YOUTUBEWEB_HTML_MOBILE_SPEC,
            YouTubeClientConfig::Youtubeapi => &YOUTUBEAPI_SPEC,
            YouTubeClientConfig::YoutubewebEmbedPlayer => &YOUTUBEWEB_EMBED_PLAYER_SPEC,
            YouTubeClientConfig::AndroidApi => &ANDROID_API_SPEC,
            YouTubeClientConfig::OnesieAndroidApi => &ONESIE_ANDROID_API_SPEC,
            YouTubeClientConfig::OnesieAndroidX86 => &ONESIE_ANDROID_X86_SPEC,
            YouTubeClientConfig::ReelApiAndroid => &REEL_API_ANDROID_SPEC,
        }
    }

    /// All 32 clients, in the source table's order.
    pub fn all() -> &'static [YouTubeClientConfig] {
        ALL
    }

    /// Original `getExtractorType()`: the lowercase enum name.
    pub fn extractor_type(&self) -> &'static str {
        match self {
            YouTubeClientConfig::Mweb => "mweb",
            YouTubeClientConfig::OnesieMweb => "onesie_mweb",
            YouTubeClientConfig::WebEmbedded => "web_embedded",
            YouTubeClientConfig::AndroidCreator => "android_creator",
            YouTubeClientConfig::IosApi => "ios_api",
            YouTubeClientConfig::Visionos => "visionos",
            YouTubeClientConfig::AndroidMusicApi => "android_music_api",
            YouTubeClientConfig::WebMusicApi => "web_music_api",
            YouTubeClientConfig::Desktop => "desktop",
            YouTubeClientConfig::TvEmbedded => "tv_embedded",
            YouTubeClientConfig::TvApi => "tv_api",
            YouTubeClientConfig::TvSimply => "tv_simply",
            YouTubeClientConfig::TvDowngraded => "tv_downgraded",
            YouTubeClientConfig::TvSamsung => "tv_samsung",
            YouTubeClientConfig::OnesieTvApi => "onesie_tv_api",
            YouTubeClientConfig::WebSafari => "web_safari",
            YouTubeClientConfig::WebCreator => "web_creator",
            YouTubeClientConfig::AndroidVr => "android_vr",
            YouTubeClientConfig::AndroidVrUpgraded => "android_vr_upgraded",
            YouTubeClientConfig::AndroidTestsuite => "android_testsuite",
            YouTubeClientConfig::AndroidProducer => "android_producer",
            YouTubeClientConfig::IosMusic => "ios_music",
            YouTubeClientConfig::IosCreator => "ios_creator",
            YouTubeClientConfig::Mediaconnect => "mediaconnect",
            YouTubeClientConfig::YoutubewebHtmlPc => "youtubeweb_html_pc",
            YouTubeClientConfig::YoutubewebHtmlMobile => "youtubeweb_html_mobile",
            YouTubeClientConfig::Youtubeapi => "youtubeapi",
            YouTubeClientConfig::YoutubewebEmbedPlayer => "youtubeweb_embed_player",
            YouTubeClientConfig::AndroidApi => "android_api",
            YouTubeClientConfig::OnesieAndroidApi => "onesie_android_api",
            YouTubeClientConfig::OnesieAndroidX86 => "onesie_android_x86",
            YouTubeClientConfig::ReelApiAndroid => "reel_api_android",
        }
    }

    /// Original `ClientConfig.getConfig(extractorType)`. The Kotlin side
    /// is `valueOf(extractorType.uppercase())` and **throws** on an
    /// unknown name; the Rust port returns `Option` instead (unknown →
    /// `None`). Matching is case-insensitive, as in Kotlin.
    pub fn from_extractor_type(s: &str) -> Option<YouTubeClientConfig> {
        let upper = s.to_ascii_uppercase();
        ALL.iter()
            .copied()
            .find(|config| config.extractor_type().to_ascii_uppercase() == upper)
    }

    /// False only for the two page-scrape pseudo-clients and YOUTUBEAPI.
    pub fn is_player_api(&self) -> bool {
        !matches!(
            self,
            YouTubeClientConfig::YoutubewebHtmlMobile
                | YouTubeClientConfig::YoutubewebHtmlPc
                | YouTubeClientConfig::Youtubeapi
        )
    }

    pub fn is_onesie_request(&self) -> bool {
        // Original ONESIE_TYPES (§2.1).
        matches!(
            self,
            YouTubeClientConfig::OnesieMweb
                | YouTubeClientConfig::OnesieTvApi
                | YouTubeClientConfig::OnesieAndroidX86
        )
    }

    pub fn is_onesie_skip_encrypt(&self) -> bool {
        *self == YouTubeClientConfig::OnesieAndroidX86
    }

    /// Original `isNeedVisitorDataHeader()` set (§2.1).
    pub fn need_visitor_data_header(&self) -> bool {
        matches!(
            self,
            YouTubeClientConfig::WebEmbedded
                | YouTubeClientConfig::IosApi
                | YouTubeClientConfig::AndroidVr
                | YouTubeClientConfig::AndroidVrUpgraded
                | YouTubeClientConfig::TvApi
                | YouTubeClientConfig::OnesieTvApi
                | YouTubeClientConfig::OnesieMweb
                | YouTubeClientConfig::TvSimply
                | YouTubeClientConfig::Visionos
                | YouTubeClientConfig::TvSamsung
        )
    }

    /// Original `isTvClient()` set (§2.1).
    pub fn is_tv_client(&self) -> bool {
        matches!(
            self,
            YouTubeClientConfig::TvApi
                | YouTubeClientConfig::OnesieTvApi
                | YouTubeClientConfig::TvDowngraded
                | YouTubeClientConfig::TvSamsung
        )
    }

    pub fn is_bot_detect_type(&self) -> bool {
        // Original BOT_DETECT_TYPES (§2.1).
        matches!(
            self,
            YouTubeClientConfig::Desktop
                | YouTubeClientConfig::Mweb
                | YouTubeClientConfig::WebEmbedded
                | YouTubeClientConfig::IosApi
                | YouTubeClientConfig::AndroidApi
                | YouTubeClientConfig::WebSafari
        )
    }

    /// Innertube player endpoint for this client. (No entry in the table
    /// has a null host after the K5-A correction; the fallback is
    /// retained only because `host` is typed nullable in the Kotlin
    /// source.) No API key is ever appended (see module doc).
    pub fn player_url(&self) -> String {
        format!(
            "https://{}/youtubei/v1/player?prettyPrint=false",
            self.spec().host.unwrap_or("www.youtube.com")
        )
    }
}

#[cfg(test)]
mod tests {
    use super::YouTubeClientConfig::*;

    use super::*;

    #[test]
    fn client_table_has_all_32_clients_in_source_order() {
        let entries = YouTubeClientConfig::all();
        assert_eq!(32, entries.len());
        assert_eq!(Mweb, entries[0]);
        assert_eq!(ReelApiAndroid, entries[31]);
        // Order spot-checks across the table.
        assert_eq!(WebEmbedded, entries[2]);
        assert_eq!(Desktop, entries[8]);
        assert_eq!(OnesieTvApi, entries[14]);
        assert_eq!(AndroidVr, entries[17]);
        assert_eq!(Mediaconnect, entries[23]);
        assert_eq!(YoutubewebHtmlPc, entries[24]);
        assert_eq!(Youtubeapi, entries[26]);
        assert_eq!(AndroidApi, entries[28]);
        assert_eq!(OnesieAndroidX86, entries[30]);
    }

    #[test]
    fn client_table_spot_checks() {
        let mweb = Mweb.spec();
        assert_eq!("MWEB", mweb.client_name);
        assert_eq!("2.20260708.05.00", mweb.client_version);
        assert_eq!(Some("m.youtube.com"), mweb.host);
        assert!(mweb.gvs_pot_required);

        assert_eq!(101, Visionos.spec().innertube_client_name);
        assert_eq!("1.65.10", AndroidVr.spec().client_version);
        assert_eq!("1.71.26", AndroidVrUpgraded.spec().client_version);

        let x86 = OnesieAndroidX86.spec();
        assert!(x86.player_params.is_some());
        assert_eq!(
            1,
            YouTubeClientConfig::all()
                .iter()
                .filter(|c| c.spec().player_params.is_some())
                .count()
        );
        assert!(x86.player_pot_required);
        assert!(OnesieAndroidX86.is_onesie_skip_encrypt());

        assert!(Desktop.spec().use_sabr_link);
        assert_eq!("desktop", Desktop.extractor_type());
    }

    #[test]
    fn client_player_url_has_no_api_key() {
        assert_eq!(
            "https://m.youtube.com/youtubei/v1/player?prettyPrint=false",
            Mweb.player_url()
        );
        assert_eq!(
            "https://www.youtube.com/youtubei/v1/player?prettyPrint=false",
            YoutubewebHtmlMobile.player_url()
        );
        for client in YouTubeClientConfig::all() {
            assert!(!client.player_url().contains("key="), "{client:?}");
            let spec = client.spec();
            // No spec field anywhere carries an API key.
            assert!(!spec.client_name.contains("key="), "{client:?}");
            assert!(!spec.client_version.contains("key="), "{client:?}");
            assert!(!spec.host.unwrap_or("").contains("key="), "{client:?}");
            assert!(
                !spec.user_agent.unwrap_or("").contains("key="),
                "{client:?}"
            );
            assert!(
                !spec.player_params.unwrap_or("").contains("key="),
                "{client:?}"
            );
            for (key, value) in spec.context_fields {
                assert!(!key.contains("key="), "{client:?}");
                assert!(!value.contains("key="), "{client:?}");
            }
        }
    }

    #[test]
    fn onesie_android_x86_is_the_only_player_pot_required() {
        let required: Vec<YouTubeClientConfig> = YouTubeClientConfig::all()
            .iter()
            .copied()
            .filter(|c| c.spec().player_pot_required)
            .collect();
        assert_eq!(vec![OnesieAndroidX86], required);
    }

    #[test]
    fn client_helper_sets_match_spec() {
        let not_player_api: Vec<YouTubeClientConfig> = YouTubeClientConfig::all()
            .iter()
            .copied()
            .filter(|c| !c.is_player_api())
            .collect();
        assert_eq!(
            vec![YoutubewebHtmlPc, YoutubewebHtmlMobile, Youtubeapi],
            not_player_api
        );

        let onesie: Vec<YouTubeClientConfig> = YouTubeClientConfig::all()
            .iter()
            .copied()
            .filter(|c| c.is_onesie_request())
            .collect();
        assert_eq!(vec![OnesieMweb, OnesieTvApi, OnesieAndroidX86], onesie);
        assert!(!OnesieAndroidApi.is_onesie_request());

        assert!(TvSamsung.is_tv_client());
        assert!(Mweb.is_bot_detect_type());
        assert!(TvSimply.need_visitor_data_header());
    }

    #[test]
    fn client_helper_set_sizes_match_spec() {
        let count = |f: fn(&YouTubeClientConfig) -> bool| {
            YouTubeClientConfig::all().iter().filter(|c| f(c)).count()
        };
        assert_eq!(6, count(|c| c.is_bot_detect_type()));
        assert_eq!(10, count(|c| c.need_visitor_data_header()));
        assert_eq!(4, count(|c| c.is_tv_client()));
        assert_eq!(3, count(|c| c.is_onesie_request()));
        assert_eq!(1, count(|c| c.is_onesie_skip_encrypt()));
    }

    #[test]
    fn from_extractor_type_round_trips_all_32() {
        for client in YouTubeClientConfig::all() {
            assert_eq!(
                Some(*client),
                YouTubeClientConfig::from_extractor_type(client.extractor_type()),
                "{client:?}"
            );
            // Kotlin uppercases before valueOf, so SCREAMING_SNAKE works too.
            assert_eq!(
                Some(*client),
                YouTubeClientConfig::from_extractor_type(
                    &client.extractor_type().to_ascii_uppercase()
                ),
                "{client:?}"
            );
        }
        assert_eq!(
            None,
            YouTubeClientConfig::from_extractor_type("no_such_client")
        );
        assert_eq!(
            Some(OnesieMweb),
            YouTubeClientConfig::from_extractor_type("onesie_mweb")
        );
    }

    #[test]
    fn source_quirks_are_kept_verbatim() {
        // IOS_CREATOR: the missing "(" after the version is in the source.
        let ios_creator_ua = IosCreator.spec().user_agent.expect("UA present");
        assert!(
            ios_creator_ua.contains("24.30.100iPhone16,2"),
            "{ios_creator_ua}"
        );
        // ANDROID_API / ONESIE_ANDROID_API: double space in the UA.
        for client in [AndroidApi, OnesieAndroidApi] {
            let ua = client.spec().user_agent.expect("UA present");
            assert!(ua.contains("(Linux; U;  Android 11)"), "{ua}");
        }
        // Template tokens stay literal.
        let creator_ua = AndroidCreator.spec().user_agent.expect("UA present");
        assert!(creator_ua.contains("{androidRelease}"), "{creator_ua}");
        assert!(ReelApiAndroid
            .spec()
            .context_fields
            .contains(&("androidSdkVersion", "{androidSdk}")));
        assert!(AndroidCreator
            .spec()
            .context_fields
            .contains(&("osVersion", "{androidOsVersion}")));
    }
}
