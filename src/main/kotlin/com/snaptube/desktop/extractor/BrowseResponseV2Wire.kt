package com.snaptube.desktop.extractor

import com.snaptube.desktop.extractor.sabr.wire.WireCodec
import com.snaptube.desktop.extractor.sabr.wire.WireReader
import com.snaptube.desktop.extractor.sabr.wire.WireWriter
import java.io.ByteArrayOutputStream

/**
 * Wave K8.3-G5 — the top-level `com.youtube.proto.BrowseResponseV2`
 * Wire codec (doc 22 §4 file 9, deposited
 * `com_youtube_proto_wire.proto`, message at lines 146–154 of that
 * file; adapter in the deposited `com/youtube/proto/BrowseResponseV2.java`).
 *
 * Recovered top-level fields (all LENGTH_DELIMITED sub-messages):
 * watch=7, more=8, content=9, continuation=10, second=13.
 *
 * EVIDENCE BOUND (precise): the nested messages (`WatchContent`,
 * `VideoRecommendMore`, `BrowseContentV2`, `ContinuationContent`,
 * `SecondaryContent`) are NOT faithfully recoverable from the census
 * proto: doc 22 §4.3 states the extractor flattened deeply nested
 * Wire classes into their top-level file, so the nested field lists
 * carry hash-like tag numbers (e.g. `BrowseContentV2.tabList =
 * 58173949`) whose grouping into inner messages "is not
 * reconstructed" (doc 22 §5 residue 1). Modelling those nested
 * messages from the flattened lists would invent structure.
 * This codec therefore carries each top-level sub-message as its raw
 * encoded bytes — decoded, preserved and re-emitted byte-exact at its
 * recovered tag — and preserves unknown fields the same way. That is
 * the maximum the evidence supports; the `YoutubeApiParser` mapping
 * of these payloads onto dataadapter UI models (555 lines, present
 * in the jadx artifacts) consumes the nested renderer tree and is
 * bounded by the same residue.
 */
data class BrowseResponseV2(
    val watch: ByteArray? = null,
    val more: ByteArray? = null,
    val content: ByteArray? = null,
    val continuation: ByteArray? = null,
    val second: ByteArray? = null
) {
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        watch?.let { w.writeTag(7, 2); w.writeMessage(it) }
        more?.let { w.writeTag(8, 2); w.writeMessage(it) }
        content?.let { w.writeTag(9, 2); w.writeMessage(it) }
        continuation?.let { w.writeTag(10, 2); w.writeMessage(it) }
        second?.let { w.writeTag(13, 2); w.writeMessage(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is BrowseResponseV2) return false
        return WireCodec.bytesEquals(watch, other.watch) &&
            WireCodec.bytesEquals(more, other.more) &&
            WireCodec.bytesEquals(content, other.content) &&
            WireCodec.bytesEquals(continuation, other.continuation) &&
            WireCodec.bytesEquals(second, other.second) &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var r = WireCodec.bytesHash(watch)
        r = 31 * r + WireCodec.bytesHash(more)
        r = 31 * r + WireCodec.bytesHash(content)
        r = 31 * r + WireCodec.bytesHash(continuation)
        r = 31 * r + WireCodec.bytesHash(second)
        r = 31 * r + WireCodec.bytesHash(unknownFields)
        return r
    }

    companion object {
        /** `BaseYouTubeApiDataAdapter.ID_HOME` (§3.1). */
        const val ID_HOME = "FEwhat_to_watch"

        /** `BaseYouTubeApiDataAdapter.ID_TRENDING` (§3.1). */
        const val ID_TRENDING = "FEtrending"

        fun decode(bytes: ByteArray): BrowseResponseV2 {
            val r = WireReader(bytes); val unk = ByteArrayOutputStream()
            var watch: ByteArray? = null; var more: ByteArray? = null
            var content: ByteArray? = null; var cont: ByteArray? = null
            var second: ByteArray? = null
            while (!r.exhausted) {
                val start = r.pos; val rawTag = r.readTag(); if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    7 -> if (wt == 2) watch = r.readBytes() else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    8 -> if (wt == 2) more = r.readBytes() else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    9 -> if (wt == 2) content = r.readBytes() else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    10 -> if (wt == 2) cont = r.readBytes() else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    13 -> if (wt == 2) second = r.readBytes() else { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                    else -> { r.skip(wt); unk.write(bytes, start, r.pos - start) }
                }
            }
            return BrowseResponseV2(watch, more, content, cont, second)
                .apply { unknownFields = unk.toByteArray() }
        }
    }
}

/**
 * The API-adapter leg's recovered call shape (K8.3-G5): in
 * `BaseYouTubeApiDataAdapter`, `loadByBrowseId(id)` is
 * `o.iq.g().a(id)` and `loadMore(token)` is `o.iq.g().b(null, null,
 * token)` — the protobuf browse client behind the dataadapter proxy's
 * fallback. The `o.iq` client's own transport (endpoint, request
 * encoding) is NOT in the §3.1 evidence: doc 22 §4.3 establishes only
 * that `com.youtube.proto` is "the `o.iq` client's language". A host
 * that recovers/supplies that transport implements this seam
 * (returning raw [BrowseResponseV2] bytes); the shipped default is
 * absent, so a `FALL_BACK_TO_API` decision rethrows the web error —
 * the K6 behaviour, now with the precise bound recorded in
 * docs/EXTRACTOR-IMPL.md (Wave K8.3, G5).
 */
fun interface ApiBrowseTransport {
    /** `iq.a(browseId)` / `iq.b(null, null, continuationToken)`; null token = by-id load. */
    suspend fun load(browseIdOrNull: String?, continuationTokenOrNull: String?): ByteArray
}
