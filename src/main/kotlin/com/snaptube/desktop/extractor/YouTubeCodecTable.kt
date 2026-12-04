package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.MediaKind

/**
 * One entry of the original SnapTube `YoutubeCodec` table
 * (EXTRACTOR-RE.md §2.3): the itag/codec identity of a YouTube format is
 * decided by this table, never parsed from the format's mimeType.
 *
 * [tag] is the source `getTag()` value: the entry's mockTag when one is
 * set, otherwise the decimal [itag] (the source `originTag`). Several
 * entries can share one itag (e.g. itag 140 is both the MP3-128K mock and
 * the real M4A-128K format); they are told apart by [tag].
 *
 * [container] is the subtype of the source `mime` value (e.g. "mp4" for
 * "video/mp4"). [height] is derived from the source alias ("720P HD" ->
 * 720; "2K"/"4K"/"8K" -> 1440/2160/2880, matching the source
 * `getUmpQuality()` mapping); [fps] comes from a "60FPS" alias or a
 * `_30FPS`/`_60FPS` enum-name suffix (HLS entries). The source table has
 * no width and no vcodec/acodec fields, so those stay at their defaults
 * here rather than being guessed.
 *
 * [sabrSupport] is the source `isSabrSupport` flag (Wave K4e): in
 * `YoutubeCodec.java` it is the LAST parameter of the 11-arg
 * constructor (`this.isSabrSupport = z2`); the 10-arg constructor
 * delegates with `false`. Every 11-arg call site in the decompiled
 * source passes the literal `true` and every other entry uses the
 * 10-arg form, so the extraction is unambiguous for all 112 entries:
 * 48 entries are SABR-supported. See docs/K4E-NOTES.md.
 *
 * K5-A corrections (audit-resolved constants): the values previously
 * left as 0/-1 placeholders behind unrelated constant names
 * (`SnapAdConstants.SUCCESS_CODE`, `TrackConstant.SCAN_MAX_COUNT`) are
 * now recovered: the recommendBitrate ([bitrateKbps]) of the 144P family
 * is 200 and of the 240P family is 300, and HLS_720P_60FPS has itag 300
 * (tag "300"). The only still-unmodelled constant from that earlier note
 * is `SnapAdConstants.ERROR_CODE_JS`, which is only a qualityId of the
 * 2K entries and is not a field of this table.
 */
data class YouTubeCodecInfo(
    val tag: String,
    val itag: Int,
    val kind: MediaKind,
    val container: String,
    val width: Int = 0,
    val height: Int = 0,
    val fps: Int = 0,
    val bitrateKbps: Int = 0,
    val vcodec: String = "",
    val acodec: String = "",
    val needNativeMux: Boolean = false,
    val playable: Boolean = true,
    /** Source `YoutubeCodec.isSabrSupport()` (Wave K4e, see class doc). */
    val sabrSupport: Boolean = false
)

/**
 * The full `YoutubeCodec` table (112 entries), transcribed from the
 * decompiled `YoutubeCodec.java` in enum order.
 */
object YouTubeCodecTable {
    val entries: List<YouTubeCodecInfo> = listOf(
        // MP3_48K
        YouTubeCodecInfo("_youtube_mp3_48k", 139, MediaKind.AUDIO, "mp3", bitrateKbps = 48),
        // M4A_48K
        YouTubeCodecInfo("139", 139, MediaKind.AUDIO, "m4a", bitrateKbps = 48),
        // MP3_50K
        YouTubeCodecInfo("webm_youtube_webm_mp3_50k", 249, MediaKind.AUDIO, "mp3", bitrateKbps = 50, sabrSupport = true),
        // OPUS_50K
        YouTubeCodecInfo("249", 249, MediaKind.AUDIO, "webm", bitrateKbps = 50, sabrSupport = true),
        // MP3_70K
        YouTubeCodecInfo("webm_youtube_webm_mp3_70k", 250, MediaKind.AUDIO, "mp3", bitrateKbps = 70, sabrSupport = true),
        // OPUS_70K
        YouTubeCodecInfo("250", 250, MediaKind.AUDIO, "webm", bitrateKbps = 70, sabrSupport = true),
        // MP3_128K
        YouTubeCodecInfo("_youtube_mp3_128k", 140, MediaKind.AUDIO, "mp3", bitrateKbps = 128, sabrSupport = true),
        // M4A_128K
        YouTubeCodecInfo("140", 140, MediaKind.AUDIO, "m4a", bitrateKbps = 128, sabrSupport = true),
        // MP4_128K_MOCK
        YouTubeCodecInfo("webm_youtube_webm_mp3_128k", 171, MediaKind.AUDIO, "mp3", bitrateKbps = 128),
        // VORBIS_128K
        YouTubeCodecInfo("171", 171, MediaKind.AUDIO, "webm", bitrateKbps = 128),
        // MP3_160K
        YouTubeCodecInfo("webm_youtube_webm_mp3_160k", 251, MediaKind.AUDIO, "mp3", bitrateKbps = 160, sabrSupport = true),
        // OPUS_160K
        YouTubeCodecInfo("251", 251, MediaKind.AUDIO, "webm", bitrateKbps = 160, sabrSupport = true),
        // MP3_256K
        YouTubeCodecInfo("_youtube_mp3_256k", 141, MediaKind.AUDIO, "mp3", bitrateKbps = 256),
        // M4A_256K
        YouTubeCodecInfo("141", 141, MediaKind.AUDIO, "m4a", bitrateKbps = 256),
        // MP3_256K_MOCK
        YouTubeCodecInfo("webm_youtube_webm_mp3_256k", 172, MediaKind.AUDIO, "mp3", bitrateKbps = 256),
        // VORBIS_256K
        YouTubeCodecInfo("172", 172, MediaKind.AUDIO, "webm", bitrateKbps = 256),
        // MP3_MOCK_256K_WITH_WEBM_160
        YouTubeCodecInfo("webm_youtube_webm_mp3_mock_256_160k", 251, MediaKind.AUDIO, "mp3", bitrateKbps = 256),
        // MP3_MOCK_320K_WITH_M4A_256
        YouTubeCodecInfo("_youtube_mp3_mock_320_256k", 141, MediaKind.AUDIO, "mp3", bitrateKbps = 320),
        // MP3_MOCK_320K_WITH_WEBM_256
        YouTubeCodecInfo("webm_youtube_webm_mp3_mock_320_256k", 172, MediaKind.AUDIO, "mp3", bitrateKbps = 320),
        // MP3_MOCK_320K_WITH_WEBM_160
        YouTubeCodecInfo("webm_youtube_webm_mp3_mock_320_160k", 251, MediaKind.AUDIO, "mp3", bitrateKbps = 320),
        // MP3_MOCK_70K_WITH_WEBM_50K
        YouTubeCodecInfo("webm_youtube_webm_mp3_70k", 249, MediaKind.AUDIO, "mp3", bitrateKbps = 70),
        // MP3_MOCK_70K_WITH_M4A_48
        YouTubeCodecInfo("webm_youtube_webm_mp3_70k", 139, MediaKind.AUDIO, "mp3", bitrateKbps = 70),
        // MP3_MOCK_70K_WITH_M4A_128
        YouTubeCodecInfo("webm_youtube_webm_mp3_70k", 140, MediaKind.AUDIO, "mp3", bitrateKbps = 70),
        // GP3_144P
        YouTubeCodecInfo("17", 17, MediaKind.VIDEO, "mp4", height = 144, playable = false, bitrateKbps = 200),
        // MP4_144P_MUX
        YouTubeCodecInfo("_youtube_hd_144p", 160, MediaKind.VIDEO, "mp4", height = 144, needNativeMux = true, sabrSupport = true, bitrateKbps = 200),
        // M4V_144P_VIDEO_278_MUX
        YouTubeCodecInfo("_youtube_webm_144P", 278, MediaKind.VIDEO, "webm", height = 144, needNativeMux = true, sabrSupport = true, bitrateKbps = 200),
        // M4V_144P_VIDEO_394_MUX
        YouTubeCodecInfo("_youtube_hd_144p", 394, MediaKind.VIDEO, "mp4", height = 144, needNativeMux = true, bitrateKbps = 200),
        // M4V_144P_VIDEO_ONLY
        YouTubeCodecInfo("160", 160, MediaKind.VIDEO, "mp4", height = 144, needNativeMux = true, sabrSupport = true, bitrateKbps = 200),
        // M4V_144P_VIDEO_278
        YouTubeCodecInfo("278", 278, MediaKind.VIDEO, "webm", height = 144, needNativeMux = true, sabrSupport = true, bitrateKbps = 200),
        // M4V_144P_VIDEO_394
        YouTubeCodecInfo("394", 394, MediaKind.VIDEO, "mp4", height = 144, needNativeMux = true, bitrateKbps = 200),
        // GP3_180P
        YouTubeCodecInfo("1800", 1800, MediaKind.VIDEO, "mp4", height = 180, bitrateKbps = 250),
        // GP3_240P
        YouTubeCodecInfo("36", 36, MediaKind.VIDEO, "mp4", height = 240, bitrateKbps = 300),
        // MP4_240P_MUX
        YouTubeCodecInfo("_youtube_hd_240p", 133, MediaKind.VIDEO, "mp4", height = 240, needNativeMux = true, sabrSupport = true, bitrateKbps = 300),
        // M4V_240P_VIDEO_242_MUX
        YouTubeCodecInfo("_youtube_webm_240P", 242, MediaKind.VIDEO, "webm", height = 240, needNativeMux = true, sabrSupport = true, bitrateKbps = 300),
        // M4V_240P_VIDEO_395_MUX
        YouTubeCodecInfo("_youtube_hd_240p", 395, MediaKind.VIDEO, "mp4", height = 240, needNativeMux = true, bitrateKbps = 300),
        // M4V_240P_VIDEO_ONLY
        YouTubeCodecInfo("133", 133, MediaKind.VIDEO, "mp4", height = 240, needNativeMux = true, sabrSupport = true, bitrateKbps = 300),
        // M4V_240P_VIDEO_242
        YouTubeCodecInfo("242", 242, MediaKind.VIDEO, "webm", height = 240, needNativeMux = true, sabrSupport = true, bitrateKbps = 300),
        // M4V_240P_VIDEO_395
        YouTubeCodecInfo("395", 395, MediaKind.VIDEO, "mp4", height = 240, needNativeMux = true, bitrateKbps = 300),
        // MP4_360P
        YouTubeCodecInfo("18", 18, MediaKind.VIDEO, "mp4", height = 360, bitrateKbps = 750),
        // MP4_360P_MUX
        YouTubeCodecInfo("_youtube_hd_360p", 134, MediaKind.VIDEO, "mp4", height = 360, bitrateKbps = 750, needNativeMux = true, sabrSupport = true),
        // M4V_360P_VIDEO_243_MUX
        YouTubeCodecInfo("_youtube_webm_360P", 243, MediaKind.VIDEO, "webm", height = 360, bitrateKbps = 750, needNativeMux = true, sabrSupport = true),
        // M4V_360P_VIDEO_ONLY
        YouTubeCodecInfo("134", 134, MediaKind.VIDEO, "mp4", height = 360, bitrateKbps = 750, needNativeMux = true, sabrSupport = true),
        // M4V_360P_VIDEO_243
        YouTubeCodecInfo("243", 243, MediaKind.VIDEO, "webm", height = 360, bitrateKbps = 750, needNativeMux = true, sabrSupport = true),
        // M4V_360P_VIDEO_396
        YouTubeCodecInfo("396", 396, MediaKind.VIDEO, "mp4", height = 360, bitrateKbps = 750, needNativeMux = true),
        // MP4_480P
        YouTubeCodecInfo("43", 43, MediaKind.VIDEO, "mp4", height = 480, bitrateKbps = 1000),
        // MP4_480P_MUX
        YouTubeCodecInfo("_youtube_hd_480p", 135, MediaKind.VIDEO, "mp4", height = 480, bitrateKbps = 1000, needNativeMux = true, sabrSupport = true),
        // MP4_480P_MUX_212
        YouTubeCodecInfo("_youtube_hd_480p", 212, MediaKind.VIDEO, "mp4", height = 480, bitrateKbps = 1000, needNativeMux = true),
        // M4V_480P_VIDEO_ONLY_244_MUX
        YouTubeCodecInfo("_youtube_webm_480P", 244, MediaKind.VIDEO, "webm", height = 480, bitrateKbps = 1000, needNativeMux = true, sabrSupport = true),
        // M4V_480P_VIDEO_ONLY_397_MUX
        YouTubeCodecInfo("_youtube_hd_480p", 397, MediaKind.VIDEO, "mp4", height = 480, bitrateKbps = 1000, needNativeMux = true),
        // M4V_480P_VIDEO_ONLY
        YouTubeCodecInfo("135", 135, MediaKind.VIDEO, "mp4", height = 480, bitrateKbps = 1000, needNativeMux = true, sabrSupport = true),
        // M4V_480P_VIDEO_ONLY_212
        YouTubeCodecInfo("212", 212, MediaKind.VIDEO, "mp4", height = 480, bitrateKbps = 1000, needNativeMux = true),
        // M4V_480P_VIDEO_ONLY_244
        YouTubeCodecInfo("244", 244, MediaKind.VIDEO, "webm", height = 480, bitrateKbps = 1000, needNativeMux = true, sabrSupport = true),
        // M4V_480P_VIDEO_ONLY_397
        YouTubeCodecInfo("397", 397, MediaKind.VIDEO, "mp4", height = 480, bitrateKbps = 1000, needNativeMux = true),
        // MP4_720P
        YouTubeCodecInfo("22", 22, MediaKind.VIDEO, "mp4", height = 720, bitrateKbps = 2500),
        // MP4_720P_MUX
        YouTubeCodecInfo("_youtube_hd_720p", 136, MediaKind.VIDEO, "mp4", height = 720, bitrateKbps = 2500, needNativeMux = true, sabrSupport = true),
        // MP4_720P_HD_MUX
        YouTubeCodecInfo("_youtube_webm_720P", 247, MediaKind.VIDEO, "webm", height = 720, bitrateKbps = 3500, needNativeMux = true, sabrSupport = true),
        // M4V_720P_VIDEO_ONLY_398_MUX
        YouTubeCodecInfo("_youtube_hd_720p", 398, MediaKind.VIDEO, "mp4", height = 720, bitrateKbps = 3500, needNativeMux = true),
        // M4V_720P_VIDEO_ONLY
        YouTubeCodecInfo("136", 136, MediaKind.VIDEO, "mp4", height = 720, bitrateKbps = 2500, needNativeMux = true, sabrSupport = true),
        // MP4_720P_HD
        YouTubeCodecInfo("247", 247, MediaKind.VIDEO, "webm", height = 720, bitrateKbps = 3500, needNativeMux = true, sabrSupport = true),
        // MP4_720P_HD_MP4
        YouTubeCodecInfo("398", 398, MediaKind.VIDEO, "mp4", height = 720, bitrateKbps = 3500, needNativeMux = true),
        // MP4_720P_60FPS
        YouTubeCodecInfo("_youtube_hd_720p60fps", 298, MediaKind.VIDEO, "mp4", height = 720, fps = 60, bitrateKbps = 3500, needNativeMux = true, sabrSupport = true),
        // M4V_720P_60FPS_VIDEO_ONLY
        YouTubeCodecInfo("298", 298, MediaKind.VIDEO, "m4v", height = 720, fps = 60, bitrateKbps = 3500, needNativeMux = true, sabrSupport = true),
        // WEBM_720P_60FPS_MUX
        YouTubeCodecInfo("_youtube_webm_720p60fps", 302, MediaKind.VIDEO, "webm", height = 720, fps = 60, bitrateKbps = 3500, needNativeMux = true, sabrSupport = true),
        // WEBM_720P_60FPS_VIDEO_ONLY
        YouTubeCodecInfo("302", 302, MediaKind.VIDEO, "webm", height = 720, fps = 60, bitrateKbps = 3500, needNativeMux = true, sabrSupport = true),
        // MP4_1080P
        YouTubeCodecInfo("_youtube_hd_1080p", 137, MediaKind.VIDEO, "mp4", height = 1080, bitrateKbps = 4000, needNativeMux = true, sabrSupport = true),
        // MP4_1080P_MUXED
        YouTubeCodecInfo("37", 37, MediaKind.VIDEO, "mp4", height = 1080, bitrateKbps = 4000),
        // M4V_1080P_VIDEO_ONLY
        YouTubeCodecInfo("137", 137, MediaKind.VIDEO, "m4v", height = 1080, bitrateKbps = 4000, needNativeMux = true, sabrSupport = true),
        // MP4_1080P_MUX
        YouTubeCodecInfo("_youtube_webm_1080p", 248, MediaKind.VIDEO, "webm", height = 1080, bitrateKbps = 4000, needNativeMux = true, sabrSupport = true),
        // WEBM_1080P_VIDEO_ONLY
        YouTubeCodecInfo("248", 248, MediaKind.VIDEO, "webm", height = 1080, bitrateKbps = 4000, needNativeMux = true, sabrSupport = true),
        // MP4_1080P_VIDEO_399_MUX
        YouTubeCodecInfo("_youtube_hd_1080p", 399, MediaKind.VIDEO, "mp4", height = 1080, bitrateKbps = 4000, needNativeMux = true, sabrSupport = true),
        // MP4_1080P_VIDEO_399
        YouTubeCodecInfo("399", 399, MediaKind.VIDEO, "mp4", height = 1080, bitrateKbps = 4000, needNativeMux = true, sabrSupport = true),
        // MP4_1080P_60FPS
        YouTubeCodecInfo("_youtube_hd_1080p60fps", 299, MediaKind.VIDEO, "mp4", height = 1080, fps = 60, bitrateKbps = 7500, needNativeMux = true, sabrSupport = true),
        // M4V_1080P_60FPS_VIDEO_ONLY
        YouTubeCodecInfo("299", 299, MediaKind.VIDEO, "m4v", height = 1080, fps = 60, bitrateKbps = 7500, needNativeMux = true, sabrSupport = true),
        // MP4_1080P_60FPS_MUX
        YouTubeCodecInfo("_youtube_webm_1080p60fps", 303, MediaKind.VIDEO, "webm", height = 1080, fps = 60, bitrateKbps = 7500, needNativeMux = true, sabrSupport = true),
        // WEBM_1080P_60FPS_VIDEO_ONLY
        YouTubeCodecInfo("303", 303, MediaKind.VIDEO, "webm", height = 1080, fps = 60, bitrateKbps = 7500, needNativeMux = true, sabrSupport = true),
        // MP4_2K
        YouTubeCodecInfo("_youtube_hd_2k", 264, MediaKind.VIDEO, "mp4", height = 1440, bitrateKbps = 10000, needNativeMux = true),
        // M4V_2K_VIDEO_ONLY
        YouTubeCodecInfo("264", 264, MediaKind.VIDEO, "m4v", height = 1440, bitrateKbps = 10000, needNativeMux = true),
        // MP4_2K_MUX
        YouTubeCodecInfo("_youtube_webm_2k", 271, MediaKind.VIDEO, "webm", height = 1440, bitrateKbps = 10000, needNativeMux = true),
        // WEBM_2K_VIDEO_ONLY
        YouTubeCodecInfo("271", 271, MediaKind.VIDEO, "webm", height = 1440, bitrateKbps = 10000, needNativeMux = true),
        // MP4_2K_60FPS_MUX
        YouTubeCodecInfo("_youtube_webm_2k60fps", 308, MediaKind.VIDEO, "webm", height = 1440, fps = 60, bitrateKbps = 18000, needNativeMux = true, sabrSupport = true),
        // WEBM_2K_60FPS_VIDEO_ONLY
        YouTubeCodecInfo("308", 308, MediaKind.VIDEO, "webm", height = 1440, fps = 60, bitrateKbps = 18000, needNativeMux = true, sabrSupport = true),
        // MP4_4K
        YouTubeCodecInfo("266", 266, MediaKind.VIDEO, "mp4", height = 2160, bitrateKbps = 25000, needNativeMux = true),
        // M4V_4K_VIDEO_ONLY
        YouTubeCodecInfo("266", 266, MediaKind.VIDEO, "m4v", height = 2160, bitrateKbps = 25000, needNativeMux = true),
        // MP4_4K_MUX
        YouTubeCodecInfo("_youtube_webm_4k", 313, MediaKind.VIDEO, "webm", height = 2160, bitrateKbps = 25000, needNativeMux = true),
        // WEBM_4K_VIDEO_ONLY
        YouTubeCodecInfo("313", 313, MediaKind.VIDEO, "webm", height = 2160, bitrateKbps = 25000, needNativeMux = true),
        // MP4_4K_60FPS_MUX
        YouTubeCodecInfo("_youtube_webm_4k60fps", 315, MediaKind.VIDEO, "webm", height = 2160, fps = 60, bitrateKbps = 46000, needNativeMux = true, sabrSupport = true),
        // WEBM_4K_60FPS_VIDEO_ONLY
        YouTubeCodecInfo("315", 315, MediaKind.VIDEO, "webm", height = 2160, fps = 60, bitrateKbps = 46000, needNativeMux = true, sabrSupport = true),
        // MP4_8K
        YouTubeCodecInfo("_youtube_hd_8K", 571, MediaKind.VIDEO, "mp4", height = 2880, bitrateKbps = 50000, needNativeMux = true, sabrSupport = true),
        // MP4_8K_VIDEO_ONLY
        YouTubeCodecInfo("571", 571, MediaKind.VIDEO, "mp4", height = 2880, bitrateKbps = 50000, needNativeMux = true, sabrSupport = true),
        // MP4_8K_60FPS
        YouTubeCodecInfo("_youtube_hd_8K", 702, MediaKind.VIDEO, "mp4", height = 2880, fps = 60, bitrateKbps = 50000, needNativeMux = true),
        // MP4_8K_60FPS_VIDEO_ONLY
        YouTubeCodecInfo("702", 702, MediaKind.VIDEO, "mp4", height = 2880, fps = 60, bitrateKbps = 50000, needNativeMux = true),
        // MP4_8K_VIDEO_MUX
        YouTubeCodecInfo("_youtube_webm_8k", 272, MediaKind.VIDEO, "webm", height = 2880, bitrateKbps = 50000, needNativeMux = true),
        // WEBM_8K_VIDEO_ONLY
        YouTubeCodecInfo("272", 272, MediaKind.VIDEO, "webm", height = 2880, bitrateKbps = 50000, needNativeMux = true),
        // MP4_360P_VIMEO
        YouTubeCodecInfo("360P - MP4", 8001, MediaKind.VIDEO, "mp4", height = 360, bitrateKbps = 750),
        // MP4_540P_VIMEO
        YouTubeCodecInfo("540P - MP4", 8002, MediaKind.VIDEO, "mp4", height = 540, bitrateKbps = 1500),
        // MP4_720P_VIMEO
        YouTubeCodecInfo("720P - MP4", 8003, MediaKind.VIDEO, "mp4", height = 720, bitrateKbps = 2500),
        // MP4_1080P_VIMEO
        YouTubeCodecInfo("1080P - MP4", 8004, MediaKind.VIDEO, "mp4", height = 1080, bitrateKbps = 4000),
        // MP4_480P_INS
        YouTubeCodecInfo("480P - MP4", 9043, MediaKind.VIDEO, "mp4", height = 480, bitrateKbps = 600),
        // MP4_540P_MUSICALLY
        YouTubeCodecInfo("540P - MP4", 10002, MediaKind.VIDEO, "mp4", height = 540, bitrateKbps = 600),
        // MP4_400P_FACEBOOK
        YouTubeCodecInfo("MP4", 20001, MediaKind.VIDEO, "mp4", bitrateKbps = 750),
        // MP3_128K_MOBIUSPACE
        YouTubeCodecInfo("30001", 30001, MediaKind.AUDIO, "mp3", bitrateKbps = 128),
        // MP4_576P_MOBIUSPACE
        YouTubeCodecInfo("30002", 30002, MediaKind.VIDEO, "mp4", height = 576, bitrateKbps = 450),
        // HLS_144P_30FPS
        YouTubeCodecInfo("91", 91, MediaKind.VIDEO, "mp4", height = 144, fps = 30, bitrateKbps = 200),
        // HLS_240P_30FPS
        YouTubeCodecInfo("92", 92, MediaKind.VIDEO, "mp4", height = 240, fps = 30, bitrateKbps = 300),
        // HLS_360P_30FPS
        YouTubeCodecInfo("93", 93, MediaKind.VIDEO, "mp4", height = 360, fps = 30, bitrateKbps = 750),
        // HLS_480P_30FPS
        YouTubeCodecInfo("94", 94, MediaKind.VIDEO, "mp4", height = 480, fps = 30, bitrateKbps = 1000),
        // HLS_720P_30FPS
        YouTubeCodecInfo("95", 95, MediaKind.VIDEO, "mp4", height = 720, fps = 30, bitrateKbps = 2500),
        // HLS_720P_60FPS
        YouTubeCodecInfo("300", 300, MediaKind.VIDEO, "mp4", height = 720, fps = 60, bitrateKbps = 2500),
        // HLS_1080P_30FPS
        YouTubeCodecInfo("96", 96, MediaKind.VIDEO, "mp4", height = 1080, fps = 30, bitrateKbps = 4000),
        // HLS_1080P_60FPS
        YouTubeCodecInfo("301", 301, MediaKind.VIDEO, "mp4", height = 1080, fps = 60, bitrateKbps = 4000),
        // MP3_MOCK_128K_WITH_MP4
        YouTubeCodecInfo("40001", 40001, MediaKind.AUDIO, "mp3", bitrateKbps = 128),
        // M4A_MOCK_WITH_MP4
        YouTubeCodecInfo("40002", 40002, MediaKind.AUDIO, "m4a", bitrateKbps = 128),
    )

    // First match wins, like the source `queryCodec` scan over values().
    private val byTag: Map<String, YouTubeCodecInfo> = buildMap {
        for (entry in this@YouTubeCodecTable.entries) {
            if (!containsKey(entry.tag)) put(entry.tag, entry)
        }
    }

    /** First entry whose tag equals [tag] (the source `queryCodec`), or null. */
    fun forTag(tag: String): YouTubeCodecInfo? = byTag[tag]

    /**
     * Entry for an itag, or null when the itag is unknown (the original
     * drops formats with unknown itags, EXTRACTOR-RE.md §2.3). When
     * several entries share an itag, the origin entry — the one whose
     * tag is the decimal itag, i.e. the source entry with no mockTag —
     * wins; otherwise the first entry in table order wins.
     */
    fun forItag(itag: Int): YouTubeCodecInfo? =
        entries.firstOrNull { it.itag == itag && it.tag == itag.toString() }
            ?: entries.firstOrNull { it.itag == itag }

    fun isKnown(itag: Int): Boolean = entries.any { it.itag == itag }
}
