package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind
import kotlin.math.abs

/**
 * Format-pairing decision logic — port of `VideoAudioMuxImpl`
 * (EXTRACTOR-RE.md §4.4).
 *
 * IMPORTANT — what the original actually is: `VideoAudioMuxImpl` contains
 * **no mux execution** and no libvideo/FFmpegKit selection. It is only a
 * decision dispatcher: "does this format need muxing, and which audio
 * format pairs with it?" The actual A/V muxing happens downstream (on
 * desktop: ffmpeg in `DownloadManager`, per §6.1).
 *
 * PARTIAL PORT, flagged honestly: the original dispatches through five
 * adapters (`o.r9d`, `o.wl3`, `o.v95`, `o.rca`, `o.a39`) whose identities
 * and rules live in the obfuscated `o.*` package and were **not
 * recovered**. This object implements the YouTube codec-table-driven
 * subset only (§6.1: "Phase 1 pairing = YouTube codec-table-driven
 * subset, flagged partial"): a video-only format needs muxing, and its
 * pair is chosen from the native audio formats by the preference order
 * below. Non-YouTube adapter behaviour is unknown and not invented here.
 */
object VideoAudioMuxPairing {

    /**
     * True when [format] is a video format carrying no audio of its own
     * (blank or "none" audio codec) and therefore needs a paired audio
     * track muxed in at download time.
     *
     * Note: decipher state (`requiresDecipher`) does **not** affect
     * pairing — a ciphered video-only format still needs its audio pair;
     * deciphering decides whether the URL is usable, not whether the
     * streams must be combined.
     */
    fun isFormatNeedMux(format: FormatOption): Boolean {
        if (format.group != MediaKind.VIDEO) return false
        val acodec = format.acodec.trim()
        return acodec.isEmpty() || acodec.equals("none", ignoreCase = true)
    }

    /**
     * Picks the audio format to pair with [video] from [audioFormats].
     *
     * Candidates: native audio formats (`group == AUDIO`) that carry a
     * direct `downloadUrl`. Preference order:
     * 1. m4a container with abr in 96..192 kbps, closest to 128 kbps;
     * 2. otherwise the highest-abr m4a;
     * 3. otherwise the highest-abr audio of any container;
     * 4. null when there are no candidates.
     */
    fun pickAudioFormat(video: FormatOption, audioFormats: List<FormatOption>): FormatOption? {
        if (!isFormatNeedMux(video)) return null
        val candidates = audioFormats.filter {
            it.group == MediaKind.AUDIO && !it.downloadUrl.isNullOrBlank()
        }
        if (candidates.isEmpty()) return null

        val m4a = candidates.filter { it.container.equals("m4a", ignoreCase = true) }
        val inRange = m4a.filter { it.abrKbps in 96..192 }
        if (inRange.isNotEmpty()) {
            return inRange.minByOrNull { abs(it.abrKbps - 128) }
        }
        if (m4a.isNotEmpty()) {
            return m4a.maxByOrNull { it.abrKbps }
        }
        return candidates.maxByOrNull { it.abrKbps }
    }

    /** Convenience: pair for [chosen] out of [ExtractedMediaInfo.allFormats]. */
    fun pairFor(info: ExtractedMediaInfo, chosen: FormatOption): FormatOption? {
        return pickAudioFormat(chosen, info.allFormats)
    }
}
