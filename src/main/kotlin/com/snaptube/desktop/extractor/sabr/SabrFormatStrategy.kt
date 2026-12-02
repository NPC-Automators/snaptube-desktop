package com.snaptube.desktop.extractor.sabr

import com.snaptube.desktop.extractor.ExtractError
import com.snaptube.desktop.extractor.ExtractionException
import com.snaptube.desktop.extractor.YouTubeClientConfig
import com.snaptube.desktop.extractor.YouTubeCodecTable
import com.snaptube.desktop.extractor.YouTubeExtractor
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption

/**
 * Wave K4c - SABR format strategy (port of
 * `com.snaptube.extractor.pluginlib.youtube.SabrFormatStrategy`,
 * EXTRACTOR-RE.md section 2.3 and the decompiled source).
 *
 * Where the strategy value comes from (decompiled evidence):
 * `SabrFormatStrategy.resolve(clientConfig, serverAbrStreamingUrl)`
 * delegates to the companion's `d()`:
 * - dispatch = `clientConfig.isDispatchSabrLink()` AND the
 *   serverAbrStreamingUrl is non-null/non-empty;
 * - force = `clientConfig.isForceSabrLinkType()`;
 * - resolve(dispatch, force): dispatch && force -> FORCE_SABR,
 *   dispatch && !force -> STABLE_FALLBACK_SABR, else DISABLED.
 *
 * `ClientConfig.isDispatchSabrLink()` is
 * `Companion.forceFlag || (isUseSabrLink && hostSabrSupport())`, and
 * `isForceSabrLinkType()` is the Companion force flag alone. The force
 * flag is a static boolean the HOST app sets (default false - nothing
 * in the filtered plugin sources sets it), and `hostSabrSupport()` is
 * `un4.v() && g75.d().g().f()` - host-side capability/config state.
 * Neither carrier exists in the desktop client table: the desktop
 * [YouTubeClientConfig] does carry the per-client `useSabrLink` field
 * (the `isUseSabrLink` constructor flag), so [resolve] takes the two
 * host values as parameters, both defaulting to the original's
 * defaults (false), which makes the desktop default strategy DISABLED
 * - the same value the original resolves to with an unset host flag
 * and no host SABR support. [YouTubeExtractor] exposes the two values
 * as constructor parameters.
 *
 * Desktop model mappings (interpretations, see docs/K4C-NOTES.md):
 * - The original operates on `uj6.i`, the single parsed-format list.
 *   The desktop equivalent is the parsed subset of
 *   [ExtractedMediaInfo.allFormats] - the entries whose formatId is a
 *   numeric itag. The synthetic quick/MP3 choices the desktop parser
 *   adds have no original counterpart in that list and pass through
 *   untouched.
 * - `wj6.i()` is `codec.isSabrSupport()` (recovered Wave K4e,
 *   EXTRACTOR-RE.md section 8.2); [isSabrEligible] is exactly that:
 *   the sabrSupport flag of the format's codec-table entry (see
 *   [codecEntryFor]).
 * - `hasDownloadUrl(wj6)` tests `wj6.c`, which holds the direct URL
 *   OR the cipher's extracted base URL. The desktop equivalent is
 *   [hasDownloadUrl]: a non-blank downloadUrl or a pending cipher.
 * - The truncated test (`g3d.g(wj6)`) is ported in Wave K4e as
 *   [com.snaptube.desktop.extractor.AudioTrackLogic.isTruncatedFormat]
 *   and wired into [shouldDrop] / [filterMediaItems] behind the
 *   `kj3.b()` remote-config flag (default true), carried as a
 *   parameter. Its field mappings are documented there.
 * - `wj6.e` (the format `type`, tested against
 *   "FORMAT_STREAM_TYPE_OTF") is not carried by the desktop model;
 *   that drop rule cannot fire on desktop.
 */
enum class SabrFormatStrategy {

    DISABLED {
        override fun shouldConvertToSabrLink(format: FormatOption): Boolean = false
        override fun shouldRemove(format: FormatOption): Boolean = !hasDownloadUrl(format)
    },

    FORCE_SABR {
        override fun shouldConvertToSabrLink(format: FormatOption): Boolean =
            isSabrEligible(format)

        override fun shouldRemove(format: FormatOption): Boolean = !isSabrEligible(format)
    },

    STABLE_FALLBACK_SABR {
        override fun shouldConvertToSabrLink(format: FormatOption): Boolean =
            isSabrEligible(format) && !hasDownloadUrl(format)

        override fun shouldRemove(format: FormatOption): Boolean {
            if (hasDownloadUrl(format)) return false
            return !isSabrEligible(format)
        }
    };

    abstract fun shouldConvertToSabrLink(format: FormatOption): Boolean

    abstract fun shouldRemove(format: FormatOption): Boolean

    /**
     * Port of `c(wj6, truncated)`: drop when the content length is
     * zero, or the format is truncated (`g3d.g`, computed here with
     * the `kj3.b()` flag carried as [truncatedFilterEnabled],
     * default true), or per [shouldRemove]. (The unsupported-type
     * branch has no desktop signal - see the class doc.) The
     * original's filterMediaItems computes `g3d.g` for every format
     * BEFORE calling `c(...)`; the composition here is identical.
     */
    fun shouldDrop(
        format: FormatOption,
        truncatedFilterEnabled: Boolean = true,
    ): Boolean {
        if (format.estimatedBytes == 0L) return true
        if (com.snaptube.desktop.extractor.AudioTrackLogic.isTruncatedFormat(
                format, truncatedFilterEnabled
            )
        ) return true
        return shouldRemove(format)
    }

    /**
     * Port of `filterMediaItems(mediaItems, allowOnly360pResult)`:
     * drop the parsed formats [shouldDrop] rejects, returning the
     * filtered info and the dropped formats' tags (the original
     * returns the dropped truncated formats' tags; the desktop returns
     * all dropped tags - the return value is diagnostic only in both).
     *
     * @throws ExtractionException code 6 (ERR_PARSE) with the
     *   original's messages when no parsed format survives
     *   ("No valid media items") or, unless [allowOnly360pResult],
     *   when the sole survivor is the 360p progressive format
     *   ("Only 360P item").
     */
    fun filterMediaItems(
        info: ExtractedMediaInfo,
        allowOnly360pResult: Boolean = false,
        truncatedFilterEnabled: Boolean = true,
    ): Pair<ExtractedMediaInfo, List<String>> {
        val parsed = info.allFormats.filter { isParsedFormat(it) }
        if (parsed.isEmpty()) {
            // The original throws on a null/empty input list; the
            // desktop sweep already guarantees a non-empty format map
            // before this stage, so a list with no parsed formats is
            // passed through untouched instead.
            return info to emptyList()
        }
        val droppedTags = ArrayList<String>()
        val kept = ArrayList<FormatOption>()
        for (format in info.allFormats) {
            if (isParsedFormat(format) && shouldDrop(format, truncatedFilterEnabled)) {
                droppedTags.add(format.codecStandard.ifBlank { format.formatId })
            } else {
                kept.add(format)
            }
        }
        val keptParsed = kept.filter { isParsedFormat(it) }
        if (keptParsed.isEmpty()) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_PARSE,
                "No valid media items",
                null,
            )
        }
        if (!allowOnly360pResult && isOnly360pResult(keptParsed)) {
            throw ExtractionException(
                ExtractError.OTHER,
                ExtractionException.ERR_PARSE,
                "Only 360P item",
                null,
            )
        }
        return info.copy(allFormats = kept) to droppedTags
    }

    /**
     * Port of `tryConvert(uj6)`: when the media info carries a
     * serverAbrStreamingUrl, rewrite every convertible format's
     * download/play URL to its SABR URL (see [buildSabrUrlFor]). The
     * direct play/audio URLs are re-pointed when they named a
     * converted format's old URL. (The original also marks the result
     * `YtbLinkType.SABR`; the desktop model has no link-type field -
     * [SabrUrl.isSabrUrl] on the URL is the dispatch signal, mirroring
     * how the original's player dispatches on the descriptor.)
     */
    fun tryConvert(info: ExtractedMediaInfo): ExtractedMediaInfo {
        val serverAbrUrl = info.serverAbrStreamingUrl
        if (serverAbrUrl.isEmpty()) return info
        val parsed = info.allFormats.filter { isParsedFormat(it) }
        val converted = HashMap<FormatOption, FormatOption>()
        val urlRewrites = HashMap<String, String>()
        for (format in info.allFormats) {
            if (!isParsedFormat(format) || !shouldConvertToSabrLink(format)) continue
            val sabrUrl = buildSabrUrlFor(info, format, parsed)
            converted[format] = format.copy(downloadUrl = sabrUrl, playUrl = sabrUrl)
            format.downloadUrl?.let { old -> urlRewrites[old] = sabrUrl }
        }
        if (converted.isEmpty()) return info
        return info.copy(
            allFormats = info.allFormats.map { converted[it] ?: it },
            quickVideoFormats = info.quickVideoFormats.map { converted[it] ?: it },
            quickMusicFormats = info.quickMusicFormats.map { converted[it] ?: it },
            directPlayUrl = info.directPlayUrl?.let { urlRewrites[it] ?: it },
            directAudioUrl = info.directAudioUrl?.let { urlRewrites[it] ?: it },
        )
    }

    /**
     * Port of `b(uj6, wj6, serverAbrStreamingUrl, items)`: build one
     * format's SABR URL. The descriptor's ten fields, in the original's
     * constructor order: the selected format's itag (the original
     * passes `wj6.g()`, the format tag - for origin formats the tag IS
     * the decimal itag, and `esb.d()` parses the field back as an int
     * itag, so the desktop passes formatId), its lastModified, the
     * media info's ustreamer config (playConfig), its videoId, the
     * format's averageBitrate / contentLength / xtags, and the paired
     * audio format's itag / lastModified / xtags triple.
     *
     * The paired audio is chosen by `oi9.d(mediaItem, items)` in the
     * original, ported in Wave K4e as [SabrPairedAudio] (the K4c
     * approximation reused [VideoAudioMuxPairing]; that reuse is
     * gone - VideoAudioMuxPairing remains only the section 4.4
     * download-mux pairing).
     *
     * Field-source notes: the desktop FormatOption carries
     * averageBitrate only as abrKbps (x1000 restores the wire value
     * the parser derived it from); contentLength is estimatedBytes,
     * which the parser fills from the clen/contentLength keys and then
     * mux-adjusts for video-only formats (video + best-audio bytes) -
     * a recorded deviation from the original's per-format clen (see
     * EXTRACTOR-IMPL.md, Wave K4c fix round 2).
     */
    fun buildSabrUrlFor(
        info: ExtractedMediaInfo,
        format: FormatOption,
        allParsedFormats: List<FormatOption>,
    ): String {
        val paired = SabrPairedAudio.pickPairedAudio(format, allParsedFormats)
        val descriptor = SabrDescriptor(
            itag = format.formatId,
            lastModified = format.sabrLastModified,
            playConfig = info.sabrUstreamerConfig,
            videoId = YouTubeExtractor.parseVideoId(info.url),
            averageBitrate = if (format.abrKbps > 0) (format.abrKbps * 1000).toString() else null,
            contentLength = if (format.estimatedBytes > 0) format.estimatedBytes.toString() else null,
            xtags = format.sabrXtags.takeIf { it.isNotBlank() },
            audioItag = paired?.formatId,
            audioLastModified = paired?.sabrLastModified?.takeIf { it.isNotBlank() },
            audioXtags = paired?.sabrXtags?.takeIf { it.isNotBlank() },
        )
        return SabrUrl.buildSabrUrl(info.serverAbrStreamingUrl, descriptor)
    }

    companion object {
        /** A desktop parsed format: numeric itag (synthetic choices have textual ids). */
        fun isParsedFormat(format: FormatOption): Boolean =
            format.formatId.toIntOrNull() != null

        /**
         * The codec-table entry a format resolves to, mirroring how
         * the parser resolved it: the parser sets
         * [FormatOption.codecStandard] to the resolved entry's tag, so
         * the tag-exact entry ([YouTubeCodecTable.forTag]) wins when
         * the tag is present; otherwise (synthetic/test formats) the
         * itag lookup ([YouTubeCodecTable.forItag]) is used.
         */
        fun codecEntryFor(format: FormatOption): com.snaptube.desktop.extractor.YouTubeCodecInfo? {
            if (format.codecStandard.isNotBlank()) {
                YouTubeCodecTable.forTag(format.codecStandard)?.let { return it }
            }
            val itag = format.formatId.toIntOrNull() ?: return null
            return YouTubeCodecTable.forItag(itag)
        }

        /** `wj6.i()` = the codec entry's `isSabrSupport()` (Wave K4e). */
        fun isSabrEligible(format: FormatOption): Boolean =
            codecEntryFor(format)?.sabrSupport == true

        /** `g3d.g` over desktop carriers (Wave K4e; see AudioTrackLogic). */
        fun isTruncatedFormat(
            format: FormatOption,
            truncatedFilterEnabled: Boolean = true,
        ): Boolean = com.snaptube.desktop.extractor.AudioTrackLogic.isTruncatedFormat(
            format, truncatedFilterEnabled
        )

        /** The desktop `hasDownloadUrl(wj6)` equivalent (see the class doc). */
        fun hasDownloadUrl(format: FormatOption): Boolean =
            !format.downloadUrl.isNullOrBlank() || format.requiresDecipher

        /**
         * The companion's `b(list)`: the result is exactly one format
         * and it is MP4_360P (itag 18, the origin entry whose tag the
         * original compares against YoutubeCodec.MP4_360P).
         */
        fun isOnly360pResult(parsedFormats: List<FormatOption>): Boolean =
            parsedFormats.size == 1 && parsedFormats[0].formatId == "18"

        /** Port of the companion's `e(z, z2)`: resolve(dispatch, force). */
        fun resolve(dispatch: Boolean, force: Boolean): SabrFormatStrategy =
            if (dispatch) {
                if (force) FORCE_SABR else STABLE_FALLBACK_SABR
            } else {
                DISABLED
            }

        /**
         * Port of the companion's `d(clientConfig, serverAbrStreamingUrl)`
         * / `resolve(clientConfig, str)`, with the two host-side values
         * the original reads from outside the client table taken as
         * parameters (see the class doc): [forceSabrFlag] is the host's
         * static SABR force flag (the original's Companion.b, default
         * false) and [hostSabrSupport] is the host SABR-support check
         * behind `ClientConfig.f()` (default false on desktop).
         */
        fun resolve(
            clientConfig: YouTubeClientConfig?,
            serverAbrStreamingUrl: String?,
            forceSabrFlag: Boolean = false,
            hostSabrSupport: Boolean = false,
        ): SabrFormatStrategy {
            val dispatchSabrLink = forceSabrFlag ||
                (clientConfig?.useSabrLink == true && hostSabrSupport)
            val dispatch = dispatchSabrLink && !serverAbrStreamingUrl.isNullOrEmpty()
            return resolve(dispatch, forceSabrFlag)
        }

        /** Convenience for callers/tests: is [url] a SABR URL? */
        fun isSabrUrl(url: String?): Boolean = SabrUrl.isSabrUrl(url)
    }
}
