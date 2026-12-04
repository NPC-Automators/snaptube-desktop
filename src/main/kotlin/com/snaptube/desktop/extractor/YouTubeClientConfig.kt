package com.snaptube.desktop.extractor

import java.util.Locale

/**
 * The exact YouTube Innertube client table of the original SnapTube
 * extractor (EXTRACTOR-RE.md §2.1, decompiled `youtube/ClientConfig.java`):
 * all 32 clients, in the source table's order.
 *
 * RE finding: there is **no apiKey anywhere** in this table, and no `key=`
 * query parameter is ever sent — the player URL is only
 * `https://<host>/youtubei/v1/player?prettyPrint=false` (see [playerUrl]).
 *
 * Dynamic device values: in the original, parts of some user agents and
 * client fields come from the host device (`sy7.b()` = Android release
 * string, `sy7.a()` = Android SDK int, `sy7.d()` = OS version string).
 * Those are kept here as literal templates with the tokens
 * `{androidRelease}` (sy7.b), `{androidSdk}` (sy7.a) and
 * `{androidOsVersion}` (sy7.d) instead of any fabricated device value;
 * callers substitute real values before sending.
 */

// addClientFields user agents shared by several clients (verbatim strings).
private const val IPAD_UA =
    "Mozilla/5.0 (iPad; CPU OS 16_7_10 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/16.6 Mobile/15E148 Safari/604.1,gzip(gfe)"
private const val SAFARI_MAC_UA =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/15.5 Safari/605.1.15,gzip(gfe)"
private const val COBALT_UA = "Mozilla/5.0 (ChromiumStylePlatform) Cobalt/Version"

// addAndroidFields(): androidSdkVersion = sy7.a(), osName, osVersion = sy7.d().
private val ANDROID_DYNAMIC_FIELDS: Map<String, String> = mapOf(
    "androidSdkVersion" to "{androidSdk}",
    "osName" to "Android",
    "osVersion" to "{androidOsVersion}"
)

// addIOSFields(), verbatim.
private val IOS_FIELDS: Map<String, String> = mapOf(
    "deviceMake" to "Apple",
    "deviceModel" to "iPhone16,2",
    "osName" to "iPhone",
    "osVersion" to "18.3.2.22D82"
)

private val VR_FIELDS: Map<String, String> = mapOf(
    "deviceMake" to "Oculus",
    "deviceModel" to "Quest 3",
    "androidSdkVersion" to "32",
    "osName" to "Android",
    "osVersion" to "12L"
)

private val ANDROID_11_SDK30_FIELDS: Map<String, String> = mapOf(
    "androidSdkVersion" to "30",
    "osName" to "Android",
    "osVersion" to "11"
)

enum class YouTubeClientConfig(
    val clientName: String,
    val clientVersion: String,
    val host: String?,
    val requireJsPlayer: Boolean,
    val gvsPotRequired: Boolean,
    val loginAuthSupport: Boolean,
    val innertubeClientName: Int,
    val supportMultiAudioTracks: Boolean,
    val playerPotRequired: Boolean,
    val playerPotRecommended: Boolean,
    val deprecated: Boolean,
    val useSabrLink: Boolean,
    val playerParams: String? = null,
    val userAgent: String? = null,
    val contextFields: Map<String, String> = emptyMap()
) {
    MWEB(
        "MWEB", "2.20260708.05.00", "m.youtube.com",
        true, true, true, 2, false, false, false, false, false,
        null, IPAD_UA
    ),
    ONESIE_MWEB(
        "MWEB", "2.20260708.05.00", "m.youtube.com",
        true, true, true, 0, false, false, false, true, false,
        null, IPAD_UA
    ),
    WEB_EMBEDDED(
        "WEB_EMBEDDED_PLAYER", "2.20260708.00.00", "www.youtube.com",
        true, false, true, 0, true, false, false, false, false,
        null, SAFARI_MAC_UA
    ),
    ANDROID_CREATOR(
        "ANDROID_CREATOR", "24.30.100", "m.youtube.com",
        false, false, false, 0, false, false, false, true, false,
        null, "com.google.android.apps.youtube.creator/24.30.100 (Linux; U; {androidRelease}) gzip", ANDROID_DYNAMIC_FIELDS
    ),
    IOS_API(
        "IOS", "21.26.4", "m.youtube.com",
        false, true, false, 5, true, false, false, true, false,
        null, "com.google.ios.youtube/21.26.4 (iPhone16,2; U; CPU iOS 18_3_2 like Mac OS X;)", IOS_FIELDS
    ),
    VISIONOS(
        // innertubeClientName is written in the source as
        // ExtractException.ERR_LOGIN_REQUIRED_BOT, i.e. 101 (quoted as-is).
        "VISIONOS", "1.03", "www.youtube.com",
        false, false, false, 101, true, false, false, false, false,
        null, "com.google.visionosyoutube/1.03 (RealityDevice17,1; U; CPU visionOS 26_6_1 like Mac OS X; en_US) gzip", mapOf(
            "deviceMake" to "Apple",
            "deviceModel" to "RealityDevice17,1",
            "osName" to "visionOS",
            "osVersion" to "26.6.1"
        )
    ),
    ANDROID_MUSIC_API(
        "ANDROID_MUSIC", "7.11.50", "music.youtube.com",
        false, true, false, 0, false, false, false, true, false,
        null, "com.google.android.apps.youtube.music/7.11.50 (Linux; U; {androidRelease}) gzip", ANDROID_DYNAMIC_FIELDS
    ),
    WEB_MUSIC_API(
        "WEB_REMIX", "1.20260707.12.00", "music.youtube.com",
        true, true, true, 67, false, false, false, false, false
    ),
    DESKTOP(
        "WEB", "2.20260708.00.00", "www.youtube.com",
        true, true, false, 1, false, false, false, true, true,
        null, null, mapOf("platform" to "DESKTOP")
    ),
    TV_EMBEDDED(
        "TVHTML5_SIMPLY_EMBEDDED_PLAYER", "2.0", "www.youtube.com",
        true, false, true, 0, false, false, false, true, false
    ),
    TV_API(
        "TVHTML5", "7.20260707.07.00", "www.youtube.com",
        true, false, true, 7, true, false, false, false, false,
        null, COBALT_UA
    ),
    TV_SIMPLY(
        "TVHTML5_SIMPLY", "1.0", "www.youtube.com",
        true, true, false, 75, true, false, false, false, false,
        null, "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/135.0.0.0 Safari/537.36"
    ),
    TV_DOWNGRADED(
        "TVHTML5", "5.20260707", "www.youtube.com",
        true, false, true, 75, true, false, false, true, false,
        null, COBALT_UA
    ),
    TV_SAMSUNG(
        "TVHTML5", "5.20260707", "www.youtube.com",
        true, false, true, 7, true, false, false, false, false,
        null, "Mozilla/5.0 (SMART-TV; Linux; Tizen 2.4.0) AppleWebKit/538.1 (KHTML, like Gecko) Version/2.4.0 TV Safari/538.1", mapOf(
            "deviceMake" to "Samsung",
            "deviceModel" to "UKS9800",
            "osName" to "Tizen",
            "osVersion" to "2.4.0"
        )
    ),
    ONESIE_TV_API(
        "TVHTML5", "7.20260707.07.00", "www.youtube.com",
        true, false, true, 7, false, false, false, false, false,
        null, COBALT_UA
    ),
    WEB_SAFARI(
        "WEB", "2.20260708.00.00", "www.youtube.com",
        true, true, true, 0, false, false, false, false, true,
        null, SAFARI_MAC_UA
    ),
    WEB_CREATOR(
        "WEB_CREATOR", "1.20260708.06.00", "www.youtube.com",
        true, true, true, 0, false, false, false, false, false
    ),
    ANDROID_VR(
        "ANDROID_VR", "1.65.10", "www.youtube.com",
        false, false, false, 28, false, false, false, true, true,
        null, "com.google.android.apps.youtube.vr.oculus/1.65.10 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip", VR_FIELDS
    ),
    ANDROID_VR_UPGRADED(
        "ANDROID_VR", "1.71.26", "www.youtube.com",
        false, false, false, 28, false, false, false, true, true,
        null, "com.google.android.apps.youtube.vr.oculus/1.71.26 (Linux; U; Android 12L; eureka-user Build/SQ3A.220605.009.A1) gzip", VR_FIELDS
    ),
    ANDROID_TESTSUITE(
        "ANDROID_TESTSUITE", "1.9", "www.youtube.com",
        false, false, false, 0, false, false, false, true, false,
        null, "com.google.android.youtube/1.9 (Linux; U; Android 11) gzip", ANDROID_11_SDK30_FIELDS
    ),
    ANDROID_PRODUCER(
        "ANDROID_PRODUCER", "0.111.1", "www.youtube.com",
        false, false, false, 0, false, false, false, true, false,
        null, "com.google.android.apps.youtube.producer/0.111.1 (Linux; U; Android 11) gzip", ANDROID_11_SDK30_FIELDS
    ),
    IOS_MUSIC(
        "IOS_MUSIC", "7.08.2", "www.youtube.com",
        false, false, false, 0, false, false, false, true, false,
        null, "com.google.ios.youtubemusic/7.08.2 (iPhone16,2; U; CPU iOS 17_5_1 like Mac OS X;)", IOS_FIELDS
    ),
    IOS_CREATOR(
        // The missing "(" after the version is in the source, verbatim.
        "IOS_CREATOR", "24.30.100", "www.youtube.com",
        false, false, false, 0, false, false, false, true, false,
        null, "com.google.ios.ytcreator/24.30.100iPhone16,2; U; CPU iOS 17_5_1 like Mac OS X;)", IOS_FIELDS
    ),
    MEDIACONNECT(
        "MEDIA_CONNECT_FRONTEND", "0.1", "www.youtube.com",
        false, false, false, 0, false, false, false, true, false
    ),
    YOUTUBEWEB_HTML_PC(
        // Page-scrape pseudo-client: isPlayerApi() == false.
        "WEB", "2.20240718.01.00", "www.youtube.com",
        true, false, false, 0, true, false, false, true, false
    ),
    YOUTUBEWEB_HTML_MOBILE(
        // Page-scrape pseudo-client: isPlayerApi() == false. Host is
        // "www.youtube.com" (K5-A correction: the audit recovered the
        // source host value; it is not null).
        "MWEB", "2.20260708.05.00", "www.youtube.com",
        true, true, false, 0, false, false, false, false, false
    ),
    YOUTUBEAPI(
        // Not an Innertube call (official-API path): isPlayerApi() == false.
        // Host is "www.youtube.com" (K5-A correction, as above).
        "ANDROID", "19.28.35", "www.youtube.com",
        false, false, false, 0, true, false, false, false, true
    ),
    YOUTUBEWEB_EMBED_PLAYER(
        "ANDROID_EMBEDDED_PLAYER", "19.28.35", "m.youtube.com",
        false, false, false, 0, false, false, false, false, false
    ),
    ANDROID_API(
        // Double space in "(Linux; U;  Android 11)" is in the source.
        "ANDROID", "21.26.364", "m.youtube.com",
        false, false, false, 3, false, false, false, false, false,
        null, "com.google.android.youtube/21.26.364 (Linux; U;  Android 11) gzip", mapOf(
            "osVersion" to "11",
            "osName" to "Android"
        )
    ),
    ONESIE_ANDROID_API(
        // Despite the name, isOnesieRequest() is false for this entry (§2.1).
        "ANDROID", "21.26.364", "m.youtube.com",
        false, false, false, 3, false, false, false, true, false,
        null, "com.google.android.youtube/21.26.364 (Linux; U;  Android 11) gzip", mapOf(
            "osVersion" to "11",
            "osName" to "Android"
        )
    ),
    ONESIE_ANDROID_X86(
        // The only entry with a non-null playerParams, the only
        // playerPotRequired entry, and the only isOnesieSkipEncrypt entry.
        "ANDROID", "20.51", "m.youtube.com",
        false, false, false, 3, false, true, false, false, false,
        "YAHIAQHwBAH4BAGiBhUBRjgLxeEsOtiCEU04oesIlhrQEA8%3D",
        "com.google.android.youtube/20.51 (Linux; U; Android 14) gzip", mapOf(
            "osVersion" to "14",
            "osName" to "Android",
            "deviceMake" to "Google",
            "deviceModel" to "Android SDK built for x86",
            "deviceCodename" to "ranchu;"
        )
    ),
    REEL_API_ANDROID(
        "ANDROID", "21.03.36", "youtubei.googleapis.com",
        false, false, false, 0, true, false, false, false, true,
        null, null, mapOf("androidSdkVersion" to "{androidSdk}")
    );

    /** Original `getExtractorType()`: the lowercase enum name. */
    val extractorType: String
        get() = name.lowercase(Locale.ROOT)

    /** False only for the two page-scrape pseudo-clients and YOUTUBEAPI. */
    fun isPlayerApi(): Boolean =
        this != YOUTUBEWEB_HTML_MOBILE && this != YOUTUBEWEB_HTML_PC && this != YOUTUBEAPI

    fun isOnesieRequest(): Boolean = this in ONESIE_TYPES

    fun isOnesieSkipEncrypt(): Boolean = this == ONESIE_ANDROID_X86

    /** Original `isNeedVisitorDataHeader()` set (§2.1). */
    fun needVisitorDataHeader(): Boolean = this in NEED_VISITOR_DATA_HEADER_TYPES

    /** Original `isTvClient()` set (§2.1). */
    fun isTvClient(): Boolean = this in TV_TYPES

    fun isBotDetectType(): Boolean = this in BOT_DETECT_TYPES

    /**
     * Innertube player endpoint for this client. (No entry in the table
     * has a null host after the K5-A correction; the `?:` fallback is
     * retained only because [host] is typed nullable.) No API key is ever
     * appended (see class doc).
     */
    fun playerUrl(): String =
        "https://${host ?: "www.youtube.com"}/youtubei/v1/player?prettyPrint=false"

    companion object {
        /** Original `BOT_DETECT_TYPES` (§2.1). */
        val BOT_DETECT_TYPES: Set<YouTubeClientConfig> = setOf(
            DESKTOP, MWEB, WEB_EMBEDDED, IOS_API, ANDROID_API, WEB_SAFARI
        )

        val NEED_VISITOR_DATA_HEADER_TYPES: Set<YouTubeClientConfig> = setOf(
            WEB_EMBEDDED, IOS_API, ANDROID_VR, ANDROID_VR_UPGRADED, TV_API,
            ONESIE_TV_API, ONESIE_MWEB, TV_SIMPLY, VISIONOS, TV_SAMSUNG
        )

        val TV_TYPES: Set<YouTubeClientConfig> = setOf(
            TV_API, ONESIE_TV_API, TV_DOWNGRADED, TV_SAMSUNG
        )

        val ONESIE_TYPES: Set<YouTubeClientConfig> = setOf(
            ONESIE_MWEB, ONESIE_TV_API, ONESIE_ANDROID_X86
        )

        /** Original `ClientConfig.getConfig(extractorType)`. */
        fun fromExtractorType(extractorType: String): YouTubeClientConfig =
            valueOf(extractorType.uppercase(Locale.ROOT))
    }
}
