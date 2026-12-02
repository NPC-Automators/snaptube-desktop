package com.snaptube.desktop.engine

import java.io.IOException

/**
 * A worker's ASSIGNED range (EXTRACTOR-RE §4.1). Progress is not tracked
 * here — it lives in [DownloadSections]; [remaining] is therefore the whole
 * assigned length, matching the pure-scheduler port's model.
 */
data class WorkerRange(val start: Long, val length: Long) {
    val end: Long get() = start + length
    val remaining: Long get() = length
}

/** One scheduling decision produced by [MtScheduler.plan]. */
sealed interface PlanAction {
    /** Launch a new worker on the whole of [start, start + length). */
    data class StartWorker(val start: Long, val length: Long) : PlanAction

    /** Shrink the existing worker at [workerIndex] (index into the workers list given to `plan`) to [newLength]. */
    data class ResizeWorker(val workerIndex: Int, val newLength: Long) : PlanAction
}

/**
 * Pure scheduling logic — a port of `Dispatcher.B()` in
 * `com.wandoujia.mtdownload` (EXTRACTOR-RE §4.1). No IO, no state.
 *
 * There is no fixed segment size: scheduling is dynamic split-of-largest.
 */
object MtScheduler {

    /** Floor for the split chunk size, from `Dispatcher.B()`: 32 KiB. */
    const val MIN_CHUNK: Long = 32_768L

    /**
     * The still-unclaimed ranges of `[0, total)`: the full range minus all
     * downloaded [sections] minus every worker's assigned range, sorted.
     */
    fun remainingGaps(
        total: Long,
        sections: DownloadSections,
        workers: List<WorkerRange>
    ): List<DownloadSection> {
        if (total <= 0) return emptyList()
        val covered = DownloadSections()
        for (section in sections.sections()) clampTo(section, total)?.let { covered.insert(it) }
        for (worker in workers) clampTo(DownloadSection(worker.start, worker.length), total)?.let { covered.insert(it) }
        val gaps = mutableListOf<DownloadSection>()
        var cursor = 0L
        for (section in covered.sections()) {
            if (section.start > cursor) gaps += DownloadSection(cursor, section.start - cursor)
            if (section.end > cursor) cursor = section.end
        }
        if (cursor < total) gaps += DownloadSection(cursor, total - cursor)
        return gaps
    }

    /**
     * Decide what to launch/resize, per EXTRACTOR-RE §4.1 step-by-step:
     *
     * 1. Free slots = `softLimit - workers.size`. Fill up to
     *    `min(freeSlots, gapCount)` slots by launching the **smallest gaps
     *    first**, each whole and unsplit.
     * 2. If slots still remain, split the worker with the largest remaining
     *    tail. Chunk = `max(remaining / (freeSlots + 1) + 1, 32768)` where
     *    freeSlots is the count left after step 1 (divisor = free slots + 1).
     *    When [streamingCap] > 0 the chunk is additionally capped at
     *    [streamingCap], and a worker longer than the cap is not split.
     *    The first slice resizes the existing worker in place
     *    ([PlanAction.ResizeWorker]); subsequent slices are new workers
     *    ([PlanAction.StartWorker]) in chunk steps, bounded by the slots left.
     */
    fun plan(
        total: Long,
        sections: DownloadSections,
        workers: List<WorkerRange>,
        softLimit: Int,
        streamingCap: Long = 0
    ): List<PlanAction> {
        val actions = mutableListOf<PlanAction>()
        var freeSlots = softLimit - workers.size
        if (freeSlots <= 0) return actions

        // Step 1: smallest gaps first, whole.
        val gaps = remainingGaps(total, sections, workers)
        var launched = 0
        for (gap in gaps.sortedBy { it.length }) {
            if (launched >= freeSlots) break
            actions += PlanAction.StartWorker(gap.start, gap.length)
            launched++
        }
        freeSlots -= launched
        if (freeSlots <= 0) return actions

        // Step 2: split the worker with the largest remaining tail.
        val candidates = workers.indices.filter { i ->
            streamingCap <= 0 || workers[i].length <= streamingCap
        }
        if (candidates.isEmpty()) return actions
        val workerIndex = candidates.maxByOrNull { workers[it].length } ?: return actions
        val worker = workers[workerIndex]
        val remaining = worker.remaining
        var chunk = maxOf(remaining / (freeSlots + 1) + 1, MIN_CHUNK)
        if (streamingCap > 0) chunk = minOf(chunk, streamingCap)
        if (chunk >= remaining) return actions // nothing can be sliced off

        actions += PlanAction.ResizeWorker(workerIndex, chunk)
        var offset = chunk
        var slotsLeft = freeSlots
        while (offset < remaining && slotsLeft > 0) {
            val slice = minOf(chunk, remaining - offset)
            actions += PlanAction.StartWorker(worker.start + offset, slice)
            offset += slice
            slotsLeft--
        }
        return actions
    }

    private fun clampTo(section: DownloadSection, total: Long): DownloadSection? {
        val start = maxOf(section.start, 0L)
        val end = minOf(section.end, total)
        return if (end > start) DownloadSection(start, end - start) else null
    }
}

/**
 * The dispatcher's health score `t` (EXTRACTOR-RE §4.1): an error-adaptive
 * throttle on the soft worker limit. There is no per-request retry loop in
 * the original — failed ranges are rescheduled by the scheduler, throttled
 * by this score.
 *
 * Penalties: finalStatus 498 → −5, 495 → −1, anything else → −10.
 * Recovery: a worker completion → +10; a 10 s progress window that elapsed
 * with progress → +2, and rescheduling is advised once the score reaches 10.
 */
class HealthScore(initialScore: Int = 0) {

    var score: Int = initialScore

    fun onError(finalStatus: Int) {
        score += when (finalStatus) {
            498 -> -5
            495 -> -1
            else -> -10
        }
    }

    fun onWorkerComplete() {
        score += 10
    }

    /**
     * Called when a progress window may have elapsed. Adds +2 when a full
     * [WINDOW_MS] window elapsed with progress. Returns whether a reschedule
     * is advised (score >= 10), as in the original's progress callback.
     */
    fun onProgressWindow(elapsedMs: Long, hadProgress: Boolean): Boolean {
        if (elapsedMs >= WINDOW_MS && hadProgress) score += 2
        return score >= RESCHEDULE_THRESHOLD
    }

    /**
     * Soft worker limit for a hard limit: starts at [hardLimit]; every full
     * −10 in the score decrements it by 1, every +10 increments it by 1.
     * Implemented as `hardLimit + score / 10` (Kotlin's truncating division
     * counts exactly the full tens on both sides of zero), clamped to
     * `[0, hardLimit]`.
     */
    fun softLimit(hardLimit: Int): Int {
        if (hardLimit <= 0) return 0
        return (hardLimit + score / 10).coerceIn(0, hardLimit)
    }

    companion object {
        const val WINDOW_MS: Long = 10_000L
        const val RESCHEDULE_THRESHOLD: Int = 10
    }
}

/**
 * Port of `mtdownload/impl/StopRequestException.java` (EXTRACTOR-RE §4.1):
 * an [IOException] carrying a single `finalStatus` code.
 */
class StopRequestException(
    val finalStatus: Int,
    message: String? = null,
    cause: Throwable? = null
) : IOException(message, cause) {

    companion object {
        /**
         * The original's `throwUnhandledHttpError` mapping: HTTP 400..599 →
         * code preserved; 300..399 → 493; anything else → 494.
         */
        fun fromHttpCode(code: Int): StopRequestException = when (code) {
            in 400..599 -> StopRequestException(code, "HTTP $code")
            in 300..399 -> StopRequestException(493, "HTTP $code")
            else -> StopRequestException(494, "HTTP $code")
        }
    }
}
