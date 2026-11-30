package com.snaptube.desktop.util

import com.snaptube.desktop.model.SubtitleCue
import java.security.MessageDigest
import java.util.Locale
import kotlin.math.roundToInt

object FormatUtils {
    fun formatDuration(seconds: Long): String {
        if (seconds <= 0L) return "00:00"
        val hrs = seconds / 3600
        val mins = (seconds % 3600) / 60
        val secs = seconds % 60
        return if (hrs > 0) {
            String.format(Locale.US, "%d:%02d:%02d", hrs, mins, secs)
        } else {
            String.format(Locale.US, "%02d:%02d", mins, secs)
        }
    }

    fun parseClockToSec(clockText: String): Double {
        val parts = clockText.trim().split(":").mapNotNull { it.toDoubleOrNull() }
        return when (parts.size) {
            3 -> parts[0] * 3600.0 + parts[1] * 60.0 + parts[2]
            2 -> parts[0] * 60.0 + parts[1]
            1 -> parts[0]
            else -> 0.0
        }
    }

    fun formatBytes(bytes: Long): String {
        if (bytes <= 0L) return "—"
        val kb = bytes / 1024.0
        if (kb < 1024.0) return String.format(Locale.US, "%.0f KB", kb)
        val mb = kb / 1024.0
        if (mb < 1024.0) return String.format(Locale.US, "%.1f MB", mb)
        val gb = mb / 1024.0
        return String.format(Locale.US, "%.2f GB", gb)
    }

    fun formatViews(views: Long): String {
        if (views <= 0L) return ""
        return when {
            views >= 1_000_000_000L -> String.format(Locale.US, "%.1fB views", views / 1_000_000_000.0)
            views >= 1_000_000L -> String.format(Locale.US, "%.1fM views", views / 1_000_000.0)
            views >= 1_000L -> String.format(Locale.US, "%.1fK views", views / 1_000.0)
            else -> "$views views"
        }
    }

    fun formatSpeedLimit(kbps: Int): String {
        if (kbps <= 0) return "Unlimited"
        return if (kbps >= 1024) {
            String.format(Locale.US, "%.1f MB/s", kbps / 1024.0)
        } else {
            "$kbps KB/s"
        }
    }

    fun looksLikeMediaUrl(input: String): Boolean {
        val trimmed = input.trim()
        if (trimmed.isEmpty()) return false
        return trimmed.startsWith("http://", ignoreCase = true) ||
            trimmed.startsWith("https://", ignoreCase = true) ||
            trimmed.contains("youtu.be/", ignoreCase = true) ||
            trimmed.contains("youtube.com/", ignoreCase = true) ||
            trimmed.contains("instagram.com/", ignoreCase = true) ||
            trimmed.contains("facebook.com/", ignoreCase = true) ||
            trimmed.contains("fb.watch/", ignoreCase = true) ||
            trimmed.contains("tiktok.com/", ignoreCase = true) ||
            trimmed.contains("twitter.com/", ignoreCase = true) ||
            trimmed.contains("x.com/", ignoreCase = true) ||
            trimmed.contains("vimeo.com/", ignoreCase = true) ||
            trimmed.contains("soundcloud.com/", ignoreCase = true) ||
            trimmed.contains("dailymotion.com/", ignoreCase = true)
    }

    fun normalizeUrl(input: String): String {
        val trimmed = input.trim()
        return if (!trimmed.startsWith("http://", ignoreCase = true) &&
            !trimmed.startsWith("https://", ignoreCase = true)
        ) {
            "https://$trimmed"
        } else {
            trimmed
        }
    }

    fun sanitizeFileName(name: String): String {
        val cleaned = name.replace(Regex("[\\\\/:*?\"<>|\\p{Cntrl}]"), "_")
            .trim()
            .take(160)
        return cleaned.ifEmpty { "snaptube_media_${System.currentTimeMillis()}" }
    }

    fun sha256(text: String): String {
        val digest = MessageDigest.getInstance("SHA-256").digest(text.toByteArray(Charsets.UTF_8))
        return digest.joinToString("") { "%02x".format(it) }
    }

    fun percentText(progress: Float): String {
        return "${(progress.coerceIn(0f, 1f) * 100f).roundToInt()}%"
    }

    private val timeSpanRegex = Regex(
        """(\d{1,2}:)?(\d{1,2}):(\d{2})[.,](\d{1,3})\s*-->\s*(\d{1,2}:)?(\d{1,2}):(\d{2})[.,](\d{1,3})"""
    )

    fun parseSubtitleCues(rawContent: String): List<SubtitleCue> {
        if (rawContent.isBlank()) return emptyList()
        val lines = rawContent.replace("\r\n", "\n").split("\n")
        val cues = mutableListOf<SubtitleCue>()
        var i = 0
        while (i < lines.size) {
            val line = lines[i].trim()
            val match = timeSpanRegex.find(line)
            if (match != null) {
                val startSec = parseTimestampSec(
                    match.groupValues[1],
                    match.groupValues[2],
                    match.groupValues[3],
                    match.groupValues[4]
                )
                val endSec = parseTimestampSec(
                    match.groupValues[5],
                    match.groupValues[6],
                    match.groupValues[7],
                    match.groupValues[8]
                )
                i++
                val textLines = mutableListOf<String>()
                while (i < lines.size && lines[i].isNotBlank()) {
                    val cleaned = lines[i]
                        .replace(Regex("<[^>]+>"), "")
                        .trim()
                    if (cleaned.isNotEmpty()) textLines.add(cleaned)
                    i++
                }
                val text = textLines.joinToString(" ").trim()
                if (text.isNotEmpty()) {
                    cues.add(SubtitleCue(startSec, endSec, text))
                }
            } else {
                i++
            }
        }
        return cues
    }

    private fun parseTimestampSec(hrPart: String, minPart: String, secPart: String, msPart: String): Double {
        val h = hrPart.removeSuffix(":").toIntOrNull() ?: 0
        val m = minPart.toIntOrNull() ?: 0
        val s = secPart.toIntOrNull() ?: 0
        val ms = msPart.padEnd(3, '0').take(3).toIntOrNull() ?: 0
        return h * 3600.0 + m * 60.0 + s + ms / 1000.0
    }
}
