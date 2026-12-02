package com.snaptube.desktop.engine

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.longOrNull

/**
 * One contiguous downloaded byte range: [start, start + length).
 * Port of `com.wandoujia.mtdownload`'s section model (EXTRACTOR-RE §4.1,
 * decompiled `c.java`): exactly two persisted fields, `start` and `length`.
 */
data class DownloadSection(val start: Long, val length: Long) {
    val end: Long get() = start + length
}

/**
 * Sorted, coalescing set of downloaded sections — the persisted resume state
 * of the mtdownload engine (EXTRACTOR-RE §4.1, `mtdownload/c.java`).
 *
 * Invariants: sections are kept sorted by start, never overlap, and never
 * touch (touching neighbours are merged on insert). Serialisation is a JSON
 * array of `{"start":..,"length":..}` objects only — no URL, no ETag, no
 * total size, no hash, exactly as in the original.
 */
class DownloadSections {

    private val list = mutableListOf<DownloadSection>()

    /** Merge-insert [section], coalescing overlapping/touching neighbours. */
    fun insert(section: DownloadSection) {
        if (section.length <= 0) return
        var start = section.start
        var end = section.end
        val it = list.listIterator()
        while (it.hasNext()) {
            val cur = it.next()
            if (cur.end < start || cur.start > end) continue // strictly before/after, no touch
            start = minOf(start, cur.start)
            end = maxOf(end, cur.end)
            it.remove()
        }
        val idx = list.indexOfFirst { it.start > start }
        val merged = DownloadSection(start, end - start)
        if (idx == -1) list.add(merged) else list.add(idx, merged)
    }

    /** Remove [section]'s range, splitting any section it cuts through the interior of. */
    fun subtract(section: DownloadSection) {
        if (section.length <= 0) return
        val result = ArrayList<DownloadSection>(list.size + 1)
        for (cur in list) {
            val overlapStart = maxOf(cur.start, section.start)
            val overlapEnd = minOf(cur.end, section.end)
            if (overlapStart >= overlapEnd) {
                result += cur
                continue
            }
            if (cur.start < overlapStart) {
                result += DownloadSection(cur.start, overlapStart - cur.start)
            }
            if (overlapEnd < cur.end) {
                result += DownloadSection(overlapEnd, cur.end - overlapEnd)
            }
        }
        list.clear()
        list.addAll(result)
    }

    /** All sections, sorted by start. */
    fun sections(): List<DownloadSection> = list.toList()

    /** Total downloaded bytes = Σ lengths. */
    fun totalDownloaded(): Long = list.sumOf { it.length }

    /** End offset of the last section (0 when empty). */
    fun lastSectionEnd(): Long = list.lastOrNull()?.end ?: 0L

    /**
     * Complete iff the sections coalesced into exactly one and cover at least
     * [total] bytes (the original's finish check, EXTRACTOR-RE §4.1).
     */
    fun isComplete(total: Long): Boolean =
        total > 0 && list.size == 1 && totalDownloaded() >= total

    /** `[{"start":..,"length":..},...]` — the original's bare-array format. */
    fun toJson(): String =
        list.joinToString(separator = ",", prefix = "[", postfix = "]") {
            """{"start":${it.start},"length":${it.length}}"""
        }

    companion object {
        /** Tolerant load: any malformed input yields an empty set. */
        fun fromJson(json: String): DownloadSections {
            val result = DownloadSections()
            val root = try {
                Json.parseToJsonElement(json)
            } catch (e: Exception) {
                return result
            }
            if (root !is JsonArray) return result
            for (element in root) {
                if (element !is JsonObject) continue
                val start = (element["start"] as? JsonPrimitive)?.longOrNull ?: continue
                val length = (element["length"] as? JsonPrimitive)?.longOrNull ?: continue
                result.insert(DownloadSection(start, length))
            }
            return result
        }
    }
}
