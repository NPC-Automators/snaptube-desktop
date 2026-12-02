package com.snaptube.desktop.extractor.sabr

import com.snaptube.desktop.extractor.AudioTrackLogic
import com.snaptube.desktop.extractor.YouTubeCodecInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind

/**
 * Wave K4e - port of `o.oi9`, the SABR paired-audio selection the
 * original's `SabrFormatStrategy.b()` calls as `oi9.d(mediaItem,
 * items)` (EXTRACTOR-RE.md section 8.2). This replaces the K4c
 * approximation, which reused [com.snaptube.desktop.extractor.VideoAudioMuxPairing]
 * (the section 4.4 download-mux pairing - a different decision).
 *
 * Desktop mappings (documented in docs/K4E-NOTES.md):
 * - `wj6.h()` (isAudio) := `group == MediaKind.AUDIO`; `wj6.i()`
 *   (codec SABR support) := the format's codec-table entry's
 *   `sabrSupport` (see [SabrFormatStrategy.codecEntryFor]).
 * - `oi9.c` webm-ness: mime = `wj6.y` else the codec's mime. Desktop:
 *   [FormatOption.mimeType] when non-blank, else a mime synthesised
 *   from the codec entry's container ("audio/<container>" /
 *   "video/<container>" by kind) - the desktop codec entry carries
 *   the container (the source mime's subtype), not the full mime.
 * - `oi9.a` bitrate: positive-long(`wj6.h`) else positive-long
 *   (`wj6.i`) else codec recommendBitrate * 1000. Desktop: the parser
 *   already collapsed the h-then-i precedence into
 *   [FormatOption.abrKbps], so `abrKbps * 1000` when positive, else
 *   the codec entry's `bitrateKbps * 1000` (the desktop carrier of
 *   recommendBitrate).
 */
object SabrPairedAudio {

    /**
     * Port of `oi9.d(videoItem, items)`: the audio format paired with
     * [selected] for a SABR descriptor, or null. Null when [selected]
     * is itself audio or [formats] is empty; candidates are the audio
     * formats whose codec entry is SABR-supported; the
     * `g3d.l` preferred subset (original-, else default-track audios)
     * replaces the candidate list when non-empty; survivors must
     * match [selected]'s webm-ness and pass [keepB]; the pick is the
     * maximum by [bitrateOf] (first maximum wins ties, as in the
     * original's iterator scan).
     */
    fun pickPairedAudio(selected: FormatOption, formats: List<FormatOption>): FormatOption? {
        if (selected.group == MediaKind.AUDIO || formats.isEmpty()) return null
        var candidates = formats.filter {
            it.group == MediaKind.AUDIO &&
                SabrFormatStrategy.codecEntryFor(it)?.sabrSupport == true
        }
        if (candidates.isEmpty()) return null
        val preferred = AudioTrackLogic.preferredAudioSubset(candidates)
        if (preferred.isNotEmpty()) candidates = preferred
        val selectedWebm = isWebm(selected)
        val matched = candidates.filter { isWebm(it) == selectedWebm }
        val kept = matched.filter { keepB(it) }
        var best: FormatOption? = null
        var bestBitrate = 0L
        for (candidate in kept) {
            val bitrate = bitrateOf(candidate)
            if (best == null || bitrate > bestBitrate) {
                best = candidate
                bestBitrate = bitrate
            }
        }
        return best
    }

    /** Port of `oi9.c(wj6)`: does the format's mime contain "webm" (case-insensitive)? */
    fun isWebm(format: FormatOption): Boolean {
        val mime = format.mimeType.ifBlank {
            val entry = SabrFormatStrategy.codecEntryFor(format)
            val container = entry?.container ?: format.container
            val kindPrefix = if ((entry?.kind ?: format.group) == MediaKind.AUDIO) "audio" else "video"
            "$kindPrefix/$container"
        }
        return mime.contains("webm", ignoreCase = true)
    }

    /**
     * Port of `oi9.b(wj6)`: lastModified (`wj6.g`, desktop
     * [FormatOption.sabrLastModified]) non-empty AND NOT (audio-track
     * member (`wj6.q`) with empty xtags (`wj6.n`, desktop
     * [FormatOption.sabrXtags])).
     */
    fun keepB(format: FormatOption): Boolean {
        if (format.sabrLastModified.isEmpty()) return false
        return !(format.audioTrackMember && format.sabrXtags.isEmpty())
    }

    /** Port of `oi9.a(wj6)`: the bitrate the maximum is taken over (see class doc). */
    fun bitrateOf(format: FormatOption): Long {
        if (format.abrKbps > 0) return format.abrKbps * 1000L
        val entry: YouTubeCodecInfo? = SabrFormatStrategy.codecEntryFor(format)
        return (entry?.bitrateKbps ?: 0) * 1000L
    }
}
