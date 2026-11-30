package com.snaptube.desktop.engine

import java.io.File

data class ToolchainStatus(
    val ytDlpCommand: List<String>?,
    val ytDlpLabel: String,
    val ffmpegPath: String?,
    val ffmpegVersion: String
)

object ToolchainLocator {
    fun findYtDlpCommand(): List<String>? {
        val home = System.getProperty("user.home")
        val os = System.getProperty("os.name").lowercase()
        val isWindows = os.contains("win")
        val localAppData = System.getenv("LOCALAPPDATA").orEmpty()

        val directCandidates = buildList {
            resolveExecutable("yt-dlp")?.let(::add)
            if (isWindows) {
                add(File(home, ".local/bin/yt-dlp.exe").absolutePath)
                add(File(home, "scoop/shims/yt-dlp.exe").absolutePath)
                if (localAppData.isNotBlank()) {
                    add(File(localAppData, "Microsoft/WinGet/Links/yt-dlp.exe").absolutePath)
                }
            } else {
                add(File(home, ".local/bin/yt-dlp").absolutePath)
                add(File(home, ".local/share/uv/tools/yt-dlp/bin/yt-dlp").absolutePath)
                add("/opt/homebrew/bin/yt-dlp")
                add("/usr/local/bin/yt-dlp")
                add("/usr/bin/yt-dlp")
            }
        }.filter { File(it).isFile && File(it).canExecute() }

        if (directCandidates.isNotEmpty()) {
            return listOf(directCandidates.first())
        }

        val uvCandidates = buildList {
            resolveExecutable("uv")?.let(::add)
            if (isWindows) {
                add(File(home, ".local/bin/uv.exe").absolutePath)
                add(File(home, ".cargo/bin/uv.exe").absolutePath)
            } else {
                add(File(home, ".local/bin/uv").absolutePath)
                add("/opt/homebrew/bin/uv")
                add("/usr/local/bin/uv")
            }
        }.firstOrNull { File(it).isFile && File(it).canExecute() }

        if (uvCandidates != null) {
            return listOf(uvCandidates, "tool", "run", "yt-dlp")
        }
        return null
    }

    fun findFfmpegPath(): String? {
        val home = System.getProperty("user.home")
        val os = System.getProperty("os.name").lowercase()
        val isWindows = os.contains("win")
        val localAppData = System.getenv("LOCALAPPDATA").orEmpty()

        val candidates = buildList {
            resolveExecutable("ffmpeg")?.let(::add)
            if (isWindows) {
                add(File(home, "scoop/shims/ffmpeg.exe").absolutePath)
                if (localAppData.isNotBlank()) {
                    add(File(localAppData, "Microsoft/WinGet/Links/ffmpeg.exe").absolutePath)
                }
                add("C:\\ffmpeg\\bin\\ffmpeg.exe")
            } else {
                add("/opt/homebrew/bin/ffmpeg")
                add("/usr/local/bin/ffmpeg")
                add("/usr/bin/ffmpeg")
            }
        }
        return candidates.firstOrNull { File(it).isFile && File(it).canExecute() }
    }

    fun inspectToolchain(): ToolchainStatus {
        val ytCmd = findYtDlpCommand()
        val ytVer = if (ytCmd != null) {
            runQuickCommand(ytCmd + "--version") ?: "detected"
        } else {
            "not found"
        }

        val ffmpeg = findFfmpegPath()
        val ffVer = if (ffmpeg != null) {
            runQuickCommand(listOf(ffmpeg, "-version"))?.lineSequence()?.firstOrNull() ?: "detected"
        } else {
            "not found"
        }

        return ToolchainStatus(
            ytDlpCommand = ytCmd,
            ytDlpLabel = ytVer.trim(),
            ffmpegPath = ffmpeg,
            ffmpegVersion = ffVer.trim()
        )
    }

    private fun resolveExecutable(name: String): String? {
        val pathEnv = System.getenv("PATH") ?: return null
        val isWindows = System.getProperty("os.name").lowercase().contains("win")
        val exeName = if (isWindows && !name.endsWith(".exe")) "$name.exe" else name
        for (dir in pathEnv.split(File.pathSeparator)) {
            if (dir.isBlank()) continue
            val candidate = File(dir, exeName)
            if (candidate.isFile && candidate.canExecute()) {
                return candidate.absolutePath
            }
        }
        return null
    }

    private fun runQuickCommand(cmd: List<String>): String? {
        return runCatching {
            val proc = ProcessBuilder(cmd).redirectErrorStream(true).start()
            val out = proc.inputStream.bufferedReader().readText()
            proc.waitFor()
            if (proc.exitValue() == 0) out else null
        }.getOrNull()
    }
}
