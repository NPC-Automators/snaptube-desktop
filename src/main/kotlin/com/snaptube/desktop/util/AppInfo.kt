package com.snaptube.desktop.util

object AppInfo {
    const val NAME = "SnaptubeDesktop"

    val VERSION: String by lazy {
        runCatching {
            AppInfo::class.java.getResourceAsStream("/version.properties")
                ?.bufferedReader()
                ?.use { it.readText() }
                ?.lineSequence()
                ?.firstOrNull { it.startsWith("version=") }
                ?.substringAfter("version=")
                ?.trim()
                ?.takeIf { it.isNotEmpty() }
        }.getOrNull()
            ?: System.getProperty("jpackage.app-version")?.takeIf { it.isNotBlank() }
            ?: "0.0.1"
    }
}
