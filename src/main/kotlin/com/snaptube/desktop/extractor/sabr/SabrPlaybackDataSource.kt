package com.snaptube.desktop.extractor.sabr

import com.snaptube.desktop.extractor.YouTubeCodecTable
import com.snaptube.desktop.extractor.sabr.wire.DataSourceInfo
import com.snaptube.desktop.extractor.sabr.wire.FormatId
import com.snaptube.desktop.extractor.sabr.wire.StreamInfo
import com.snaptube.desktop.extractor.sabr.wire.StreamType
import com.snaptube.desktop.model.MediaKind
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * Wave K4c - SABR playback data source (faithful port of
 * `com.snaptube.extractor.pluginlib.datasource.impl.SabrPlaybackDataSource`,
 * EXTRACTOR-RE.md sections 5.3, 7.4 and 7.5).
 *
 * The original implements the plugin's own byte-serialised data-source
 * interface (not ExoPlayer's DataSource - section 5.3 correction); this
 * desktop port keeps the same shape as plain Kotlin methods:
 * [open] / [read] / [getPosition] / [getContentLength] / [close], plus
 * the desktop-only [downloadTo] convenience.
 *
 * Threading: the original is blocking-queue based and so is this port -
 * [read] blocks the calling thread on the queue poll. Callers run it on
 * a background dispatcher ([downloadTo] uses Dispatchers.IO). The
 * [UmpRequestHelper] session runs as a coroutine in the supplied
 * [scope]; its listener callbacks (the producer side) fire on that
 * coroutine.
 *
 * Desktop testability choice (documented in docs/K4C-NOTES.md): the
 * original's queue poll timeout is a hard-coded 20 s; here it is the
 * constructor parameter [readTimeoutMs], defaulting to the original's
 * 20_000 ms.
 */

/** Port of the nested `SabrPlaybackDataSource.c` (ErrorInfo). */
data class ErrorInfo(
    val originalErrorCode: String? = null,
    val requestRound: Int? = null,
    val protectCode: Int? = null,
    val waitTimeMs: Long? = null,
)

/**
 * Port of the nested `SabrPlaybackTerminalException`: the terminal
 * error of a SABR session, rethrown as-is by [SabrPlaybackDataSource.read].
 * The original requires non-null message/info; this port allows a null
 * [errorInfo] for symmetry with the task contract (the conversion from
 * [UmpException] always supplies one).
 */
class SabrPlaybackTerminalException(
    val errorCode: String,
    val errorMessage: String?,
    val errorInfo: ErrorInfo? = null,
) : IOException(errorMessage)

private val REQUEST_ROUND_REGEX = Regex("""requestRound=(\d+)""")
private val PROTECT_CODE_REGEX = Regex("""protectCode\s*=\s*(\d+)""")
private val WAIT_TIME_REGEX = Regex("""waitTime=(\d+)ms""")

/**
 * Port of `SabrPlaybackDataSource.d(UmpException)`: convert a helper
 * error into the terminal exception, extracting requestRound /
 * protectCode / waitTimeMs diagnostics out of the message with the
 * original's three static regexes.
 */
fun UmpException.toSabrTerminalException(): SabrPlaybackTerminalException {
    val info = ErrorInfo(
        originalErrorCode = errorCode.toString(),
        requestRound = REQUEST_ROUND_REGEX.find(message ?: "")?.groupValues?.get(1)?.toIntOrNull(),
        protectCode = PROTECT_CODE_REGEX.find(message ?: "")?.groupValues?.get(1)?.toIntOrNull(),
        waitTimeMs = WAIT_TIME_REGEX.find(message ?: "")?.groupValues?.get(1)?.toLongOrNull(),
    )
    return SabrPlaybackTerminalException(
        errorCode = errorCode.toString(),
        errorMessage = message ?: "SABR playback terminal error",
        errorInfo = info,
    )
}

class SabrPlaybackDataSource(
    private val transport: SabrTransport,
    private val poTokenCallback: SabrPoTokenCallback? = null,
    private val scope: CoroutineScope,
    private val readTimeoutMs: Long = 20_000,
) : UmpRequestListener {

    /** One queue slot (the original's nested `DataBlock(data, isEnd, exception)`). */
    private sealed interface DataQueueItem {
        class Block(val block: MediaBlock) : DataQueueItem
        class Error(val error: Throwable) : DataQueueItem
        object End : DataQueueItem
    }

    // Original field letters are noted per property.
    private var helper: UmpRequestHelper? = null // a
    private val queue = ArrayBlockingQueue<DataQueueItem>(10) // b
    private var currentBlock: MediaBlock? = null // c
    private var positionInBlock: Long = 0 // d (= getPosition())
    private var reader: MediaBlockReader? = null // e
    private var selectedItag: Int = 0 // f
    private val seenSequences = HashSet<Long>() // g

    @Volatile
    private var closed: Boolean = false // h
    private var pendingSeek: Long = 0 // i (DataParams.startPosition)

    // ------------------------------------------------------------------
    // Producer side (UmpRequestListener)
    // ------------------------------------------------------------------

    /**
     * Port of `b(b75)`: drop when closed or the format's itag is not the
     * selected one; else enqueue each pending block (sorted by
     * sequence) whose sequence number is not in the seen set, adding it
     * to the set as it is enqueued. Enqueue is the original's blocking
     * `put` - a full queue back-pressures the helper coroutine, exactly
     * as the original back-pressures its request thread.
     */
    override fun onFormatReady(state: FormatState) {
        val itag = state.formatId?.itag ?: return
        if (itag != selectedItag || closed) return
        for (block in state.pendingSorted()) {
            if (seenSequences.contains(block.sequenceNumber)) continue
            try {
                queue.put(DataQueueItem.Block(block))
                seenSequences.add(block.sequenceNumber)
            } catch (e: InterruptedException) {
                Thread.currentThread().interrupt()
                return
            }
        }
    }

    /**
     * Port of `a(UmpException)`: convert to the terminal exception and
     * enqueue it as an error item. A non-[UmpException] error (the K4b
     * helper only ever delivers normalised UmpExceptions; this is a
     * defensive path) is enqueued as-is and wrapped by [read].
     */
    override fun onError(e: Exception) {
        if (closed) return
        val item = if (e is UmpException) {
            DataQueueItem.Error(e.toSabrTerminalException())
        } else {
            DataQueueItem.Error(e)
        }
        try {
            queue.put(item)
        } catch (ie: InterruptedException) {
            Thread.currentThread().interrupt()
        }
    }

    /** Port of `onFinish()`: enqueue an end item. */
    override fun onFinish() {
        if (closed) return
        try {
            queue.put(DataQueueItem.End)
        } catch (e: InterruptedException) {
            Thread.currentThread().interrupt()
        }
    }

    // ------------------------------------------------------------------
    // Open / read / close
    // ------------------------------------------------------------------

    /**
     * Port of `u(DataParams)`: full reset, parse the SABR URL, gate the
     * itag on the codec table, build the selected format's [FormatId]
     * (audio slot iff the codec is audio, else the video slot - the
     * other slot stays null), construct and launch the request helper,
     * and return the stream infos.
     *
     * @throws IllegalArgumentException `parse SabrParams fail, ...` for
     *   a bad descriptor, or `unSupported <itag>` (the original's exact
     *   message) for an itag the codec table does not know.
     */
    suspend fun open(url: String, startPosition: Long = 0, startTimeMs: Long = 0): DataSourceInfo {
        reset()
        pendingSeek = startPosition
        val sabrUrl = SabrUrl(url)
        val itag = sabrUrl.itag()
        selectedItag = itag
        val codec = YouTubeCodecTable.forItag(itag)
            ?: throw IllegalArgumentException("unSupported " + itag)
        val isAudio = codec.kind == MediaKind.AUDIO

        // e(esb, isAudio): the single selected FormatId, placed in the
        // audio slot iff the codec is audio, else the video slot.
        val selectedFormatId = FormatId(
            itag = itag,
            last_modified = sabrUrl.lastModified(),
            xtags = sabrUrl.xtags(),
        )
        val videoFormatId = if (isAudio) null else selectedFormatId
        val audioFormatId = if (isAudio) selectedFormatId else null

        // l(esb, videoFmt, audioFmt, startTimeMs): the helper's 5th
        // constructor argument in the original is esb.g() - the initial
        // GVS PO token from the URL's pot= parameter (section 7.5).
        val newHelper = UmpRequestHelper(
            baseUrl = sabrUrl.baseUrl(),
            ustreamerConfigBase64 = sabrUrl.playConfig(),
            videoFormatId = videoFormatId,
            audioFormatId = audioFormatId,
            videoId = sabrUrl.videoId() ?: "",
            transport = transport,
            poTokenCallback = poTokenCallback,
            stickyResolution = 720,
            initialPoToken = sabrUrl.poToken() ?: "",
        )
        newHelper.listener = this
        newHelper.setStartTimeMs(startTimeMs)
        helper = newHelper
        scope.launch {
            try {
                newHelper.run()
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                // run() has already delivered its terminal outcome to the
                // listener (onError / onFinish) before rethrowing; the
                // rethrow is the coroutine-caller signal, which the data
                // source has consumed through the queue. Swallow it here
                // so the scope sees no unhandled exception.
            }
        }
        return dataSourceInfo(isAudio)
    }

    /** Port of `c(boolean)`: the DataSourceInfo for an open() call. */
    private fun dataSourceInfo(isAudio: Boolean): DataSourceInfo {
        val types = if (isAudio) {
            listOf(StreamType.AUDIO)
        } else {
            listOf(StreamType.VIDEO, StreamType.AUDIO)
        }
        return DataSourceInfo(
            streamInfos = types.map { type ->
                StreamInfo(
                    streamId = if (type == StreamType.VIDEO) "video" else "audio",
                    streamType = type,
                )
            },
            contentLength = 0,
        )
    }

    /**
     * Port of `read(byte[], int, int)`, section 5.3 exact:
     * length 0 returns 0; closed returns -1; with no current block the
     * queue is polled for [readTimeoutMs] - a timeout throws
     * `IOException("UMP data read timeout")`, an error item rethrows
     * its [SabrPlaybackTerminalException] as-is (any other throwable is
     * wrapped as `IOException("UMP request error", cause)`), an end
     * item returns -1. Otherwise the pending seek is applied (see
     * [applySeek]) and `min(remaining, length)` bytes are copied.
     *
     * Faithful quirk, as decompiled: the copy's own return value is
     * ignored and the requested minimum is returned and counted, and a
     * block whose reader has no remaining bytes is cleared and 0 is
     * returned (the next read polls the queue again).
     */
    fun read(buffer: ByteArray, offset: Int, length: Int): Int {
        if (length == 0) return 0
        if (closed) return -1
        try {
            if (currentBlock == null) {
                val item = queue.poll(readTimeoutMs, TimeUnit.MILLISECONDS)
                    ?: throw IOException("UMP data read timeout")
                when (item) {
                    is DataQueueItem.Error -> {
                        val error = item.error
                        if (error is SabrPlaybackTerminalException) throw error
                        throw IOException("UMP request error", error)
                    }
                    is DataQueueItem.End -> return -1
                    is DataQueueItem.Block -> {
                        currentBlock = item.block
                        positionInBlock = 0
                        reader = MediaBlockReader(item.block)
                    }
                }
            }
            val currentReader = reader
            if (currentReader != null) {
                if (currentReader.hasRemaining()) {
                    applySeek(currentReader)
                    val count = minOf(currentReader.remaining(), length.toLong()).toInt()
                    currentReader.read(buffer, offset, count)
                    positionInBlock += count.toLong()
                    if (!currentReader.hasRemaining()) clearCurrentBlock()
                    return count
                }
                clearCurrentBlock()
            }
            return 0
        } catch (e: InterruptedException) {
            Thread.currentThread().interrupt()
            if (closed) return -1
            throw IOException("UMP read interrupted", e)
        }
    }

    /**
     * Port of `q(ho6)`: apply the pending seek against the current
     * block. With block start `g` and content length `h`: a seek before
     * `g` throws; a seek inside the block skips `seek - g`; a seek at
     * or past the block end keeps the skip amount at `h` - the whole
     * block is skipped (the original's fall-through, quoted in section
     * 7.4). The pending seek is zeroed after applying.
     */
    private fun applySeek(blockReader: MediaBlockReader) {
        val seek = pendingSeek
        val block = currentBlock
        if (seek > 0 && block != null) {
            val start = block.startDataRange
            var skip = block.contentLength
            if (seek < start + block.contentLength) {
                if (seek < start) {
                    throw IOException("Seek position " + seek + " is before block start " + start)
                }
                skip = seek - start
            }
            blockReader.skip(skip)
            pendingSeek = 0
        }
    }

    /** Port of `m()`: drop the current block and its reader. */
    private fun clearCurrentBlock() {
        reader = null
        currentBlock = null
    }

    /** Port of `getPosition()`: bytes read in the current block. */
    fun getPosition(): Long = positionInBlock

    /** Port of `getContentLength()`: always 0. */
    fun getContentLength(): Long = 0

    /**
     * Port of `close()`: set closed, cancel the session, clear the
     * queue, offer an end item (so a blocked reader wakes to -1), and
     * zero the counters; the pending seek is zeroed in the original's
     * finally block. Idempotent, as in the original.
     */
    fun close() {
        if (closed) return
        closed = true
        try {
            helper?.cancel()
            helper = null
            queue.clear()
            currentBlock = null
            reader = null
            positionInBlock = 0
            queue.offer(DataQueueItem.End)
        } finally {
            pendingSeek = 0
        }
    }

    /** Port of `p()`: the full reset performed by open(). */
    private fun reset() {
        helper?.cancel()
        helper = null
        queue.clear()
        seenSequences.clear()
        currentBlock = null
        reader = null
        positionInBlock = 0
        closed = false
    }

    // ------------------------------------------------------------------
    // Desktop convenience
    // ------------------------------------------------------------------

    /**
     * Desktop convenience (no original counterpart): drain the data
     * source into [output] with a 64 KiB buffer, reporting cumulative
     * bytes to [onProgress], and [close] in a finally block. The
     * caller must have [open]ed the source first. Runs on
     * Dispatchers.IO because [read] blocks.
     */
    suspend fun downloadTo(output: File, onProgress: (Long) -> Unit = {}) {
        withContext(Dispatchers.IO) {
            try {
                FileOutputStream(output).use { out ->
                    val buffer = ByteArray(64 * 1024)
                    var total = 0L
                    while (true) {
                        val count = read(buffer, 0, buffer.size)
                        if (count == -1) break
                        if (count == 0) continue
                        out.write(buffer, 0, count)
                        total += count.toLong()
                        onProgress(total)
                    }
                }
            } finally {
                close()
            }
        }
    }
}
