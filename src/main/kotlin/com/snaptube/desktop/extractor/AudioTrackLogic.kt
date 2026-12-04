package com.snaptube.desktop.extractor

import com.snaptube.desktop.extractor.sabr.wire.KeyValuePair
import com.snaptube.desktop.extractor.sabr.wire.WireReader
import com.snaptube.desktop.model.FormatOption
import java.net.URLDecoder
import java.util.Base64

/**
 * Wave K4e - ports of the audio-track / format utilities of `o.g3d`,
 * `o.m9d` and `o.vqb` (EXTRACTOR-RE.md section 8.2, decompiled sources
 * in the re-ci jadx-artifacts7/8 filtered sets).
 *
 * Only the members the SABR strategy, the paired-audio selection and
 * the _original_track graft need are ported. NOT ported (documented in
 * docs/K4E-NOTES.md): `g3d.b`, `g3d.a` / `g3d.c` (the
 * audio-track list reordering - the desktop has no `uj6.j` carrier
 * list to reorder), `g3d.h`.
 *
 * K5-D: `g3d.p` / `g3d.i` / `g3d.k` / `g3d.e` ARE now ported (see
 * [xtagsProtoValue] and the fallback compositions below). Note: no
 * dedicated XTags wire codec exists in `extractor/sabr/wire` (checked
 * K5-D) — the XTags message (`com.youtube.proto.XTags`) is a repeated
 * item list whose `Item` carries two strings, so decoding reuses the
 * existing [KeyValuePair] codec (field 1 = key/name, field 2 = value,
 * misc/common.proto shape) for each item. That field shape is
 * structural: §8.2 names the message and the item lookup, not its
 * field numbers.
 */
object AudioTrackLogic {

    /** `AudioTrack.TYPE_ORIGINAL`. */
    const val TYPE_ORIGINAL: String = "original"

    /**
     * Port of `vqb.b(url, name)`: the URL-decoded value of the query
     * parameter [name] in [url], or "" when the url/name is empty, the
     * parameter is absent, or parsing fails (the original returns the
     * `Uri.getQueryParameter` result, null normalised by its callers;
     * its own empty-input/failure result is "").
     */
    fun queryParam(url: String?, name: String): String {
        if (url.isNullOrEmpty() || name.isEmpty()) return ""
        val qs = url.substringAfter('?', "")
        if (qs.isEmpty()) return ""
        for (pair in qs.split('&')) {
            if (pair.isEmpty()) continue
            val idx = pair.indexOf('=')
            val key = urlDecode(if (idx < 0) pair else pair.substring(0, idx))
            if (key == name) {
                return if (idx < 0) "" else urlDecode(pair.substring(idx + 1))
            }
        }
        return ""
    }

    /**
     * Port of `m9d.J(url)`: the (trackType, language) pair encoded in
     * the url's `xtags` query parameter. The xtags value is split on
     * ':'; each entry is split on '=' with limit 2; key "acont" fills
     * the first element, key "lang" the second (the original compares
     * against `GuardianManager.LANG`, whose literal is outside the
     * filtered set; "lang" is the standard xtags key - section 8.2).
     * Returns null when xtags is empty/absent or both values end up
     * empty; either element of the pair may itself be null.
     */
    fun trackTypeFromUrl(url: String?): Pair<String?, String?>? {
        val xtags = queryParam(url, "xtags")
        if (xtags.isEmpty()) return null
        var type: String? = null
        var lang: String? = null
        for (entry in xtags.split(':')) {
            val parts = entry.split('=', limit = 2)
            if (parts.size > 1) {
                when (parts[0]) {
                    "acont" -> type = parts[1]
                    "lang" -> lang = parts[1]
                }
            }
        }
        if (type.isNullOrEmpty() && lang.isNullOrEmpty()) return null
        return type to lang
    }

    /** Port of `g3d.j(url)`: the track TYPE from a format URL. */
    fun trackTypeOf(url: String?): String? = trackTypeFromUrl(url)?.first

    /**
     * Port of `g3d.p(xtagsB64, name)` (§8.2): Base64-decode (flags 8 =
     * URL_SAFE; `java.util.Base64`'s URL decoder, padding-tolerant) the
     * xtags string as the Square Wire XTags proto and return the named
     * item's value. Null on ANY failure (bad base64, malformed wire,
     * absent name, empty input).
     */
    fun xtagsProtoValue(xtagsB64: String?, name: String): String? {
        if (xtagsB64.isNullOrEmpty() || name.isEmpty()) return null
        return runCatching {
            val padded = xtagsB64 + "=".repeat((4 - xtagsB64.length % 4) % 4)
            val bytes = Base64.getUrlDecoder().decode(padded)
            val reader = WireReader(bytes)
            var found: String? = null
            while (!reader.exhausted) {
                val start = reader.pos
                val rawTag = reader.readTag()
                if (rawTag == -1) break
                val wireType = rawTag and 7
                if (wireType == 2) {
                    val item = KeyValuePair.decode(reader.readBytes())
                    if (item.key == name) found = item.value
                } else {
                    reader.skip(wireType)
                }
                check(reader.pos > start) { "wire reader made no progress" }
            }
            found
        }.getOrNull()
    }

    /** Port of `g3d.i(xtags, url)` (§8.2): `j(url) ?: p(xtags, "acont")`. */
    fun trackTypeWithFallback(xtagsB64: String?, url: String?): String? =
        trackTypeOf(url) ?: xtagsProtoValue(xtagsB64, "acont")

    /** Port of `g3d.k(xtags, url)` (§8.2): the URL's lang (non-empty) ?: `p(xtags, "lang")`. */
    fun trackLanguageWithFallback(xtagsB64: String?, url: String?): String? =
        trackTypeFromUrl(url)?.second?.takeIf { it.isNotEmpty() }
            ?: xtagsProtoValue(xtagsB64, "lang")

    /** Port of `g3d.e(xtags, url)` (§8.2): `d(i(xtags, url))`. */
    fun isOriginalWithFallback(xtagsB64: String?, url: String?): Boolean =
        isOriginalTrackType(trackTypeWithFallback(xtagsB64, url))

    /** Port of `g3d.d(s)`: is [type] the original track type? */
    fun isOriginalTrackType(type: String?): Boolean = type == TYPE_ORIGINAL

    /**
     * Port of `g3d.l(audios)`: the subset of [audios] flagged original
     * (`wj6.t`, desktop [FormatOption.audioIsOriginal]) when that
     * subset is non-empty, otherwise the subset flagged default
     * (`wj6.r`, desktop [FormatOption.audioIsDefault]) - which may
     * itself be EMPTY; callers that fall back to the full list when
     * the result is empty (oi9.d) do so themselves, exactly as the
     * original does.
     */
    fun preferredAudioSubset(audios: List<FormatOption>): List<FormatOption> {
        val originals = audios.filter { it.audioIsOriginal }
        if (originals.isNotEmpty()) return originals
        return audios.filter { it.audioIsDefault }
    }

    /** Port of `g3d.f(clen, bitrate, durationSec)`: the truncated comparison itself. */
    fun truncatedTest(clen: Long, bitrate: Long, durationSec: Double): Boolean =
        clen > 0 && bitrate > 0 && durationSec > 0.0 &&
            clen.toDouble() < (bitrate.toDouble() / 8.0 * durationSec) * 0.1

    /**
     * Port of `g3d.g(wj6)`: the truncated-format test.
     *
     * Original gates, in order: the remote-config flag `kj3.b()`
     * (key "key.is_ytb_truncated_format_filter_enabled", default
     * TRUE - carried here as [truncatedFilterEnabled]); `!wj6.o` (a
     * downloadUrlAlreadyFailed-ish veto with NO desktop signal - the
     * desktop treats it as false, so this gate never vetoes; see
     * docs/K4E-NOTES.md); and a non-empty downloadUrl (`wj6.c`).
     *
     * Desktop field mappings (documented in docs/K4E-NOTES.md):
     * - clen := [FormatOption.estimatedBytes] (the `wj6.f` field),
     *   falling back to the URL's "clen" query parameter only when the
     *   field is <= 0 - the original's precedence (`wj6.f()` first).
     * - bitrate := `abrKbps * 1000`. The original tries
     *   positive-long(`wj6.h` = averageBitrate) then positive-long
     *   (`wj6.i` = bitrate); the desktop parser already collapsed that
     *   precedence when deriving abrKbps (`averageBitrate ?: bitrate`),
     *   so the single carrier is used.
     * - durationSec := the URL's "dur" query parameter only.
     *   FormatOption carries no per-format approxDurationMs (the
     *   parser reads it only for the info-level duration), so the
     *   original's primary source (`wj6.j` / 1000) has no desktop
     *   carrier and the fallback is the only source.
     */
    fun isTruncatedFormat(format: FormatOption, truncatedFilterEnabled: Boolean): Boolean {
        if (!truncatedFilterEnabled) return false
        // !wj6.o: no desktop signal -> treated as false (never vetoes).
        val url = format.downloadUrl
        if (url.isNullOrEmpty()) return false
        val clen = if (format.estimatedBytes > 0) {
            format.estimatedBytes
        } else {
            queryParam(url, "clen").toLongOrNull() ?: 0L
        }
        val bitrate = if (format.abrKbps > 0) format.abrKbps * 1000L else 0L
        val durationSec = queryParam(url, "dur").toDoubleOrNull()
            ?.takeIf { it > 0.0 } ?: 0.0
        return truncatedTest(clen, bitrate, durationSec)
    }

    private fun urlDecode(s: String): String =
        runCatching { URLDecoder.decode(s, "UTF-8") }.getOrDefault(s)
}
