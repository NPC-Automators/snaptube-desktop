//! The YouTube codec table, a faithful transcription of the Kotlin
//! `YouTubeCodecTable.kt` (itself a transcription of the original
//! SnapTube `YoutubeCodec.java`, EXTRACTOR-RE.md §2.3): the itag/codec
//! identity of a YouTube format is decided by this table, never parsed
//! from the format's mimeType.
//!
//! `tag` is the source `getTag()` value: the entry's mockTag when one is
//! set, otherwise the decimal `itag` (the source `originTag`). Several
//! entries can share one itag (e.g. itag 140 is both the MP3-128K mock
//! and the real M4A-128K format); they are told apart by `tag`.
//!
//! `container` is the subtype of the source `mime` value (e.g. `"mp4"`
//! for `"video/mp4"`). `height` is derived from the source alias
//! ("720P HD" -> 720; "2K"/"4K"/"8K" -> 1440/2160/2880, matching the
//! source `getUmpQuality()` mapping); `fps` comes from a "60FPS" alias
//! or a `_30FPS`/`_60FPS` enum-name suffix (HLS entries). The source
//! table has no width and no vcodec/acodec values, so those stay at
//! their defaults here rather than being guessed.
//!
//! `sabr_support` is the source `isSabrSupport` flag (Wave K4e): in
//! `YoutubeCodec.java` it is the LAST parameter of the 11-arg
//! constructor; the 10-arg constructor delegates with `false`. Every
//! 11-arg call site in the decompiled source passes the literal `true`
//! and every other entry uses the 10-arg form, so the extraction is
//! unambiguous for all 112 entries: 48 entries are SABR-supported. See
//! docs/K4E-NOTES.md on `main`.
//!
//! K5-A corrections (audit-resolved constants): the recommendBitrate
//! (`bitrate_kbps`) of the 144P family is 200 and of the 240P family is
//! 300, and HLS_720P_60FPS has itag 300 (tag `"300"`).

use crate::model::MediaKind;

/// One entry of the codec table (Kotlin `YouTubeCodecInfo`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct YouTubeCodecInfo {
    pub tag: &'static str,
    pub itag: i32,
    pub kind: MediaKind,
    pub container: &'static str,
    pub width: i32,
    pub height: i32,
    pub fps: i32,
    pub bitrate_kbps: i32,
    pub vcodec: &'static str,
    pub acodec: &'static str,
    pub need_native_mux: bool,
    pub playable: bool,
    pub sabr_support: bool,
}

impl YouTubeCodecInfo {
    /// Source `YoutubeCodec.isSabrSupport()`.
    pub fn is_sabr_support(&self) -> bool {
        self.sabr_support
    }
}

/// Audio entry: width/height/fps stay 0, no native mux, playable —
/// the Kotlin defaults for every audio row of the table.
const fn audio_entry(
    tag: &'static str,
    itag: i32,
    container: &'static str,
    bitrate_kbps: i32,
    sabr_support: bool,
) -> YouTubeCodecInfo {
    YouTubeCodecInfo {
        tag,
        itag,
        kind: MediaKind::Audio,
        container,
        width: 0,
        height: 0,
        fps: 0,
        bitrate_kbps,
        vcodec: "",
        acodec: "",
        need_native_mux: false,
        playable: true,
        sabr_support,
    }
}

/// Video entry: width and vcodec/acodec stay at the Kotlin defaults.
/// (Argument count mirrors the Kotlin table's field list verbatim.)
#[allow(clippy::too_many_arguments)]
const fn video_entry(
    tag: &'static str,
    itag: i32,
    container: &'static str,
    height: i32,
    fps: i32,
    bitrate_kbps: i32,
    need_native_mux: bool,
    playable: bool,
    sabr_support: bool,
) -> YouTubeCodecInfo {
    YouTubeCodecInfo {
        tag,
        itag,
        kind: MediaKind::Video,
        container,
        width: 0,
        height,
        fps,
        bitrate_kbps,
        vcodec: "",
        acodec: "",
        need_native_mux,
        playable,
        sabr_support,
    }
}

/// The full `YoutubeCodec` table (112 entries), transcribed from the
/// decompiled `YoutubeCodec.java` in enum order.
pub static ENTRIES: &[YouTubeCodecInfo] = &[
    // MP3_48K
    audio_entry("_youtube_mp3_48k", 139, "mp3", 48, false),
    // M4A_48K
    audio_entry("139", 139, "m4a", 48, false),
    // MP3_50K
    audio_entry("webm_youtube_webm_mp3_50k", 249, "mp3", 50, true),
    // OPUS_50K
    audio_entry("249", 249, "webm", 50, true),
    // MP3_70K
    audio_entry("webm_youtube_webm_mp3_70k", 250, "mp3", 70, true),
    // OPUS_70K
    audio_entry("250", 250, "webm", 70, true),
    // MP3_128K
    audio_entry("_youtube_mp3_128k", 140, "mp3", 128, true),
    // M4A_128K
    audio_entry("140", 140, "m4a", 128, true),
    // MP4_128K_MOCK
    audio_entry("webm_youtube_webm_mp3_128k", 171, "mp3", 128, false),
    // VORBIS_128K
    audio_entry("171", 171, "webm", 128, false),
    // MP3_160K
    audio_entry("webm_youtube_webm_mp3_160k", 251, "mp3", 160, true),
    // OPUS_160K
    audio_entry("251", 251, "webm", 160, true),
    // MP3_256K
    audio_entry("_youtube_mp3_256k", 141, "mp3", 256, false),
    // M4A_256K
    audio_entry("141", 141, "m4a", 256, false),
    // MP3_256K_MOCK
    audio_entry("webm_youtube_webm_mp3_256k", 172, "mp3", 256, false),
    // VORBIS_256K
    audio_entry("172", 172, "webm", 256, false),
    // MP3_MOCK_256K_WITH_WEBM_160
    audio_entry(
        "webm_youtube_webm_mp3_mock_256_160k",
        251,
        "mp3",
        256,
        false,
    ),
    // MP3_MOCK_320K_WITH_M4A_256
    audio_entry("_youtube_mp3_mock_320_256k", 141, "mp3", 320, false),
    // MP3_MOCK_320K_WITH_WEBM_256
    audio_entry(
        "webm_youtube_webm_mp3_mock_320_256k",
        172,
        "mp3",
        320,
        false,
    ),
    // MP3_MOCK_320K_WITH_WEBM_160
    audio_entry(
        "webm_youtube_webm_mp3_mock_320_160k",
        251,
        "mp3",
        320,
        false,
    ),
    // MP3_MOCK_70K_WITH_WEBM_50K
    audio_entry("webm_youtube_webm_mp3_70k", 249, "mp3", 70, false),
    // MP3_MOCK_70K_WITH_M4A_48
    audio_entry("webm_youtube_webm_mp3_70k", 139, "mp3", 70, false),
    // MP3_MOCK_70K_WITH_M4A_128
    audio_entry("webm_youtube_webm_mp3_70k", 140, "mp3", 70, false),
    // GP3_144P
    video_entry("17", 17, "mp4", 144, 0, 200, false, false, false),
    // MP4_144P_MUX
    video_entry(
        "_youtube_hd_144p",
        160,
        "mp4",
        144,
        0,
        200,
        true,
        true,
        true,
    ),
    // M4V_144P_VIDEO_278_MUX
    video_entry(
        "_youtube_webm_144P",
        278,
        "webm",
        144,
        0,
        200,
        true,
        true,
        true,
    ),
    // M4V_144P_VIDEO_394_MUX
    video_entry(
        "_youtube_hd_144p",
        394,
        "mp4",
        144,
        0,
        200,
        true,
        true,
        false,
    ),
    // M4V_144P_VIDEO_ONLY
    video_entry("160", 160, "mp4", 144, 0, 200, true, true, true),
    // M4V_144P_VIDEO_278
    video_entry("278", 278, "webm", 144, 0, 200, true, true, true),
    // M4V_144P_VIDEO_394
    video_entry("394", 394, "mp4", 144, 0, 200, true, true, false),
    // GP3_180P
    video_entry("1800", 1800, "mp4", 180, 0, 250, false, true, false),
    // GP3_240P
    video_entry("36", 36, "mp4", 240, 0, 300, false, true, false),
    // MP4_240P_MUX
    video_entry(
        "_youtube_hd_240p",
        133,
        "mp4",
        240,
        0,
        300,
        true,
        true,
        true,
    ),
    // M4V_240P_VIDEO_242_MUX
    video_entry(
        "_youtube_webm_240P",
        242,
        "webm",
        240,
        0,
        300,
        true,
        true,
        true,
    ),
    // M4V_240P_VIDEO_395_MUX
    video_entry(
        "_youtube_hd_240p",
        395,
        "mp4",
        240,
        0,
        300,
        true,
        true,
        false,
    ),
    // M4V_240P_VIDEO_ONLY
    video_entry("133", 133, "mp4", 240, 0, 300, true, true, true),
    // M4V_240P_VIDEO_242
    video_entry("242", 242, "webm", 240, 0, 300, true, true, true),
    // M4V_240P_VIDEO_395
    video_entry("395", 395, "mp4", 240, 0, 300, true, true, false),
    // MP4_360P
    video_entry("18", 18, "mp4", 360, 0, 750, false, true, false),
    // MP4_360P_MUX
    video_entry(
        "_youtube_hd_360p",
        134,
        "mp4",
        360,
        0,
        750,
        true,
        true,
        true,
    ),
    // M4V_360P_VIDEO_243_MUX
    video_entry(
        "_youtube_webm_360P",
        243,
        "webm",
        360,
        0,
        750,
        true,
        true,
        true,
    ),
    // M4V_360P_VIDEO_ONLY
    video_entry("134", 134, "mp4", 360, 0, 750, true, true, true),
    // M4V_360P_VIDEO_243
    video_entry("243", 243, "webm", 360, 0, 750, true, true, true),
    // M4V_360P_VIDEO_396
    video_entry("396", 396, "mp4", 360, 0, 750, true, true, false),
    // MP4_480P
    video_entry("43", 43, "mp4", 480, 0, 1000, false, true, false),
    // MP4_480P_MUX
    video_entry(
        "_youtube_hd_480p",
        135,
        "mp4",
        480,
        0,
        1000,
        true,
        true,
        true,
    ),
    // MP4_480P_MUX_212
    video_entry(
        "_youtube_hd_480p",
        212,
        "mp4",
        480,
        0,
        1000,
        true,
        true,
        false,
    ),
    // M4V_480P_VIDEO_ONLY_244_MUX
    video_entry(
        "_youtube_webm_480P",
        244,
        "webm",
        480,
        0,
        1000,
        true,
        true,
        true,
    ),
    // M4V_480P_VIDEO_ONLY_397_MUX
    video_entry(
        "_youtube_hd_480p",
        397,
        "mp4",
        480,
        0,
        1000,
        true,
        true,
        false,
    ),
    // M4V_480P_VIDEO_ONLY
    video_entry("135", 135, "mp4", 480, 0, 1000, true, true, true),
    // M4V_480P_VIDEO_ONLY_212
    video_entry("212", 212, "mp4", 480, 0, 1000, true, true, false),
    // M4V_480P_VIDEO_ONLY_244
    video_entry("244", 244, "webm", 480, 0, 1000, true, true, true),
    // M4V_480P_VIDEO_ONLY_397
    video_entry("397", 397, "mp4", 480, 0, 1000, true, true, false),
    // MP4_720P
    video_entry("22", 22, "mp4", 720, 0, 2500, false, true, false),
    // MP4_720P_MUX
    video_entry(
        "_youtube_hd_720p",
        136,
        "mp4",
        720,
        0,
        2500,
        true,
        true,
        true,
    ),
    // MP4_720P_HD_MUX
    video_entry(
        "_youtube_webm_720P",
        247,
        "webm",
        720,
        0,
        3500,
        true,
        true,
        true,
    ),
    // M4V_720P_VIDEO_ONLY_398_MUX
    video_entry(
        "_youtube_hd_720p",
        398,
        "mp4",
        720,
        0,
        3500,
        true,
        true,
        false,
    ),
    // M4V_720P_VIDEO_ONLY
    video_entry("136", 136, "mp4", 720, 0, 2500, true, true, true),
    // MP4_720P_HD
    video_entry("247", 247, "webm", 720, 0, 3500, true, true, true),
    // MP4_720P_HD_MP4
    video_entry("398", 398, "mp4", 720, 0, 3500, true, true, false),
    // MP4_720P_60FPS
    video_entry(
        "_youtube_hd_720p60fps",
        298,
        "mp4",
        720,
        60,
        3500,
        true,
        true,
        true,
    ),
    // M4V_720P_60FPS_VIDEO_ONLY
    video_entry("298", 298, "m4v", 720, 60, 3500, true, true, true),
    // WEBM_720P_60FPS_MUX
    video_entry(
        "_youtube_webm_720p60fps",
        302,
        "webm",
        720,
        60,
        3500,
        true,
        true,
        true,
    ),
    // WEBM_720P_60FPS_VIDEO_ONLY
    video_entry("302", 302, "webm", 720, 60, 3500, true, true, true),
    // MP4_1080P
    video_entry(
        "_youtube_hd_1080p",
        137,
        "mp4",
        1080,
        0,
        4000,
        true,
        true,
        true,
    ),
    // MP4_1080P_MUXED
    video_entry("37", 37, "mp4", 1080, 0, 4000, false, true, false),
    // M4V_1080P_VIDEO_ONLY
    video_entry("137", 137, "m4v", 1080, 0, 4000, true, true, true),
    // MP4_1080P_MUX
    video_entry(
        "_youtube_webm_1080p",
        248,
        "webm",
        1080,
        0,
        4000,
        true,
        true,
        true,
    ),
    // WEBM_1080P_VIDEO_ONLY
    video_entry("248", 248, "webm", 1080, 0, 4000, true, true, true),
    // MP4_1080P_VIDEO_399_MUX
    video_entry(
        "_youtube_hd_1080p",
        399,
        "mp4",
        1080,
        0,
        4000,
        true,
        true,
        true,
    ),
    // MP4_1080P_VIDEO_399
    video_entry("399", 399, "mp4", 1080, 0, 4000, true, true, true),
    // MP4_1080P_60FPS
    video_entry(
        "_youtube_hd_1080p60fps",
        299,
        "mp4",
        1080,
        60,
        7500,
        true,
        true,
        true,
    ),
    // M4V_1080P_60FPS_VIDEO_ONLY
    video_entry("299", 299, "m4v", 1080, 60, 7500, true, true, true),
    // MP4_1080P_60FPS_MUX
    video_entry(
        "_youtube_webm_1080p60fps",
        303,
        "webm",
        1080,
        60,
        7500,
        true,
        true,
        true,
    ),
    // WEBM_1080P_60FPS_VIDEO_ONLY
    video_entry("303", 303, "webm", 1080, 60, 7500, true, true, true),
    // MP4_2K
    video_entry(
        "_youtube_hd_2k",
        264,
        "mp4",
        1440,
        0,
        10000,
        true,
        true,
        false,
    ),
    // M4V_2K_VIDEO_ONLY
    video_entry("264", 264, "m4v", 1440, 0, 10000, true, true, false),
    // MP4_2K_MUX
    video_entry(
        "_youtube_webm_2k",
        271,
        "webm",
        1440,
        0,
        10000,
        true,
        true,
        false,
    ),
    // WEBM_2K_VIDEO_ONLY
    video_entry("271", 271, "webm", 1440, 0, 10000, true, true, false),
    // MP4_2K_60FPS_MUX
    video_entry(
        "_youtube_webm_2k60fps",
        308,
        "webm",
        1440,
        60,
        18000,
        true,
        true,
        true,
    ),
    // WEBM_2K_60FPS_VIDEO_ONLY
    video_entry("308", 308, "webm", 1440, 60, 18000, true, true, true),
    // MP4_4K
    video_entry("266", 266, "mp4", 2160, 0, 25000, true, true, false),
    // M4V_4K_VIDEO_ONLY
    video_entry("266", 266, "m4v", 2160, 0, 25000, true, true, false),
    // MP4_4K_MUX
    video_entry(
        "_youtube_webm_4k",
        313,
        "webm",
        2160,
        0,
        25000,
        true,
        true,
        false,
    ),
    // WEBM_4K_VIDEO_ONLY
    video_entry("313", 313, "webm", 2160, 0, 25000, true, true, false),
    // MP4_4K_60FPS_MUX
    video_entry(
        "_youtube_webm_4k60fps",
        315,
        "webm",
        2160,
        60,
        46000,
        true,
        true,
        true,
    ),
    // WEBM_4K_60FPS_VIDEO_ONLY
    video_entry("315", 315, "webm", 2160, 60, 46000, true, true, true),
    // MP4_8K
    video_entry(
        "_youtube_hd_8K",
        571,
        "mp4",
        2880,
        0,
        50000,
        true,
        true,
        true,
    ),
    // MP4_8K_VIDEO_ONLY
    video_entry("571", 571, "mp4", 2880, 0, 50000, true, true, true),
    // MP4_8K_60FPS
    video_entry(
        "_youtube_hd_8K",
        702,
        "mp4",
        2880,
        60,
        50000,
        true,
        true,
        false,
    ),
    // MP4_8K_60FPS_VIDEO_ONLY
    video_entry("702", 702, "mp4", 2880, 60, 50000, true, true, false),
    // MP4_8K_VIDEO_MUX
    video_entry(
        "_youtube_webm_8k",
        272,
        "webm",
        2880,
        0,
        50000,
        true,
        true,
        false,
    ),
    // WEBM_8K_VIDEO_ONLY
    video_entry("272", 272, "webm", 2880, 0, 50000, true, true, false),
    // MP4_360P_VIMEO
    video_entry("360P - MP4", 8001, "mp4", 360, 0, 750, false, true, false),
    // MP4_540P_VIMEO
    video_entry("540P - MP4", 8002, "mp4", 540, 0, 1500, false, true, false),
    // MP4_720P_VIMEO
    video_entry("720P - MP4", 8003, "mp4", 720, 0, 2500, false, true, false),
    // MP4_1080P_VIMEO
    video_entry(
        "1080P - MP4",
        8004,
        "mp4",
        1080,
        0,
        4000,
        false,
        true,
        false,
    ),
    // MP4_480P_INS
    video_entry("480P - MP4", 9043, "mp4", 480, 0, 600, false, true, false),
    // MP4_540P_MUSICALLY
    video_entry("540P - MP4", 10002, "mp4", 540, 0, 600, false, true, false),
    // MP4_400P_FACEBOOK
    video_entry("MP4", 20001, "mp4", 0, 0, 750, false, true, false),
    // MP3_128K_MOBIUSPACE
    audio_entry("30001", 30001, "mp3", 128, false),
    // MP4_576P_MOBIUSPACE
    video_entry("30002", 30002, "mp4", 576, 0, 450, false, true, false),
    // HLS_144P_30FPS
    video_entry("91", 91, "mp4", 144, 30, 200, false, true, false),
    // HLS_240P_30FPS
    video_entry("92", 92, "mp4", 240, 30, 300, false, true, false),
    // HLS_360P_30FPS
    video_entry("93", 93, "mp4", 360, 30, 750, false, true, false),
    // HLS_480P_30FPS
    video_entry("94", 94, "mp4", 480, 30, 1000, false, true, false),
    // HLS_720P_30FPS
    video_entry("95", 95, "mp4", 720, 30, 2500, false, true, false),
    // HLS_720P_60FPS
    video_entry("300", 300, "mp4", 720, 60, 2500, false, true, false),
    // HLS_1080P_30FPS
    video_entry("96", 96, "mp4", 1080, 30, 4000, false, true, false),
    // HLS_1080P_60FPS
    video_entry("301", 301, "mp4", 1080, 60, 4000, false, true, false),
    // MP3_MOCK_128K_WITH_MP4
    audio_entry("40001", 40001, "mp3", 128, false),
    // M4A_MOCK_WITH_MP4
    audio_entry("40002", 40002, "m4a", 128, false),
];

/// The full table, in enum order (Kotlin `YouTubeCodecTable.entries`).
pub fn entries() -> &'static [YouTubeCodecInfo] {
    ENTRIES
}

/// First entry whose tag equals `tag` (the source `queryCodec`), or
/// `None`. First match wins, like the Kotlin `byTag` map built with a
/// first-wins scan over the entries.
pub fn for_tag(tag: &str) -> Option<&'static YouTubeCodecInfo> {
    ENTRIES.iter().find(|entry| entry.tag == tag)
}

/// Entry for an itag, or `None` when the itag is unknown (the original
/// drops formats with unknown itags, EXTRACTOR-RE.md §2.3). When several
/// entries share an itag, the origin entry — the one whose tag is the
/// decimal itag, i.e. the source entry with no mockTag — wins; otherwise
/// the first entry in table order wins. This is NOT a plain find.
pub fn for_itag(itag: i32) -> Option<&'static YouTubeCodecInfo> {
    let itag_tag = itag.to_string();
    ENTRIES
        .iter()
        .find(|entry| entry.itag == itag && entry.tag == itag_tag)
        .or_else(|| ENTRIES.iter().find(|entry| entry.itag == itag))
}

/// Whether any entry carries `itag` (Kotlin `isKnown`).
pub fn is_known(itag: i32) -> bool {
    ENTRIES.iter().any(|entry| entry.itag == itag)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Mirrors the Kotlin `codecTableSpotChecks` /
    // `codecTableUnplayableAndUnknownItags` tests
    // (ExtractorFrameworkTests.kt) and the SABR counts in
    // OriginalTrackAndPairingTests.kt.
    #[test]
    fn table_has_112_entries_in_enum_order() {
        assert_eq!(112, ENTRIES.len());
        assert_eq!(ENTRIES, entries());
        // Enum order is pinned at both ends.
        assert_eq!("_youtube_mp3_48k", ENTRIES[0].tag);
        assert_eq!("40002", ENTRIES[111].tag);
    }

    #[test]
    fn sabr_support_count_is_48() {
        assert_eq!(48, ENTRIES.iter().filter(|e| e.is_sabr_support()).count());
        // Spot checks from OriginalTrackAndPairingTests.kt.
        assert!(for_itag(140).expect("140").is_sabr_support()); // M4A_128K
        assert!(for_itag(249).expect("249").is_sabr_support()); // OPUS_50K
        assert!(for_itag(137).expect("137").is_sabr_support()); // M4V_1080P_VIDEO_ONLY
        assert!(for_tag("_youtube_hd_8K").expect("8K").is_sabr_support()); // MP4_8K
        assert!(!for_itag(18).expect("18").is_sabr_support()); // MP4_360P
        assert!(!for_itag(139).expect("139").is_sabr_support()); // M4A_48K
        assert!(!for_itag(141).expect("141").is_sabr_support()); // M4A_256K
        assert!(!for_itag(264).expect("264").is_sabr_support()); // M4V_2K_VIDEO_ONLY
        assert!(!for_tag("394").expect("394").is_sabr_support()); // M4V_144P_VIDEO_394
    }

    #[test]
    fn for_itag_spot_checks() {
        let mp4_360 = for_itag(18).expect("itag 18");
        assert_eq!("18", mp4_360.tag);
        assert_eq!(MediaKind::Video, mp4_360.kind);
        assert_eq!("mp4", mp4_360.container);
        assert_eq!(360, mp4_360.height);
        assert_eq!(750, mp4_360.bitrate_kbps);
        assert!(!mp4_360.need_native_mux);

        let mp4_720 = for_itag(22).expect("itag 22");
        assert_eq!("22", mp4_720.tag);
        assert_eq!(720, mp4_720.height);
        assert_eq!(2500, mp4_720.bitrate_kbps);
        assert!(!mp4_720.need_native_mux);

        // itag 137 has two entries; the origin entry (tag == "137", no
        // mockTag) is the M4V video-only format.
        let video137 = for_itag(137).expect("itag 137");
        assert_eq!("137", video137.tag);
        assert_eq!(MediaKind::Video, video137.kind);
        assert_eq!("m4v", video137.container);
        assert_eq!(1080, video137.height);
        assert_eq!(4000, video137.bitrate_kbps);
        assert!(video137.need_native_mux);

        // itag 140: the origin entry is M4A 128K; the MP3 mock shares
        // the itag.
        let audio140 = for_itag(140).expect("itag 140");
        assert_eq!("140", audio140.tag);
        assert_eq!(MediaKind::Audio, audio140.kind);
        assert_eq!("m4a", audio140.container);
        assert_eq!(128, audio140.bitrate_kbps);
        assert!(!audio140.need_native_mux);
    }

    #[test]
    fn for_tag_spot_checks() {
        let hd1080 = for_tag("_youtube_hd_1080p").expect("tag");
        assert_eq!("_youtube_hd_1080p", hd1080.tag);
        assert_eq!(137, hd1080.itag);

        let mp3_128 = for_tag("_youtube_mp3_128k").expect("tag");
        assert_eq!("mp3", mp3_128.container);
        assert_eq!(140, mp3_128.itag);

        // First match wins for a shared tag: "webm_youtube_webm_mp3_70k"
        // is MP3_70K's tag (itag 250) before it is reused by the three
        // MP3_MOCK_70K_* entries, as in the Kotlin first-wins byTag map.
        let mp3_70 = for_tag("webm_youtube_webm_mp3_70k").expect("tag");
        assert_eq!(250, mp3_70.itag);
        assert_eq!(70, mp3_70.bitrate_kbps);
        assert!(mp3_70.is_sabr_support());
    }

    #[test]
    fn unplayable_and_unknown_itags() {
        // GP3_144P is always marked unplayable (EXTRACTOR-RE.md §2.3).
        let gp3 = for_itag(17).expect("itag 17");
        assert_eq!("17", gp3.tag);
        assert!(!gp3.playable);

        assert_eq!(None, for_itag(99999));
        assert_eq!(None, for_tag("no_such_tag"));
        assert!(!is_known(99999));
        assert!(is_known(140));
    }

    #[test]
    fn hls_suffix_entries_carry_their_fps() {
        let hls720_60 = for_itag(300).expect("itag 300");
        assert_eq!("300", hls720_60.tag);
        assert_eq!(720, hls720_60.height);
        assert_eq!(60, hls720_60.fps);
        assert_eq!(2500, hls720_60.bitrate_kbps);

        let hls144 = for_itag(91).expect("itag 91");
        assert_eq!(144, hls144.height);
        assert_eq!(30, hls144.fps);
    }
}
