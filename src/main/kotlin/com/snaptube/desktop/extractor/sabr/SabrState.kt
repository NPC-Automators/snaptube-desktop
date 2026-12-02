package com.snaptube.desktop.extractor.sabr

import com.snaptube.desktop.extractor.sabr.wire.BufferedRange
import com.snaptube.desktop.extractor.sabr.wire.FormatId
import com.snaptube.desktop.extractor.sabr.wire.FormatInitializationMetadata
import com.snaptube.desktop.extractor.sabr.wire.MediaHeader
import com.snaptube.desktop.extractor.sabr.wire.NextRequestPolicy
import com.snaptube.desktop.extractor.sabr.wire.PlaybackCookie
import com.snaptube.desktop.extractor.sabr.wire.SabrContextSendingPolicy
import com.snaptube.desktop.extractor.sabr.wire.SabrContextUpdate
import com.snaptube.desktop.extractor.sabr.wire.SabrContextUpdateWritePolicy
import com.snaptube.desktop.extractor.sabr.wire.SabrError
import com.snaptube.desktop.extractor.sabr.wire.SabrRedirect
import com.snaptube.desktop.extractor.sabr.wire.SnackbarMessage
import com.snaptube.desktop.extractor.sabr.wire.StreamProtectionStatus
import com.snaptube.desktop.extractor.sabr.wire.StreamerContext
import com.snaptube.desktop.extractor.sabr.wire.TimeRange
import java.io.IOException

/**
 * Wave K4b - UMP session state (ports of `o.xrb`, `o.b75`, `o.go6`,
 * `o.ho6`, `o.fq1`, `o.ln6`, `o.xi9`; EXTRACTOR-RE.md sections 7.2-7.4
 * and 8.1). The wire layer (message codecs) is K4a; this file is the
 * stateful dispatcher and per-format bookkeeping above it.
 */

/**
 * Port of `com.mobiuspace.youtube.ump.UmpException`: an [IOException]
 * carrying an [errorCode]. Constructors mirror the original:
 * (code, message), (code, message, cause) and (code, cause) where the
 * message is taken from the cause.
 */
class UmpException : IOException {
    val errorCode: Int

    constructor(errorCode: Int, message: String?, cause: Throwable? = null) : super(message, cause) {
        this.errorCode = errorCode
    }

    constructor(errorCode: Int, cause: Throwable) : super(cause.message, cause) {
        this.errorCode = errorCode
    }
}

// ---------------------------------------------------------------------
// ln6 - MediaHeader start/duration derivation (EXTRACTOR-RE.md s8.1)
// ---------------------------------------------------------------------

/**
 * `ln6.b`: start_ms if present, else (time_range.start / timescale) * 1000
 * with integer division BEFORE the multiply, truncated to Int. Any
 * failure (null time_range, null timescale, division by zero) yields 0.
 */
fun MediaHeader.startMsComputed(): Int {
    start_ms?.let { return it }
    return runCatching {
        val range = time_range ?: return 0
        val timescale = range.timescale ?: return 0
        val start = range.start ?: return 0
        ((start / timescale.toLong()) * 1000L).toInt()
    }.getOrElse { 0 }
}

/**
 * `ln6.a`: duration_ms if present, else (time_range.duration /
 * timescale) * 1000 with integer division BEFORE the multiply. Any
 * failure yields 0.
 */
fun MediaHeader.durationMsComputed(): Long {
    duration_ms?.let { return it.toLong() }
    return runCatching {
        val range = time_range ?: return 0L
        val timescale = range.timescale ?: return 0L
        val duration = range.duration ?: return 0L
        (duration / timescale.toLong()) * 1000L
    }.getOrElse { 0L }
}

// ---------------------------------------------------------------------
// go6 - one media block (header metadata + appended media bytes)
// ---------------------------------------------------------------------

/**
 * Port of `o.go6` ("MediaSequence" in its toString). Field letters of the
 * original are noted per property. Media bytes arrive as appended chunks
 * (one per part 21) and are kept in arrival order.
 */
class MediaBlock(
    val headerId: Int,          // a
    val itag: Int,              // b
    val formatId: FormatId?,    // c
    val startMs: Int,           // d
    val durationMs: Long,       // e
    val sequenceNumber: Long,   // f
    val startDataRange: Long,   // g
    val contentLength: Long,    // h
    val isInitSeg: Boolean,     // j
    val timeRange: TimeRange?,  // k
) : Comparable<MediaBlock> {
    private val chunks = ArrayList<ByteArray>() // i (lazily created in the original)

    /** go6.a: append one media-data chunk. */
    fun append(bytes: ByteArray) {
        chunks.add(bytes)
    }

    /** go6.c: the appended chunks, in arrival order (empty if none). */
    fun chunks(): List<ByteArray> = chunks.toList()

    /** go6.f/g: all appended bytes concatenated. */
    fun bytes(): ByteArray {
        var total = 0
        for (chunk in chunks) total += chunk.size
        val out = ByteArray(total)
        var pos = 0
        for (chunk in chunks) {
            chunk.copyInto(out, pos)
            pos += chunk.size
        }
        return out
    }

    /** go6.compareTo: by sequence number. */
    override fun compareTo(other: MediaBlock): Int =
        sequenceNumber.compareTo(other.sequenceNumber)

    override fun toString(): String =
        "MediaSequence{headerId=$headerId, itag=$itag, formatId=$formatId, startMs=$startMs, " +
            "durationMs=$durationMs, sequenceNumber=$sequenceNumber, startDataRange=$startDataRange, " +
            "contentLength=$contentLength, isInitSeg=$isInitSeg}"

    companion object {
        /** Port of `xrb.r(MediaHeader)`: null numeric fields default to 0, is_init_seg to false. */
        fun fromHeader(header: MediaHeader): MediaBlock = MediaBlock(
            headerId = header.header_id ?: 0,
            itag = header.itag ?: 0,
            formatId = header.format_id,
            startMs = header.startMsComputed(),
            durationMs = header.durationMsComputed(),
            sequenceNumber = header.sequence_number ?: 0L,
            startDataRange = header.start_data_range ?: 0L,
            contentLength = header.content_length ?: 0L,
            isInitSeg = header.is_init_seg ?: false,
            timeRange = header.time_range,
        )
    }
}

/**
 * Port of `o.ho6`: sequential reader over one [MediaBlock]. The header's
 * content_length is authoritative for [remaining] - NOT the sum of the
 * buffered chunk bytes (EXTRACTOR-RE.md section 7.4).
 */
class MediaBlockReader(val block: MediaBlock) {
    private val chunks: List<ByteArray> = block.chunks()
    private var chunkIndex = 0
    private var chunkOffset = 0
    private var consumed: Long = 0 // ho6.e

    /** ho6.d: bytes remaining per the header's content_length. */
    fun remaining(): Long = block.contentLength - consumed

    /** ho6.b: whether anything remains per the header. */
    fun hasRemaining(): Boolean = remaining() > 0

    fun consumedBytes(): Long = consumed

    /**
     * ho6.c: copy up to [len] bytes into [dst] at [off], across chunk
     * boundaries. Returns -1 when the header says the block is exhausted
     * (consumed >= contentLength), when [len] <= 0, or when no buffered
     * byte could be copied.
     */
    fun read(dst: ByteArray, off: Int, len: Int): Int {
        if (consumed >= block.contentLength || len <= 0) return -1
        var copied = 0
        var want = len
        var pos = off
        while (want > 0) {
            val chunk = currentChunk() ?: break
            val avail = chunk.size - chunkOffset
            if (avail == 0) {
                advanceChunk()
            } else {
                val n = minOf(want, avail)
                chunk.copyInto(dst, pos, chunkOffset, chunkOffset + n)
                copied += n
                pos += n
                want -= n
                consumed += n
                chunkOffset += n
                if (chunkOffset >= chunk.size) advanceChunk()
            }
        }
        return if (copied == 0) -1 else copied
    }

    /**
     * ho6.e: skip up to [n] bytes across chunks; returns the number
     * actually skipped (limited by the buffered bytes, as in the
     * original, whose loop is bounded by the chunk list, not by
     * content_length, beyond the entry check).
     */
    fun skip(n: Long): Long {
        if (n <= 0 || consumed >= block.contentLength) return 0L
        var skipped = 0L
        var want = n
        while (want > 0) {
            val chunk = currentChunk() ?: break
            val avail = (chunk.size - chunkOffset).toLong()
            if (avail == 0L) {
                advanceChunk()
            } else {
                val step = minOf(want, avail)
                chunkOffset += step.toInt()
                skipped += step
                consumed += step
                want -= step
                if (chunkOffset >= chunk.size) advanceChunk()
            }
        }
        return skipped
    }

    private fun currentChunk(): ByteArray? =
        if (chunkIndex < chunks.size) chunks[chunkIndex] else null

    private fun advanceChunk() {
        chunkIndex++
        chunkOffset = 0
    }
}

// ---------------------------------------------------------------------
// fq1 - one consumed (buffered) range of a format (s8.1, exact)
// ---------------------------------------------------------------------

/**
 * Port of `o.fq1`. Comparable by [startSeq]. There is no init-segment
 * special-casing: an init block produces a range from its header's
 * start/duration like any other block.
 */
class ConsumedRange(
    var startTimeMs: Long,  // a
    var durationMs: Long,   // b
    var startSeq: Long,     // c
    var endSeq: Long,       // d
) : Comparable<ConsumedRange> {

    /** fq1.g: end time in ms. */
    fun endTimeMs(): Long = startTimeMs + durationMs

    /** fq1.d(seq): this range covers [seq]. */
    fun covers(seq: Long): Boolean = seq in startSeq..endSeq

    /** fq1.b(seq): [seq] is the immediately-next sequence after this range. */
    fun isNext(seq: Long): Boolean = endSeq + 1 == seq

    /** fq1.a(block): extend this range with [block]. */
    fun extend(block: MediaBlock) {
        endSeq = maxOf(endSeq, block.sequenceNumber)
        durationMs = maxOf(
            durationMs,
            (maxOf(block.startMs.toLong(), 0L) + maxOf(block.durationMs, 0L)) - startTimeMs,
        )
    }

    /** fq1.h(next): merge an adjacent range into this one. */
    fun merge(next: ConsumedRange) {
        endSeq = maxOf(endSeq, next.endSeq)
        durationMs = maxOf(maxOf(endTimeMs(), next.endTimeMs()) - startTimeMs, 0L)
    }

    override fun compareTo(other: ConsumedRange): Int = startSeq.compareTo(other.startSeq)

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is ConsumedRange) return false
        return startTimeMs == other.startTimeMs && durationMs == other.durationMs &&
            startSeq == other.startSeq && endSeq == other.endSeq
    }

    override fun hashCode(): Int {
        var result = startTimeMs.hashCode()
        result = 31 * result + durationMs.hashCode()
        result = 31 * result + startSeq.hashCode()
        result = 31 * result + endSeq.hashCode()
        return result
    }

    override fun toString(): String =
        "ConsumedRange{startTimeMs=$startTimeMs, durationMs=$durationMs, startSeq=$startSeq, endSeq=$endSeq}"

    companion object {
        /** fq1.f(block): start/duration clamped at 0; both sequence bounds = the block's sequence. */
        fun fromBlock(block: MediaBlock): ConsumedRange = ConsumedRange(
            startTimeMs = maxOf(block.startMs.toLong(), 0L),
            durationMs = maxOf(block.durationMs, 0L),
            startSeq = block.sequenceNumber,
            endSeq = block.sequenceNumber,
        )
    }
}

// ---------------------------------------------------------------------
// b75 - per-format state
// ---------------------------------------------------------------------

/**
 * Port of `o.b75`: pending media blocks by header id plus the sorted,
 * merged list of consumed ranges for one format. Created only from a
 * [FormatInitializationMetadata] (xrb.E); the registry keeps the first
 * metadata per format key.
 */
class FormatState(metadata: FormatInitializationMetadata) {
    val formatId: FormatId? = metadata.format_id            // a
    var endTimeMs: Long = (metadata.end_time_ms ?: 0).toLong() // b
    var mimeType: String? = metadata.mime_type              // c

    /** d: the final-sequence threshold (FormatInitializationMetadata.field4). */
    var field4: Int = metadata.field4 ?: 0

    /** e: written externally by the request helper after each parse (its current player_time_ms). */
    var playerTimeExternal: Long = 0

    /** f: anchor sequence - the first completed block's sequence, while still 0. */
    var anchorSeq: Long = 0

    var videoId: String? = metadata.video_id                // i

    private val pending = LinkedHashMap<Int, MediaBlock>() // g
    private val consumed = ArrayList<ConsumedRange>()       // h

    /** b75.l: the video-format test (MimeTypes.BASE_TYPE_VIDEO is the literal "video"). */
    fun isVideo(): Boolean = mimeType?.contains("video") == true

    /** b75.b: register a pending block under its header id. */
    fun registerBlock(headerId: Int, block: MediaBlock) {
        pending[headerId] = block
    }

    /** b75.i: look up a pending block by header id. */
    fun pendingBlock(headerId: Int): MediaBlock? = pending[headerId]

    /** b75.e(seq): whether any pending block has this sequence number (linear scan). */
    fun hasPendingSeq(seq: Int): Boolean = pending.values.any { it.sequenceNumber == seq.toLong() }

    /** b75.d(headerId): promote the pending block for [headerId] into the consumed ranges. */
    fun promote(headerId: Int) {
        promoteBlock(pending[headerId])
    }

    /**
     * b75.a(block), synchronized in the original: skip if a consumed
     * range already covers the block's sequence; else extend the range
     * for which this sequence is next; else append a new range; then
     * sort + merge neighbours. Note the pending entry is NOT removed -
     * the original's pending map is only cleared at reset.
     */
    @Synchronized
    fun promoteBlock(block: MediaBlock?) {
        if (block == null) return
        val seq = block.sequenceNumber
        for (range in consumed) {
            if (range.covers(seq)) return
        }
        val next = consumed.firstOrNull { it.isNext(seq) }
        if (next != null) {
            next.extend(block)
        } else {
            consumed.add(ConsumedRange.fromBlock(block))
        }
        mergeConsumed()
    }

    /** b75.m: sort by startSeq and merge neighbours where prev.endSeq + 1 >= next.startSeq. */
    private fun mergeConsumed() {
        if (consumed.size <= 1) return
        consumed.sort()
        val iterator = consumed.iterator()
        var prev = iterator.next()
        while (iterator.hasNext()) {
            val next = iterator.next()
            if (prev.endSeq + 1 >= next.startSeq) {
                prev.merge(next)
                iterator.remove()
            } else {
                prev = next
            }
        }
    }

    /** b75.c(z): clear pending blocks and the anchor; with z, also clear consumed ranges. */
    @Synchronized
    fun clearForReset(full: Boolean) {
        pending.clear()
        anchorSeq = 0
        if (full) consumed.clear()
    }

    /** b75.g: the consumed ranges, sorted by startSeq (unmodifiable copy semantics). */
    fun consumedRangesSorted(): List<ConsumedRange> = consumed.sorted()

    /** b75.h: the consumed range with the highest endSeq, or null. */
    fun highestConsumedRange(): ConsumedRange? = consumed.maxByOrNull { it.endSeq }

    /** b75.j: pending blocks sorted by sequence number. */
    fun pendingSorted(): List<MediaBlock> = pending.values.sorted()

    fun pendingBlocks(): Map<Int, MediaBlock> = pending.toMap()

    /** b75.k: pending non-empty and its highest-sequence block's sequence == field4. */
    fun hasLastSequence(): Boolean {
        val sorted = pendingSorted()
        return sorted.isNotEmpty() && sorted.last().sequenceNumber == field4.toLong()
    }

    /** b75.f: the request-side BufferedRange projection of every consumed range. */
    fun bufferedRanges(): List<BufferedRange> = consumedRangesSorted().map { toBufferedRange(it) }

    /** b75.n(range): one range's projection. */
    fun toBufferedRange(range: ConsumedRange): BufferedRange = BufferedRange(
        format_id = formatId,
        start_time_ms = range.startTimeMs,
        duration_ms = range.durationMs,
        start_segment_index = clampToInt(range.startSeq),
        end_segment_index = clampToInt(range.endSeq),
        time_range = TimeRange(
            start = range.startTimeMs,
            duration = range.durationMs,
            timescale = 1000,
        ),
    )

    companion object {
        /**
         * b75.o(long): clamp to Int range. Overflow maps to
         * `com.google.protobuf.h0.READ_DONE` in the decompile; that
         * constant's class is outside the filtered set, and the only
         * value consistent with the `j > Int.MAX_VALUE` branch is
         * Int.MAX_VALUE itself, so overflow clamps to Int.MAX_VALUE
         * (documented interpretation - see docs/EXTRACTOR-IMPL.md).
         * Underflow maps to Int.MIN_VALUE, as written in b75.java.
         */
        fun clampToInt(value: Long): Int = when {
            value > Int.MAX_VALUE.toLong() -> Int.MAX_VALUE
            value < Int.MIN_VALUE.toLong() -> Int.MIN_VALUE
            else -> value.toInt()
        }
    }
}

// ---------------------------------------------------------------------
// xrb - parser + session state
// ---------------------------------------------------------------------

/**
 * Callback interface mirroring `xrb.a`. The original's `d(NextRequestPolicy)`
 * has no counterpart here: the policy is folded into stored state
 * (playbackCookie / backoffTimeMs) and consumed from there, exactly as
 * the original helper does (its `d()` is an empty stub).
 */
interface UmpSessionCallback {
    /** xrb.a.a: a handler failed; receives the wrapped exception (see dispatch). */
    fun onError(e: UmpException)

    /** xrb.a.b: a SabrRedirect was stored. */
    fun onRedirect(url: String)

    /** xrb.a.c: a block was promoted for this format (end-of-media). */
    fun onFormatReady(format: FormatState)

    /** xrb.a.e: the full format list after a FormatInitializationMetadata part. */
    fun onFormatsChanged(formats: List<FormatState>)
}

/**
 * Port of `o.xrb`: the UMP part dispatcher plus all session state.
 * Field letters of the original are noted per property.
 */
class UmpSessionState(var callback: UmpSessionCallback? = null) {

    /** a: formats by key "itag;last_modified", insertion-ordered. */
    val formats = LinkedHashMap<String, FormatState>()

    /** b: pending header map, header_id to format key. */
    val pendingHeader = HashMap<Int, String>()

    /**
     * c: sequence numbers consulted by the F() dedup check in the
     * part-20 handler. DEAD IN THE ORIGINAL: no writer to this map
     * exists in xrb.java (EXTRACTOR-RE.md section 7.6), so the F()
     * branch never fires there; the map and the check are kept for
     * fidelity.
     */
    val seenSeqCheck = HashMap<FormatId, MutableSet<Long>>()

    /** d: registered SABR contexts by type. */
    val contexts = HashMap<Int, SabrContextUpdate>()

    /** e: active (send-by-default) context types. */
    val activeContextTypes = HashSet<Int>()

    /** f in the original is the callback (constructor property here). */

    /** g: protectCode from StreamProtectionStatus; -1 until one arrives. */
    var protectCode: Int = -1

    /** h: last SabrRedirect url. */
    var redirectUrl: String? = null

    /** i: last NextRequestPolicy playback_cookie (whole object). */
    var playbackCookie: PlaybackCookie? = null

    /** j: backoff_time_ms from the last NextRequestPolicy that carried one. */
    var backoffTimeMs: Int = 0

    /** k: the video format's end_time_ms when > 0 (written in E(); no reader in xrb.java). */
    var videoEndTimeMs: Long = 0

    /** xrb.i(formatId): the format key. */
    fun formatKey(formatId: FormatId): String = "${formatId.itag};${formatId.last_modified}"

    /** xrb.j: snapshot list of all formats. */
    fun formatsList(): List<FormatState> = ArrayList(formats.values)

    /** xrb.F: the (dead-in-original) seen-sequence check against map c. */
    fun seenSeqCheck(formatId: FormatId, seq: Long?): Boolean {
        if (seq == null) return false
        val set = seenSeqCheck[formatId] ?: return false
        return set.contains(seq)
    }

    /** xrb.f: whether the format already has a pending block with this sequence. */
    fun hasPendingSeq(format: FormatState, seq: Long): Boolean = format.hasPendingSeq(seq.toInt())

    /** xrb.a(): streamer-context projection - contexts whose type is active. */
    fun sabrContextsForRequest(): List<StreamerContext.SabrContext> {
        val out = ArrayList<StreamerContext.SabrContext>()
        for (update in contexts.values) {
            val type = update.type
            if (type != null && activeContextTypes.contains(type)) {
                out.add(StreamerContext.SabrContext(type = type, value = update.value))
            }
        }
        return out
    }

    /** xrb.b(): context types that are registered but NOT active. */
    fun unsentSabrContextTypes(): List<Int> {
        val out = ArrayList<Int>()
        for (update in contexts.values) {
            val type = update.type
            if (type != null && !activeContextTypes.contains(type)) out.add(type)
        }
        return out
    }

    /** xrb.c() = d(false): per-response reset; consumed ranges and contexts survive. */
    fun resetForNextResponse() = reset(full = false)

    /** d(true): additionally drops contexts, active types and consumed ranges. */
    fun fullReset() = reset(full = true)

    /** xrb.d(z). */
    fun reset(full: Boolean) {
        protectCode = -1
        redirectUrl = null
        playbackCookie = null
        pendingHeader.clear()
        backoffTimeMs = 0
        for (format in formats.values) format.clearForReset(full)
        if (full) {
            contexts.clear()
            activeContextTypes.clear()
        }
    }

    /** xrb.g: wrap a handler exception (UmpException passes through; anything else becomes -5). */
    fun wrap(e: Exception): UmpException =
        if (e is UmpException) e else UmpException(-5, e)

    /** xrb.E: create the FormatState for a FormatInitializationMetadata (first wins). */
    fun registerFormat(metadata: FormatInitializationMetadata) {
        val formatId = metadata.format_id ?: return
        val key = formatKey(formatId)
        if (formats.containsKey(key)) return
        val state = FormatState(metadata)
        formats[key] = state
        if (state.isVideo() && state.endTimeMs > 0) {
            videoEndTimeMs = state.endTimeMs
        }
    }

    /**
     * xrb.y(part): the part-type dispatch (11 ids; anything else is
     * ignored). Handler exceptions go through xrb.p semantics: the
     * callback receives wrap(e) via onError, then the ORIGINAL exception
     * is rethrown.
     */
    fun dispatch(part: UmpPart) {
        val payload = part.payload
        try {
            when (part.type) {
                20 -> onMediaHeader(payload)
                21 -> onMediaData(payload)
                22 -> onEndOfMedia(payload)
                35 -> onNextRequestPolicy(payload)
                42 -> onFormatInit(payload)
                43 -> onRedirect(payload)
                44 -> onSabrError(payload)
                57 -> onContextUpdate(payload)
                58 -> onProtectionStatus(payload)
                59 -> onContextSendingPolicy(payload)
                67 -> onSnackbar(payload)
                else -> Unit // logged "Unknown part type" in the original; ignored here
            }
        } catch (e: Exception) {
            callback?.onError(wrap(e))
            throw e
        }
    }

    /** w(): MediaHeader to pending media block, with the two-level dedup. */
    private fun onMediaHeader(payload: ByteArray) {
        val header = MediaHeader.decode(payload)
        val formatId = header.format_id ?: return
        val headerId = header.header_id ?: return
        val key = formatKey(formatId)
        val format = formats[key] ?: return
        pendingHeader[headerId] = key
        val seq = header.sequence_number
        val duplicate = seq != null &&
            (hasPendingSeq(format, seq) || seenSeqCheck(formatId, seq))
        if (!duplicate) {
            format.registerBlock(headerId, MediaBlock.fromHeader(header))
        }
    }

    /** v(): raw media data - byte 0 is the header id, the rest is media bytes (o.b71). */
    private fun onMediaData(payload: ByteArray) {
        val headerId = payload[0].toInt() and 0xFF
        val key = pendingHeader[headerId] ?: return
        val format = formats[key] ?: return
        val block = format.pendingBlock(headerId) ?: return
        block.append(payload.copyOfRange(1, payload.size))
    }

    /** s(): end-of-media - promote the block, set the anchor, fire onFormatReady. */
    private fun onEndOfMedia(payload: ByteArray) {
        val headerId = payload[0].toInt() and 0xFF
        val key = pendingHeader.remove(headerId)
        val format = key?.let { formats[it] } ?: return
        val block = format.pendingBlock(headerId)
        format.promote(headerId)
        if (block != null && format.anchorSeq == 0L) {
            format.anchorSeq = block.sequenceNumber
        }
        callback?.onFormatReady(format)
    }

    /** x(): NextRequestPolicy - cookie stored wholesale; backoff only if non-null. No callback. */
    private fun onNextRequestPolicy(payload: ByteArray) {
        val policy = NextRequestPolicy.decode(payload)
        playbackCookie = policy.playback_cookie
        policy.backoff_time_ms?.let { backoffTimeMs = it }
    }

    /** u(): FormatInitializationMetadata - create the format (first wins), then notify the full list. */
    private fun onFormatInit(payload: ByteArray) {
        val metadata = FormatInitializationMetadata.decode(payload)
        registerFormat(metadata)
        callback?.onFormatsChanged(formatsList())
    }

    /** z(): SabrRedirect - empty url is a -2 error; else store + notify. */
    private fun onRedirect(payload: ByteArray) {
        val redirect = SabrRedirect.decode(payload)
        val url = redirect.url
        if (url.isNullOrEmpty()) throw UmpException(-2, "redirect url is empty")
        redirectUrl = url
        callback?.onRedirect(url)
    }

    /** t(): SabrError - always throws -1 with "[code] type". */
    private fun onSabrError(payload: ByteArray) {
        val error = SabrError.decode(payload)
        throw UmpException(-1, "[${error.code}] ${error.type}")
    }

    /** B(): SabrContextUpdate - register/update per write policy and send-by-default. */
    private fun onContextUpdate(payload: ByteArray) {
        val update = SabrContextUpdate.decode(payload)
        val type = update.type ?: return
        if (update.value == null) return
        val writePolicy = update.write_policy ?: return
        if (writePolicy == SabrContextUpdateWritePolicy.SABR_CONTEXT_WRITE_POLICY_KEEP_EXISTING &&
            contexts.containsKey(type)
        ) {
            return
        }
        contexts[type] = update
        if (update.send_by_default == true) {
            activeContextTypes.add(type)
        }
    }

    /** D(): StreamProtectionStatus - store the protect code. */
    private fun onProtectionStatus(payload: ByteArray) {
        val status = StreamProtectionStatus.decode(payload)
        protectCode = status.status!!
    }

    /** A(): SabrContextSendingPolicy - apply start/stop/discard to the context sets. */
    private fun onContextSendingPolicy(payload: ByteArray) {
        val policy = SabrContextSendingPolicy.decode(payload)
        for (type in policy.start_policy) activeContextTypes.add(type)
        for (type in policy.stop_policy) activeContextTypes.remove(type)
        for (type in policy.discard_policy) contexts.remove(type)
    }

    /** C(): SnackbarMessage - log-only in the original; decoded, then a no-op. */
    private fun onSnackbar(payload: ByteArray) {
        SnackbarMessage.decode(payload)
    }
}

// ---------------------------------------------------------------------
// xi9 - immutable parsed-response summary
// ---------------------------------------------------------------------

/**
 * Port of `o.xi9`: a snapshot of the session state taken after one
 * response parse (built by the request helper). Method letters of the
 * original are noted per member.
 */
class UmpResponseSummary(
    val formats: List<FormatState>,       // a / b()
    val protectCode: Int,                  // b / c()
    val redirectUrl: String?,              // c
    val playbackCookie: PlaybackCookie?,   // d
) {
    /** xi9.h (lazy e in the original): a redirect url is present and non-empty. */
    val hasRedirect: Boolean
        get() = !redirectUrl.isNullOrEmpty()

    /**
     * xi9.e: the primary format - the first video format, else the LAST
     * list element. (On an empty list the original throws via its list
     * helper; this port returns null and [isEmpty] covers that case.)
     */
    fun primaryFormat(): FormatState? =
        formats.firstOrNull { it.isVideo() } ?: formats.lastOrNull()

    /** xi9.d: the primary format's pending blocks, sorted by sequence. */
    fun pendingOfPrimary(): List<MediaBlock> = primaryFormat()?.pendingSorted() ?: emptyList()

    /** xi9.f: the helper's empty-response test. */
    fun isEmpty(): Boolean = formats.isEmpty() || pendingOfPrimary().isEmpty()

    /** xi9.g: the primary format has its last sequence pending. */
    fun hasLastSequence(): Boolean = primaryFormat()?.hasLastSequence() ?: false

    /** The primary format's end_time_ms (b75.b of xi9.e), 0 when there is no format. */
    fun primaryEndTimeMs(): Long = primaryFormat()?.endTimeMs ?: 0L
}
