package com.snaptube.desktop.extractor

import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.model.FormatOption
import com.snaptube.desktop.model.MediaKind

/**
 * Wave K4e - port of the `_original_track` graft: `Youtube.z()` /
 * `Youtube.g0()` / `Youtube.W` in sites/Youtube.java (EXTRACTOR-RE.md
 * section 8.2). Closes the K1 TODO in [YouTubeExtractor].
 *
 * Semantics (from the decompiled source):
 * - The winner's audio formats (`y3d` = Format.isAudio(); desktop:
 *   `group == MediaKind.AUDIO` over [ExtractedMediaInfo.allFormats])
 *   are inspected; with none, the winner is returned unchanged.
 * - The track type of the FIRST audio format's downloadUrl
 *   (`g3d.j` = `m9d.J(url).first`) decides: empty/null or already
 *   original (`g3d.d`) -> unchanged.
 * - Otherwise each candidate client with
 *   `supportMultiAudioTracks`, in order, is re-extracted. A failure
 *   (the original catches Throwable per client) moves to the next
 *   client; a success with NO audio formats STOPS the pass outright
 *   (the original returns); a success with audio formats grafts via
 *   [graft] and suffixes the winner's extractorType with
 *   "_original_track".
 *
 * Desktop divergences (documented in docs/K4E-NOTES.md): only
 * `allFormats` is grafted - the original's Format list is the single
 * format list, while the desktop's quick lists are desktop-only
 * synthetic choices with no original counterpart; and both the winner
 * and the re-extracted source have already been through the full
 * per-client pipeline (decipher / SABR convert / POT append) inside
 * `attemptClient`, whereas the original grafts at the extract level
 * after its own per-client parse pipeline - the grafted formats are
 * fully processed in both.
 */
object OriginalTrackGraft {

    /**
     * The `z()` pass. [reextract] runs one candidate client and
     * returns its media info, or null on failure (the caller wires
     * the real client attempt; tests inject fakes).
     */
    suspend fun apply(
        winner: ExtractedMediaInfo,
        candidates: List<YouTubeClientConfig>,
        reextract: suspend (YouTubeClientConfig) -> ExtractedMediaInfo?,
    ): ExtractedMediaInfo {
        val audios = winner.allFormats.filter { it.group == MediaKind.AUDIO }
        if (audios.isEmpty()) return winner
        val trackType = AudioTrackLogic.trackTypeOf(audios.first().downloadUrl)
        if (trackType.isNullOrEmpty() || AudioTrackLogic.isOriginalTrackType(trackType)) {
            return winner
        }
        for (client in candidates) {
            if (!client.supportMultiAudioTracks) continue
            val other = try {
                reextract(client)
            } catch (t: Throwable) {
                continue
            } ?: continue
            val otherAudios = other.allFormats.filter { it.group == MediaKind.AUDIO }
            if (otherAudios.isEmpty()) return winner
            val grafted = graft(winner, other)
            return grafted.copy(extractorType = winner.extractorType + "_original_track")
        }
        return winner
    }

    /**
     * Port of `g0(target, source)`: for each audio format in [target],
     * find the first source audio format with an equal tag (`W` =
     * TextUtils.equals on the format tags; desktop: [tagKey] -
     * codecStandard equality, falling back to formatId when the
     * codecStandard is blank) such that the source's URL track type is
     * original (`g3d.e(null, source.downloadUrl)`, which reduces to
     * `g3d.d(g3d.j(url))` when the xtags-proto argument is null), and
     * replace the target format at its index with the source format.
     */
    fun graft(target: ExtractedMediaInfo, source: ExtractedMediaInfo): ExtractedMediaInfo {
        val sourceAudios = source.allFormats.filter { it.group == MediaKind.AUDIO }
        if (sourceAudios.isEmpty()) return target
        val newFormats = target.allFormats.toMutableList()
        for ((index, format) in target.allFormats.withIndex()) {
            if (format.group != MediaKind.AUDIO) continue
            val match = sourceAudios.firstOrNull { candidate ->
                tagKey(candidate) == tagKey(format) &&
                    AudioTrackLogic.isOriginalTrackType(
                        AudioTrackLogic.trackTypeOf(candidate.downloadUrl)
                    )
            } ?: continue
            newFormats[index] = match
        }
        return target.copy(allFormats = newFormats)
    }

    private fun tagKey(format: FormatOption): String =
        format.codecStandard.ifBlank { format.formatId }
}
