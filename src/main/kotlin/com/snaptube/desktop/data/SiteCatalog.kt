package com.snaptube.desktop.data

import com.snaptube.desktop.model.SiteEntry
import com.snaptube.desktop.model.SniffedMediaLink
import java.net.URI

object SiteCatalog {
    val featuredPlatforms: List<SiteEntry> = listOf(
        SiteEntry(
            id = "youtube",
            title = "YouTube",
            url = "https://www.youtube.com/",
            domain = "youtube.com",
            category = "Video",
            accentHex = 0xFFFF0000L,
            description = "HD/4K videos, Shorts, playlists & MP3 music",
            featured = true
        ),
        SiteEntry(
            id = "instagram",
            title = "Instagram",
            url = "https://www.instagram.com/",
            domain = "instagram.com",
            category = "Social",
            accentHex = 0xFFE1306CL,
            description = "Reels, videos, stories & audio tracks",
            featured = true
        ),
        SiteEntry(
            id = "facebook",
            title = "Facebook",
            url = "https://www.facebook.com/watch/",
            domain = "facebook.com",
            category = "Social",
            accentHex = 0xFF1877F2L,
            description = "Reels, Watch feeds & public video posts",
            featured = true
        ),
        SiteEntry(
            id = "twitter",
            title = "Twitter/X",
            url = "https://x.com/",
            domain = "x.com",
            category = "Social",
            accentHex = 0xFFE5E5E5L,
            description = "Videos, clips & Spaces recordings",
            featured = true
        ),
        SiteEntry(
            id = "tiktok",
            title = "TikTok",
            url = "https://www.tiktok.com/",
            domain = "tiktok.com",
            category = "Short Video",
            accentHex = 0xFF25F4EEL,
            description = "Short videos & trending sounds",
            featured = true
        ),
        SiteEntry(
            id = "vimeo",
            title = "Vimeo",
            url = "https://vimeo.com/",
            domain = "vimeo.com",
            category = "Video",
            accentHex = 0xFF1AB7EAL,
            description = "Creative films & high-bitrate streams",
            featured = true
        ),
        SiteEntry(
            id = "dailymotion",
            title = "Dailymotion",
            url = "https://www.dailymotion.com/",
            domain = "dailymotion.com",
            category = "Video",
            accentHex = 0xFF00AAFFL,
            description = "News, sports & entertainment clips",
            featured = false
        ),
        SiteEntry(
            id = "soundcloud",
            title = "SoundCloud",
            url = "https://soundcloud.com/discover",
            domain = "soundcloud.com",
            category = "Music",
            accentHex = 0xFFFF5500L,
            description = "Independent music tracks & DJ sets",
            featured = false
        ),
        SiteEntry(
            id = "twitch",
            title = "Twitch",
            url = "https://www.twitch.tv/",
            domain = "twitch.tv",
            category = "Live",
            accentHex = 0xFF9146FFL,
            description = "VOD highlights & stream clips",
            featured = false
        ),
        SiteEntry(
            id = "reddit",
            title = "Reddit",
            url = "https://www.reddit.com/",
            domain = "reddit.com",
            category = "Social",
            accentHex = 0xFFFF4500L,
            description = "Hosted video posts & audio-muxed clips",
            featured = false
        ),
        SiteEntry(
            id = "bilibili",
            title = "Bilibili",
            url = "https://www.bilibili.com/",
            domain = "bilibili.com",
            category = "Video",
            accentHex = 0xFF00A1D6L,
            description = "Anime, gaming & creator uploads",
            featured = false
        ),
        SiteEntry(
            id = "pinterest",
            title = "Pinterest",
            url = "https://www.pinterest.com/",
            domain = "pinterest.com",
            category = "Social",
            accentHex = 0xFFE60023L,
            description = "Video pins & idea clips",
            featured = false
        ),
        SiteEntry(
            id = "okru",
            title = "OK.ru",
            url = "https://ok.ru/video",
            domain = "ok.ru",
            category = "Video",
            accentHex = 0xFFEE8208L,
            description = "Movies, series & music videos",
            featured = false
        ),
        SiteEntry(
            id = "bandcamp",
            title = "Bandcamp",
            url = "https://bandcamp.com/",
            domain = "bandcamp.com",
            category = "Music",
            accentHex = 0xFF1DA0C3L,
            description = "Albums & lossless/MP3 tracks",
            featured = false
        ),
        SiteEntry(
            id = "rumble",
            title = "Rumble",
            url = "https://rumble.com/",
            domain = "rumble.com",
            category = "Video",
            accentHex = 0xFF85C742L,
            description = "Independent video channels & livestreams",
            featured = false
        ),
        SiteEntry(
            id = "mixcloud",
            title = "Mixcloud",
            url = "https://www.mixcloud.com/",
            domain = "mixcloud.com",
            category = "Music",
            accentHex = 0xFF5000FFL,
            description = "Radio shows & long-form mixes",
            featured = false
        ),
        SiteEntry(
            id = "snackvideo",
            title = "SnackVideo",
            url = "https://www.snackvideo.com/",
            domain = "snackvideo.com",
            category = "Short Video",
            accentHex = 0xFFFFB700L,
            description = "Short viral clips & trending reels",
            featured = false
        ),
        SiteEntry(
            id = "audiomack",
            title = "Audiomack",
            url = "https://audiomack.com/",
            domain = "audiomack.com",
            category = "Music",
            accentHex = 0xFFFFA200L,
            description = "Hip-hop, Afrobeats & mixtapes",
            featured = false
        ),
        SiteEntry(
            id = "kick",
            title = "Kick",
            url = "https://kick.com/",
            domain = "kick.com",
            category = "Live",
            accentHex = 0xFF53FC18L,
            description = "Livestream replays & creator clips",
            featured = false
        ),
        SiteEntry(
            id = "linkedin",
            title = "LinkedIn Video",
            url = "https://www.linkedin.com/",
            domain = "linkedin.com",
            category = "Social",
            accentHex = 0xFF0A66C2L,
            description = "Public talks, demos & feed videos",
            featured = false
        )
    )

    private val adTrackerDomains = setOf(
        "101com.com",
        "101order.com",
        "2mdn.net",
        "2o7.net",
        "360yield.com",
        "adnxs.com",
        "adservice.google.com",
        "ads.yahoo.com",
        "applovin.com",
        "criteo.com",
        "doubleclick.net",
        "googleadservices.com",
        "googlesyndication.com",
        "inmobi.com",
        "mbridge.com",
        "moatads.com",
        "outbrain.com",
        "pangleglobal.com",
        "pubnative.net",
        "scorecardresearch.com",
        "taboola.com",
        "vungle.com"
    )

    fun isAdBlockedUrl(url: String): Boolean {
        val host = runCatching { URI(url).host?.lowercase() }.getOrNull() ?: return false
        return adTrackerDomains.any { tracker ->
            host == tracker || host.endsWith(".$tracker")
        }
    }

    fun detectPlatform(url: String): String {
        val lower = url.lowercase()
        return featuredPlatforms.firstOrNull {
            lower.contains(it.domain) ||
                (it.id == "youtube" && lower.contains("youtu.be")) ||
                (it.id == "twitter" && lower.contains("twitter.com")) ||
                (it.id == "facebook" && lower.contains("fb.watch"))
        }?.title ?: "Web Media"
    }

    private val mediaUrlRegex = Regex(
        """https?://[^\s"'<>\\]+?\.(?:mp4|webm|m3u8|mpd|mp3|m4a|aac|ogg)(?:\?[^\s"'<>\\]*)?""",
        RegexOption.IGNORE_CASE
    )
    private val ogMediaRegex = Regex(
        """<meta[^>]+property=["'](?:og:video(?::url|:secure_url)?|og:audio(?::url)?)["'][^>]+content=["']([^"']+)["']""",
        RegexOption.IGNORE_CASE
    )
    private val srcTagRegex = Regex(
        """<(?:video|audio|source)[^>]+src=["']([^"']+)["']""",
        RegexOption.IGNORE_CASE
    )

    fun extractMediaLinksFromHtml(baseUrl: String, html: String): List<SniffedMediaLink> {
        if (html.isBlank()) return emptyList()
        val found = LinkedHashMap<String, SniffedMediaLink>()
        val baseUri = runCatching { URI(baseUrl) }.getOrNull()

        fun addCandidate(rawUrl: String, label: String) {
            val cleaned = rawUrl.replace("&amp;", "&").trim()
            if (cleaned.isEmpty() || isAdBlockedUrl(cleaned)) return
            val resolved = runCatching {
                if (cleaned.startsWith("http://", true) || cleaned.startsWith("https://", true)) {
                    cleaned
                } else if (baseUri != null) {
                    baseUri.resolve(cleaned).toString()
                } else {
                    cleaned
                }
            }.getOrDefault(cleaned)
            if (!resolved.startsWith("http")) return
            val lower = resolved.lowercase()
            val kind = when {
                lower.contains(".mp3") || lower.contains(".m4a") || lower.contains(".aac") || lower.contains(".ogg") -> "Audio"
                lower.contains(".m3u8") || lower.contains(".mpd") -> "Stream"
                else -> "Video"
            }
            found.putIfAbsent(resolved, SniffedMediaLink(resolved, kind, label))
        }

        ogMediaRegex.findAll(html).forEach { m ->
            addCandidate(m.groupValues[1], "OpenGraph Media")
        }
        srcTagRegex.findAll(html).forEach { m ->
            addCandidate(m.groupValues[1], "HTML5 <video>/<audio>")
        }
        mediaUrlRegex.findAll(html).forEach { m ->
            addCandidate(m.value, "Direct Stream URL")
        }
        return found.values.take(25)
    }
}
