package com.snaptube.desktop

import com.snaptube.desktop.extractor.AudioTrackLogic
import com.snaptube.desktop.extractor.OriginalTrackGraft
import com.snaptube.desktop.extractor.YouTubeClientConfig
import com.snaptube.desktop.extractor.YouTubeCodecTable
import com.snaptube.desktop.extractor.sabr.SabrFormatStrategy
import com.snaptube.desktop.extractor.sabr.SabrPairedAudio
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Wave K4e tests: the codec table's sabrSupport extraction, the
 * g3d.g truncated predicate, m9d.J track-type parsing, the oi9.d
 * paired-audio port, and the z()/g0() original-track graft with fake
 * re-extract lambdas. All network-free, fixture/fake-proven only.
 */
class OriginalTrackAndPairingTests {

    private fun format(
        id: String,
        group: MediaKind,
        container: String = "mp4",
        abrKbps: Int = 0,
        estimatedBytes: Long = 0,
        downloadUrl: String? = null,
        mimeType: String = "",
        codecStandard: String = "",
        sabrLastModified: String = "",
        sabrXtags: String = "",
        audioTrackMember: Boolean = false,
        audioIsDefault: Boolean = false,
        audioIsOriginal: Boolean = false,
    ): FormatOption = FormatOption(
        formatId = id,
        title = id,
        group = group,
        container = container,
        abrKbps = abrKbps,
        estimatedBytes = estimatedBytes,
        downloadUrl = downloadUrl,
        playUrl = downloadUrl,
        mimeType = mimeType,
        codecStandard = codecStandard.ifBlank { id },
        sabrLastModified = sabrLastModified,
        sabrXtags = sabrXtags,
        audioTrackMember = audioTrackMember,
        audioIsDefault = audioIsDefault,
        audioIsOriginal = audioIsOriginal,
    )

    // -- Task 1: codec sabrSupport -------------------------------------

    @Test
    fun codecTableSabrSupportExtraction() {
        assertEquals(112, YouTubeCodecTable.entries.size)
        // Mechanically extracted from YoutubeCodec.java (see
        // docs/K4E-NOTES.md): 48 of the 112 entries carry the flag.
        assertEquals(48, YouTubeCodecTable.entries.count { it.sabrSupport })
        // Known-true spot checks (11-arg constructor, literal true).
        assertTrue(YouTubeCodecTable.forItag(140)!!.sabrSupport) // M4A_128K
        assertTrue(YouTubeCodecTable.forItag(249)!!.sabrSupport) // OPUS_50K
        assertTrue(YouTubeCodecTable.forItag(137)!!.sabrSupport) // M4V_1080P_VIDEO_ONLY
        assertTrue(YouTubeCodecTable.forTag("_youtube_hd_8K")!!.sabrSupport) // MP4_8K
        // Known-false spot checks (10-arg constructor -> false).
        assertFalse(YouTubeCodecTable.forItag(18)!!.sabrSupport) // MP4_360P
        assertFalse(YouTubeCodecTable.forItag(139)!!.sabrSupport) // M4A_48K
        assertFalse(YouTubeCodecTable.forItag(141)!!.sabrSupport) // M4A_256K
        assertFalse(YouTubeCodecTable.forItag(264)!!.sabrSupport) // M4V_2K_VIDEO_ONLY
        assertFalse(YouTubeCodecTable.forTag("394")!!.sabrSupport) // M4V_144P_VIDEO_394
        // Tag-exact resolution used by the strategy: the parser's
        // codecStandard for itag 140 is "140" (the origin entry).
        assertTrue(SabrFormatStrategy.isSabrEligible(format("140", MediaKind.AUDIO)))
        assertFalse(SabrFormatStrategy.isSabrEligible(format("141", MediaKind.AUDIO)))
        assertFalse(SabrFormatStrategy.isSabrEligible(format("99999", MediaKind.AUDIO, codecStandard = "99999")))
    }

    // -- Task 2: truncated predicate -----------------------------------
    // bitrate 128 kbps = 128000; duration 100 s ->
    // threshold = (128000 / 8 * 100) * 0.1 = 160000 bytes.

    private fun truncatedCandidate(
        bytes: Long,
        url: String? = "https://example.test/v?dur=100",
        abrKbps: Int = 128,
    ): FormatOption = format(
        "140", MediaKind.AUDIO, container = "m4a",
        abrKbps = abrKbps, estimatedBytes = bytes, downloadUrl = url,
    )

    @Test
    fun truncatedBelowAtAndAboveTheTenPercentLine() {
        assertTrue(SabrFormatStrategy.isTruncatedFormat(truncatedCandidate(159_999)))
        assertFalse(SabrFormatStrategy.isTruncatedFormat(truncatedCandidate(160_000))) // at the line: strict <
        assertFalse(SabrFormatStrategy.isTruncatedFormat(truncatedCandidate(160_001)))
        assertTrue(SabrFormatStrategy.isTruncatedFormat(truncatedCandidate(1_000)))
    }

    @Test
    fun truncatedFlagDisabledAndZeroInputs() {
        assertFalse(
            SabrFormatStrategy.isTruncatedFormat(
                truncatedCandidate(1_000), truncatedFilterEnabled = false
            )
        )
        // Zero bitrate / zero duration / no URL: never truncated.
        assertFalse(SabrFormatStrategy.isTruncatedFormat(truncatedCandidate(1_000, abrKbps = 0)))
        assertFalse(
            SabrFormatStrategy.isTruncatedFormat(
                truncatedCandidate(1_000, url = "https://example.test/v")
            )
        )
        assertFalse(SabrFormatStrategy.isTruncatedFormat(truncatedCandidate(1_000, url = null)))
        assertFalse(SabrFormatStrategy.isTruncatedFormat(truncatedCandidate(1_000, url = "")))
    }

    @Test
    fun truncatedClenPrecedenceFieldFirstThenUrlParam() {
        // Field (estimatedBytes) wins over the URL param, per g3d.g:
        // field 200000 is above the line even though clen=1 is below.
        assertFalse(
            SabrFormatStrategy.isTruncatedFormat(
                truncatedCandidate(200_000, url = "https://example.test/v?dur=100&clen=1")
            )
        )
        // Field <= 0 -> the URL "clen" param is used.
        assertTrue(
            SabrFormatStrategy.isTruncatedFormat(
                truncatedCandidate(0, url = "https://example.test/v?dur=100&clen=1000")
            )
        )
    }

    @Test
    fun truncatedDropRunsBeforeShouldRemove() {
        // FORCE_SABR would KEEP a SABR-eligible format (shouldRemove
        // false), but a truncated one is dropped first (c(wj6, true)).
        val truncated = truncatedCandidate(1_000)
        assertFalse(SabrFormatStrategy.FORCE_SABR.shouldRemove(truncated))
        assertTrue(SabrFormatStrategy.FORCE_SABR.shouldDrop(truncated))
        assertFalse(
            SabrFormatStrategy.FORCE_SABR.shouldDrop(truncated, truncatedFilterEnabled = false)
        )
    }

    // -- Task 4a: m9d.J parsing -----------------------------------------

    @Test
    fun trackTypeFromUrlParsing() {
        assertEquals(
            "original" to "en",
            AudioTrackLogic.trackTypeFromUrl("https://example.test/v?xtags=acont=original:lang=en&x=1"),
        )
        assertEquals(
            "dubbed" to null,
            AudioTrackLogic.trackTypeFromUrl("https://example.test/v?xtags=acont=dubbed"),
        )
        assertEquals(
            null to "hi",
            AudioTrackLogic.trackTypeFromUrl("https://example.test/v?xtags=lang=hi"),
        )
        // Missing xtags / empty xtags / malformed entries -> null.
        assertNull(AudioTrackLogic.trackTypeFromUrl("https://example.test/v?x=1"))
        assertNull(AudioTrackLogic.trackTypeFromUrl("https://example.test/v?xtags="))
        assertNull(AudioTrackLogic.trackTypeFromUrl("https://example.test/v?xtags=foo:bar"))
        assertNull(AudioTrackLogic.trackTypeFromUrl("https://example.test/v?xtags=acont=:lang="))
        assertNull(AudioTrackLogic.trackTypeFromUrl(null))
        assertNull(AudioTrackLogic.trackTypeFromUrl(""))
        // URL-encoded xtags value decodes before splitting.
        assertEquals(
            "original" to "en",
            AudioTrackLogic.trackTypeFromUrl("https://example.test/v?xtags=acont%3Doriginal%3Alang%3Den"),
        )
        assertTrue(AudioTrackLogic.isOriginalTrackType("original"))
        assertFalse(AudioTrackLogic.isOriginalTrackType("dubbed"))
        assertFalse(AudioTrackLogic.isOriginalTrackType(null))
        assertEquals(
            "original",
            AudioTrackLogic.trackTypeOf("https://example.test/v?xtags=acont=original:lang=en"),
        )
    }

    // -- Task 3: oi9.d paired audio --------------------------------------

    private val videoMp4 = format(
        "137", MediaKind.VIDEO, container = "mp4", mimeType = "video/mp4",
        sabrLastModified = "v1",
    )
    private val videoWebm = format(
        "248", MediaKind.VIDEO, container = "webm", mimeType = "video/webm",
        sabrLastModified = "v1",
    )

    @Test
    fun pairedAudioExcludesNonSabrAudio() {
        val m4a256 = format( // itag 141: sabrSupport false in the table
            "141", MediaKind.AUDIO, container = "m4a", abrKbps = 256,
            mimeType = "audio/mp4", sabrLastModified = "a1",
        )
        val m4a128 = format( // itag 140: sabrSupport true
            "140", MediaKind.AUDIO, container = "m4a", abrKbps = 128,
            mimeType = "audio/mp4", sabrLastModified = "a2",
        )
        assertEquals(
            "140",
            SabrPairedAudio.pickPairedAudio(videoMp4, listOf(videoMp4, m4a256, m4a128))?.formatId,
        )
        assertNull(SabrPairedAudio.pickPairedAudio(videoMp4, listOf(videoMp4, m4a256)))
    }

    @Test
    fun pairedAudioPrefersOriginalTrackSubset() {
        val plain = format(
            "251", MediaKind.AUDIO, container = "webm", abrKbps = 160,
            mimeType = "audio/webm", sabrLastModified = "a1",
        )
        val original = format(
            "249", MediaKind.AUDIO, container = "webm", abrKbps = 50,
            mimeType = "audio/webm", sabrLastModified = "a2", sabrXtags = "x1",
            audioTrackMember = true, audioIsOriginal = true,
        )
        // g3d.l narrows to the original subset before bitrate is
        // considered, so the 50k original beats the 160k plain track.
        assertEquals(
            "249",
            SabrPairedAudio.pickPairedAudio(videoWebm, listOf(videoWebm, plain, original))?.formatId,
        )
        // g3d.l itself: original subset, else default subset, else empty.
        val defaulted = format(
            "250", MediaKind.AUDIO, container = "webm", abrKbps = 70,
            mimeType = "audio/webm", sabrLastModified = "a3",
            audioTrackMember = true, audioIsDefault = true,
        )
        assertEquals(listOf(original), AudioTrackLogic.preferredAudioSubset(listOf(plain, original)))
        assertEquals(listOf(defaulted), AudioTrackLogic.preferredAudioSubset(listOf(plain, defaulted)))
        assertEquals(emptyList(), AudioTrackLogic.preferredAudioSubset(listOf(plain)))
    }

    @Test
    fun pairedAudioContainerMatchAndMismatch() {
        val webmAudio = format(
            "251", MediaKind.AUDIO, container = "webm", abrKbps = 160,
            mimeType = "audio/webm", sabrLastModified = "a1",
        )
        // mp4 video + only webm audio -> no pair.
        assertNull(SabrPairedAudio.pickPairedAudio(videoMp4, listOf(videoMp4, webmAudio)))
        // webm video + webm audio -> pair; mime falls back to the
        // codec container when mimeType is blank.
        val noMime = webmAudio.copy(mimeType = "")
        assertEquals(
            "251",
            SabrPairedAudio.pickPairedAudio(videoWebm, listOf(videoWebm, noMime))?.formatId,
        )
    }

    @Test
    fun pairedAudioKeepBRejections() {
        val noLastModified = format(
            "140", MediaKind.AUDIO, container = "m4a", abrKbps = 128,
            mimeType = "audio/mp4", sabrLastModified = "",
        )
        assertNull(SabrPairedAudio.pickPairedAudio(videoMp4, listOf(videoMp4, noLastModified)))
        val memberNoXtags = format(
            "140", MediaKind.AUDIO, container = "m4a", abrKbps = 128,
            mimeType = "audio/mp4", sabrLastModified = "a1",
            audioTrackMember = true, sabrXtags = "",
        )
        assertNull(SabrPairedAudio.pickPairedAudio(videoMp4, listOf(videoMp4, memberNoXtags)))
        val memberWithXtags = memberNoXtags.copy(sabrXtags = "x1")
        assertEquals(
            "140",
            SabrPairedAudio.pickPairedAudio(videoMp4, listOf(videoMp4, memberWithXtags))?.formatId,
        )
    }

    @Test
    fun pairedAudioPicksMaxBitrateAndAudioSelectedIsNull() {
        val a50 = format(
            "249", MediaKind.AUDIO, container = "webm", abrKbps = 50,
            mimeType = "audio/webm", sabrLastModified = "a1",
        )
        val a70 = format(
            "250", MediaKind.AUDIO, container = "webm", abrKbps = 70,
            mimeType = "audio/webm", sabrLastModified = "a2",
        )
        val a160 = format(
            "251", MediaKind.AUDIO, container = "webm", abrKbps = 160,
            mimeType = "audio/webm", sabrLastModified = "a3",
        )
        assertEquals(
            "251",
            SabrPairedAudio.pickPairedAudio(videoWebm, listOf(videoWebm, a50, a160, a70))?.formatId,
        )
        // oi9.d: null when the selected format is audio, or list empty.
        assertNull(SabrPairedAudio.pickPairedAudio(a160, listOf(a50, a160)))
        assertNull(SabrPairedAudio.pickPairedAudio(videoWebm, emptyList()))
    }

    // -- Task 4b: z() graft with fake re-extract --------------------------

    private fun infoWith(
        extractorType: String,
        formats: List<FormatOption>,
    ): ExtractedMediaInfo = ExtractedMediaInfo(
        url = "https://www.youtube.com/watch?v=dQw4w9WgXcQ",
        title = "T",
        extractorType = extractorType,
        allFormats = formats,
    )

    private val graftVideo = format("137", MediaKind.VIDEO, container = "mp4")
    private val dubbedAudio = format(
        "140", MediaKind.AUDIO, container = "m4a",
        downloadUrl = "https://example.test/a140?xtags=acont=dubbed:lang=hi",
    )
    private val originalAudio = format(
        "140", MediaKind.AUDIO, container = "m4a",
        downloadUrl = "https://example.test/a140?xtags=acont=original:lang=hi",
    )
    private val multiClients = listOf(
        YouTubeClientConfig.MWEB, // supportMultiAudioTracks = false
        YouTubeClientConfig.WEB_EMBEDDED, // true
        YouTubeClientConfig.TV_API, // true
    )

    @Test
    fun graftSkipsWhenAlreadyOriginal() = runBlocking {
        var calls = 0
        val winner = infoWith("yt", listOf(graftVideo, originalAudio))
        val result = OriginalTrackGraft.apply(winner, multiClients) {
            calls++
            infoWith("src", listOf(graftVideo, originalAudio))
        }
        assertEquals(0, calls)
        assertEquals(winner, result)
        // No audio formats at all -> also unchanged, no calls.
        val noAudio = infoWith("yt", listOf(graftVideo))
        assertEquals(noAudio, OriginalTrackGraft.apply(noAudio, multiClients) { calls++; null })
        assertEquals(0, calls)
    }

    @Test
    fun graftReplacesAudioAndSuffixesExtractorType() = runBlocking {
        val called = ArrayList<YouTubeClientConfig>()
        val winner = infoWith("yt", listOf(graftVideo, dubbedAudio))
        val source = infoWith("src", listOf(graftVideo, originalAudio))
        val result = OriginalTrackGraft.apply(winner, multiClients) { client ->
            called.add(client)
            source
        }
        // The non-multi client is never re-extracted.
        assertEquals(listOf(YouTubeClientConfig.WEB_EMBEDDED), called)
        assertEquals("yt_original_track", result.extractorType)
        assertEquals(
            originalAudio.downloadUrl,
            result.allFormats.first { it.group == MediaKind.AUDIO }.downloadUrl,
        )
        // The video format is untouched.
        assertEquals(graftVideo, result.allFormats.first { it.group == MediaKind.VIDEO })
    }

    @Test
    fun graftStopsWhenSourceHasNoAudio() = runBlocking {
        val called = ArrayList<YouTubeClientConfig>()
        val winner = infoWith("yt", listOf(graftVideo, dubbedAudio))
        val noAudioSource = infoWith("src", listOf(graftVideo))
        val result = OriginalTrackGraft.apply(winner, multiClients) { client ->
            called.add(client)
            noAudioSource
        }
        // z() returns outright: the second multi client is NOT tried.
        assertEquals(listOf(YouTubeClientConfig.WEB_EMBEDDED), called)
        assertEquals(winner, result)
    }

    @Test
    fun graftFallsThroughWhenFirstClientFails() = runBlocking {
        val called = ArrayList<YouTubeClientConfig>()
        val winner = infoWith("yt", listOf(graftVideo, dubbedAudio))
        val source = infoWith("src", listOf(graftVideo, originalAudio))
        val result = OriginalTrackGraft.apply(winner, multiClients) { client ->
            called.add(client)
            if (client == YouTubeClientConfig.WEB_EMBEDDED) {
                throw RuntimeException("boom")
            }
            source
        }
        assertEquals(
            listOf(YouTubeClientConfig.WEB_EMBEDDED, YouTubeClientConfig.TV_API),
            called,
        )
        assertEquals("yt_original_track", result.extractorType)
        // A null (failure) result also falls through to the next client.
        val called2 = ArrayList<YouTubeClientConfig>()
        val result2 = OriginalTrackGraft.apply(winner, multiClients) { client ->
            called2.add(client)
            if (client == YouTubeClientConfig.WEB_EMBEDDED) null else source
        }
        assertEquals(2, called2.size)
        assertEquals("yt_original_track", result2.extractorType)
    }

    @Test
    fun graftOnlyReplacesMatchingOriginalTags() = runBlocking {
        // Source audio with a DIFFERENT tag, or a matching tag whose
        // URL is not original, must not be grafted - but z() still
        // suffixes the extractor type (g0 ran; it just replaced
        // nothing), exactly as the original does.
        val winner = infoWith("yt", listOf(graftVideo, dubbedAudio))
        val otherTagOriginal = format(
            "251", MediaKind.AUDIO, container = "webm",
            downloadUrl = "https://example.test/a251?xtags=acont=original:lang=hi",
        )
        val source = infoWith("src", listOf(graftVideo, otherTagOriginal, dubbedAudio))
        val result = OriginalTrackGraft.apply(winner, multiClients) { source }
        assertEquals("yt_original_track", result.extractorType)
        assertEquals(
            dubbedAudio.downloadUrl,
            result.allFormats.first { it.group == MediaKind.AUDIO }.downloadUrl,
        )
    }
}
