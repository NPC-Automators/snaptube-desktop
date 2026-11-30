package com.snaptube.desktop.engine

import com.snaptube.desktop.data.AppPaths
import com.snaptube.desktop.util.AppInfo
import com.snaptube.desktop.util.FormatUtils
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.io.File
import java.net.HttpURLConnection
import java.net.URI
import java.net.URLDecoder
import java.nio.charset.StandardCharsets

@Serializable
data class DeepLinkPayload(
    val action: String = "share", // "share" | "download" | "play" | "focus"
    val url: String = "",
    val title: String = "",
    val mode: String = "sheet",
    val preset: String = "720p",
    val audioOnly: Boolean = false,
    val privateToVault: Boolean = false,
    val referer: String = ""
)

@Serializable
data class BridgeMetadataFile(
    val port: Int,
    val pid: Long,
    val startedAt: Long,
    val appVersion: String = AppInfo.VERSION,
    val executablePath: String = ""
)

object DeepLinkRouter {
    fun parseArgs(args: Array<String>): DeepLinkPayload? {
        val candidate = args.firstOrNull { arg ->
            arg.isNotBlank() && !arg.startsWith("--") && !arg.startsWith("-")
        }?.trim() ?: return null
        return parseInput(candidate)
    }

    fun parseInput(rawInput: String): DeepLinkPayload? {
        val trimmed = rawInput.trim()
        if (trimmed.isEmpty()) return null

        if (trimmed.startsWith("snaptube://", ignoreCase = true)) {
            val uri = runCatching { URI(trimmed) }.getOrNull() ?: return null
            val hostAction = (uri.host?.takeIf { it.isNotBlank() }
                ?: uri.rawAuthority?.substringBefore('?')
                ?: uri.path?.trim('/'))
                ?.lowercase()
                .orEmpty()
                .ifBlank { "share" }
            val query = parseQueryParams(uri.rawQuery.orEmpty())
            val rawTargetUrl = query["url"]?.trim().orEmpty()
            val normalizedUrl = if (rawTargetUrl.isNotBlank()) FormatUtils.normalizeUrl(rawTargetUrl) else ""

            return when (hostAction) {
                "focus", "open" -> DeepLinkPayload(action = "focus")
                "play" -> {
                    if (normalizedUrl.isBlank()) return DeepLinkPayload(action = "focus")
                    val audio = query["audioOnly"]?.let { it == "1" || it.equals("true", true) } ?: false
                    DeepLinkPayload(
                        action = "play",
                        url = normalizedUrl,
                        title = query["title"].orEmpty(),
                        mode = if (audio) "play_audio" else "play",
                        audioOnly = audio,
                        referer = query["referer"].orEmpty()
                    )
                }
                "download" -> {
                    if (normalizedUrl.isBlank()) return null
                    val preset = query["preset"]?.takeIf { it.isNotBlank() } ?: "720p"
                    val vault = query["vault"]?.let { it == "1" || it.equals("true", true) } ?: false
                    DeepLinkPayload(
                        action = "download",
                        url = normalizedUrl,
                        title = query["title"].orEmpty(),
                        mode = "quick_$preset",
                        preset = preset,
                        privateToVault = vault,
                        referer = query["referer"].orEmpty()
                    )
                }
                else -> {
                    if (normalizedUrl.isBlank()) return DeepLinkPayload(action = "focus")
                    val mode = query["mode"]?.takeIf { it.isNotBlank() } ?: "sheet"
                    val vault = query["vault"]?.let { it == "1" || it.equals("true", true) } ?: false
                    DeepLinkPayload(
                        action = "share",
                        url = normalizedUrl,
                        title = query["title"].orEmpty(),
                        mode = mode,
                        preset = query["preset"]?.takeIf { it.isNotBlank() } ?: "720p",
                        audioOnly = mode == "play_audio",
                        privateToVault = vault,
                        referer = query["referer"].orEmpty()
                    )
                }
            }
        }

        if (FormatUtils.looksLikeMediaUrl(trimmed)) {
            return DeepLinkPayload(
                action = "share",
                url = FormatUtils.normalizeUrl(trimmed),
                mode = "sheet"
            )
        }
        return null
    }

    private fun parseQueryParams(rawQuery: String): Map<String, String> {
        if (rawQuery.isBlank()) return emptyMap()
        val result = LinkedHashMap<String, String>()
        for (pair in rawQuery.split('&')) {
            if (pair.isBlank()) continue
            val idx = pair.indexOf('=')
            val key = if (idx >= 0) decodeComponent(pair.substring(0, idx)) else decodeComponent(pair)
            val value = if (idx >= 0) decodeComponent(pair.substring(idx + 1)) else ""
            if (key.isNotEmpty()) {
                result[key] = value
            }
        }
        return result
    }

    private fun decodeComponent(value: String): String {
        return runCatching {
            URLDecoder.decode(value, StandardCharsets.UTF_8)
        }.getOrDefault(value)
    }
}

object BridgeClient {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    fun readBridgePort(bridgeFile: File = File(AppPaths.appDataDir, "bridge.json")): Int? {
        if (!bridgeFile.isFile) return null
        return runCatching {
            val meta = json.decodeFromString<BridgeMetadataFile>(bridgeFile.readText())
            meta.port.takeIf { it in 1024..65535 }
        }.getOrNull()
    }

    fun tryForwardToRunningInstance(
        payload: DeepLinkPayload?,
        bridgeFile: File = File(AppPaths.appDataDir, "bridge.json"),
        fallbackPort: Int = BrowserBridgeServer.DEFAULT_PORT
    ): Boolean {
        val candidatePorts = listOfNotNull(readBridgePort(bridgeFile), fallbackPort).distinct()
        for (port in candidatePorts) {
            if (sendToPort(port, payload)) {
                return true
            }
        }
        return false
    }

    private fun sendToPort(port: Int, payload: DeepLinkPayload?): Boolean {
        return runCatching {
            val endpoint: String
            val bodyJson: String
            if (payload == null || payload.action == "focus") {
                endpoint = "http://127.0.0.1:$port/api/focus"
                bodyJson = "{}"
            } else {
                endpoint = "http://127.0.0.1:$port/api/share"
                val shareReq = BridgeShareRequest(
                    url = payload.url,
                    title = payload.title,
                    mode = payload.mode,
                    privateToVault = payload.privateToVault,
                    referer = payload.referer
                )
                bodyJson = json.encodeToString(shareReq)
            }
            val conn = (URI(endpoint).toURL().openConnection() as HttpURLConnection).apply {
                requestMethod = "POST"
                connectTimeout = 700
                readTimeout = 1500
                doOutput = true
                setRequestProperty("Content-Type", "application/json; charset=utf-8")
                setRequestProperty("X-Snaptube-Client", "desktop-cli")
            }
            conn.outputStream.use { it.write(bodyJson.toByteArray(StandardCharsets.UTF_8)) }
            val code = conn.responseCode
            conn.disconnect()
            code in 200..299
        }.getOrDefault(false)
    }
}
