package com.snaptube.desktop.engine

import com.snaptube.desktop.data.AppPaths
import kotlinx.serialization.Serializable
import kotlinx.serialization.encodeToString
import kotlinx.serialization.json.Json
import java.io.File
import java.nio.charset.StandardCharsets

@Serializable
data class BrowserTargetStatus(
    val id: String,
    val name: String,
    val family: String, // "chromium" | "firefox"
    val browserInstalled: Boolean,
    val nativeHostInstalled: Boolean,
    val manifestPath: String
)

@Serializable
data class ExtensionIntegrationStatus(
    val nativeHostScriptPath: String,
    val nativeHostScriptReady: Boolean,
    val protocolHandlerPath: String,
    val protocolHandlerRegistered: Boolean,
    val desktopExecutable: String,
    val extensionDirectory: String,
    val browsers: List<BrowserTargetStatus>
)

@Serializable
private data class ChromiumNativeManifest(
    val name: String,
    val description: String,
    val path: String,
    val type: String = "stdio",
    val allowed_origins: List<String>
)

@Serializable
private data class FirefoxNativeManifest(
    val name: String,
    val description: String,
    val path: String,
    val type: String = "stdio",
    val allowed_extensions: List<String>
)

@Serializable
private data class LauncherConfig(
    val executable: String,
    val repoDir: String,
    val updatedAt: Long
)

object BrowserExtensionInstaller {
    const val CHROMIUM_EXTENSION_ID = "andlgganhnpeicjbpjclaonenjdjlipo"
    const val FIREFOX_EXTENSION_ID = "snaptube-desktop@snaptube.local"
    const val NATIVE_HOST_NAME = "com.snaptube.desktop"

    private val json = Json {
        prettyPrint = true
        encodeDefaults = true
    }

    private enum class HostOs { LINUX, MAC, WINDOWS }

    private fun currentOs(): HostOs {
        val os = System.getProperty("os.name").lowercase()
        return when {
            os.contains("win") -> HostOs.WINDOWS
            os.contains("mac") || os.contains("darwin") -> HostOs.MAC
            else -> HostOs.LINUX
        }
    }

    private data class BrowserTargetSpec(
        val id: String,
        val name: String,
        val family: String,
        val configBaseRelative: String,
        val nativeHostsRelative: String,
        val windowsRegKey: String = ""
    )

    private val linuxBrowsers = listOf(
        BrowserTargetSpec(
            id = "brave",
            name = "Brave",
            family = "chromium",
            configBaseRelative = ".config/BraveSoftware/Brave-Browser",
            nativeHostsRelative = ".config/BraveSoftware/Brave-Browser/NativeMessagingHosts"
        ),
        BrowserTargetSpec(
            id = "chrome",
            name = "Google Chrome",
            family = "chromium",
            configBaseRelative = ".config/google-chrome",
            nativeHostsRelative = ".config/google-chrome/NativeMessagingHosts"
        ),
        BrowserTargetSpec(
            id = "chromium",
            name = "Chromium",
            family = "chromium",
            configBaseRelative = ".config/chromium",
            nativeHostsRelative = ".config/chromium/NativeMessagingHosts"
        ),
        BrowserTargetSpec(
            id = "edge",
            name = "Microsoft Edge",
            family = "chromium",
            configBaseRelative = ".config/microsoft-edge",
            nativeHostsRelative = ".config/microsoft-edge/NativeMessagingHosts"
        ),
        BrowserTargetSpec(
            id = "vivaldi",
            name = "Vivaldi",
            family = "chromium",
            configBaseRelative = ".config/vivaldi",
            nativeHostsRelative = ".config/vivaldi/NativeMessagingHosts"
        ),
        BrowserTargetSpec(
            id = "firefox",
            name = "Mozilla Firefox",
            family = "firefox",
            configBaseRelative = ".mozilla/firefox",
            nativeHostsRelative = ".mozilla/native-messaging-hosts"
        ),
        BrowserTargetSpec(
            id = "librewolf",
            name = "LibreWolf",
            family = "firefox",
            configBaseRelative = ".librewolf",
            nativeHostsRelative = ".librewolf/native-messaging-hosts"
        )
    )

    private val macBrowsers = listOf(
        BrowserTargetSpec(
            id = "brave",
            name = "Brave",
            family = "chromium",
            configBaseRelative = "Library/Application Support/BraveSoftware/Brave-Browser",
            nativeHostsRelative = "Library/Application Support/BraveSoftware/Brave-Browser/NativeMessagingHosts"
        ),
        BrowserTargetSpec(
            id = "chrome",
            name = "Google Chrome",
            family = "chromium",
            configBaseRelative = "Library/Application Support/Google/Chrome",
            nativeHostsRelative = "Library/Application Support/Google/Chrome/NativeMessagingHosts"
        ),
        BrowserTargetSpec(
            id = "chromium",
            name = "Chromium",
            family = "chromium",
            configBaseRelative = "Library/Application Support/Chromium",
            nativeHostsRelative = "Library/Application Support/Chromium/NativeMessagingHosts"
        ),
        BrowserTargetSpec(
            id = "edge",
            name = "Microsoft Edge",
            family = "chromium",
            configBaseRelative = "Library/Application Support/Microsoft Edge",
            nativeHostsRelative = "Library/Application Support/Microsoft Edge/NativeMessagingHosts"
        ),
        BrowserTargetSpec(
            id = "vivaldi",
            name = "Vivaldi",
            family = "chromium",
            configBaseRelative = "Library/Application Support/Vivaldi",
            nativeHostsRelative = "Library/Application Support/Vivaldi/NativeMessagingHosts"
        ),
        BrowserTargetSpec(
            id = "firefox",
            name = "Mozilla Firefox",
            family = "firefox",
            configBaseRelative = "Library/Application Support/Firefox",
            nativeHostsRelative = "Library/Application Support/Mozilla/NativeMessagingHosts"
        )
    )

    private val windowsBrowsers = listOf(
        BrowserTargetSpec(
            id = "brave",
            name = "Brave",
            family = "chromium",
            configBaseRelative = "AppData/Local/BraveSoftware/Brave-Browser",
            nativeHostsRelative = "",
            windowsRegKey = "HKCU\\Software\\BraveSoftware\\Brave-Browser\\NativeMessagingHosts\\$NATIVE_HOST_NAME"
        ),
        BrowserTargetSpec(
            id = "chrome",
            name = "Google Chrome",
            family = "chromium",
            configBaseRelative = "AppData/Local/Google/Chrome",
            nativeHostsRelative = "",
            windowsRegKey = "HKCU\\Software\\Google\\Chrome\\NativeMessagingHosts\\$NATIVE_HOST_NAME"
        ),
        BrowserTargetSpec(
            id = "chromium",
            name = "Chromium",
            family = "chromium",
            configBaseRelative = "AppData/Local/Chromium",
            nativeHostsRelative = "",
            windowsRegKey = "HKCU\\Software\\Chromium\\NativeMessagingHosts\\$NATIVE_HOST_NAME"
        ),
        BrowserTargetSpec(
            id = "edge",
            name = "Microsoft Edge",
            family = "chromium",
            configBaseRelative = "AppData/Local/Microsoft/Edge",
            nativeHostsRelative = "",
            windowsRegKey = "HKCU\\Software\\Microsoft\\Edge\\NativeMessagingHosts\\$NATIVE_HOST_NAME"
        ),
        BrowserTargetSpec(
            id = "firefox",
            name = "Mozilla Firefox",
            family = "firefox",
            configBaseRelative = "AppData/Roaming/Mozilla/Firefox",
            nativeHostsRelative = "",
            windowsRegKey = "HKCU\\Software\\Mozilla\\NativeMessagingHosts\\$NATIVE_HOST_NAME"
        )
    )

    fun resolveDesktopExecutable(cwd: File = File(System.getProperty("user.dir"))): String {
        val os = currentOs()
        val currentCmd = ProcessHandle.current().info().command().orElse("")
        val expectedBase = if (os == HostOs.WINDOWS) "SnaptubeDesktop.exe" else "SnaptubeDesktop"
        if (currentCmd.endsWith(expectedBase) && File(currentCmd).canExecute()) {
            return File(currentCmd).absolutePath
        }
        val home = System.getProperty("user.home")
        val localAppData = System.getenv("LOCALAPPDATA").orEmpty()
        val candidates = when (os) {
            HostOs.WINDOWS -> listOfNotNull(
                localAppData.takeIf { it.isNotBlank() }?.let { "$it\\Programs\\SnaptubeDesktop\\SnaptubeDesktop.exe" },
                localAppData.takeIf { it.isNotBlank() }?.let { "$it\\SnaptubeDesktop\\SnaptubeDesktop.exe" },
                "C:\\Program Files\\SnaptubeDesktop\\SnaptubeDesktop.exe",
                File(cwd, "build/compose/binaries/main/app/SnaptubeDesktop/SnaptubeDesktop.exe").absolutePath
            )
            HostOs.MAC -> listOf(
                "/Applications/SnaptubeDesktop.app/Contents/MacOS/SnaptubeDesktop",
                "$home/Applications/SnaptubeDesktop.app/Contents/MacOS/SnaptubeDesktop",
                File(cwd, "build/compose/binaries/main/app/SnaptubeDesktop.app/Contents/MacOS/SnaptubeDesktop").absolutePath
            )
            HostOs.LINUX -> listOf(
                "/opt/snaptube-desktop/bin/SnaptubeDesktop",
                File(cwd, "build/compose/binaries/main/app/SnaptubeDesktop/bin/SnaptubeDesktop").absolutePath,
                "/usr/local/bin/SnaptubeDesktop",
                "/usr/bin/SnaptubeDesktop"
            )
        }
        return candidates.firstOrNull { File(it).isFile && File(it).canExecute() }
            ?: candidates.first()
    }

    fun resolveExtensionRoot(cwd: File = File(System.getProperty("user.dir"))): File? {
        val envDir = System.getenv("SNAPTUBE_EXTENSION_DIR")?.takeIf { it.isNotBlank() }?.let { File(it) }
        val candidates = listOfNotNull(
            envDir,
            File(cwd, "extension"),
            File("/opt/snaptube-desktop/lib/app/extension"),
            File("/opt/snaptube-desktop/extension"),
            File("/Applications/SnaptubeDesktop.app/Contents/app/extension"),
            File(AppPaths.appDataDir, "extension")
        )
        return candidates.firstOrNull { dir ->
            File(dir, "chromium/manifest.json").isFile || File(dir, "firefox/manifest.json").isFile
        }
    }

    fun inspectStatus(
        homeDir: File = File(System.getProperty("user.home")),
        appDataDir: File = AppPaths.appDataDir,
        cwd: File = File(System.getProperty("user.dir"))
    ): ExtensionIntegrationStatus {
        val os = currentOs()
        val hostScript = File(appDataDir, "snaptube-native-host.py")
        val windowsBat = File(appDataDir, "snaptube-native-host.bat")

        val protocolPath: String
        val schemeRegistered: Boolean
        when (os) {
            HostOs.WINDOWS -> {
                protocolPath = "HKCU\\Software\\Classes\\snaptube"
                schemeRegistered = runQuickCommand(listOf("reg", "query", protocolPath)) != null
            }
            HostOs.MAC -> {
                protocolPath = "/Applications/SnaptubeDesktop.app/Contents/Info.plist"
                schemeRegistered = File(resolveDesktopExecutable(cwd)).exists()
            }
            HostOs.LINUX -> {
                val desktopHandler = File(homeDir, ".local/share/applications/snaptube-desktop-handler.desktop")
                protocolPath = desktopHandler.absolutePath
                val schemeQuery = runQuickCommand(listOf("xdg-mime", "query", "default", "x-scheme-handler/snaptube"))
                schemeRegistered = desktopHandler.isFile &&
                    (schemeQuery?.contains("snaptube-desktop", ignoreCase = true) == true ||
                        desktopHandler.readText().contains("x-scheme-handler/snaptube"))
            }
        }

        val specs = when (os) {
            HostOs.WINDOWS -> windowsBrowsers
            HostOs.MAC -> macBrowsers
            HostOs.LINUX -> linuxBrowsers
        }

        val browsers = specs.map { spec ->
            val configDir = File(homeDir, spec.configBaseRelative)
            val manifest = if (os == HostOs.WINDOWS) {
                File(appDataDir, "$NATIVE_HOST_NAME.${spec.family}.json")
            } else {
                File(homeDir, "${spec.nativeHostsRelative}/$NATIVE_HOST_NAME.json")
            }
            val installed = if (os == HostOs.WINDOWS) {
                manifest.isFile && runQuickCommand(listOf("reg", "query", spec.windowsRegKey)) != null
            } else {
                manifest.isFile
            }
            BrowserTargetStatus(
                id = spec.id,
                name = spec.name,
                family = spec.family,
                browserInstalled = configDir.exists(),
                nativeHostInstalled = installed,
                manifestPath = if (os == HostOs.WINDOWS) spec.windowsRegKey else manifest.absolutePath
            )
        }

        val scriptReady = if (os == HostOs.WINDOWS) {
            hostScript.isFile && windowsBat.isFile
        } else {
            hostScript.isFile && hostScript.canExecute()
        }

        return ExtensionIntegrationStatus(
            nativeHostScriptPath = if (os == HostOs.WINDOWS) windowsBat.absolutePath else hostScript.absolutePath,
            nativeHostScriptReady = scriptReady,
            protocolHandlerPath = protocolPath,
            protocolHandlerRegistered = schemeRegistered,
            desktopExecutable = resolveDesktopExecutable(cwd),
            extensionDirectory = resolveExtensionRoot(cwd)?.absolutePath.orEmpty(),
            browsers = browsers
        )
    }

    fun installAll(
        homeDir: File = File(System.getProperty("user.home")),
        appDataDir: File = AppPaths.appDataDir,
        cwd: File = File(System.getProperty("user.dir")),
        extraChromiumExtensionIds: List<String> = emptyList(),
        runXdgRegistration: Boolean = true
    ): ExtensionIntegrationStatus {
        val os = currentOs()
        appDataDir.mkdirs()

        val executable = resolveDesktopExecutable(cwd)
        val launcherConfigFile = File(appDataDir, "launcher.json")
        val repoDir = if (File(cwd, "gradlew").isFile) cwd.absolutePath else ""
        launcherConfigFile.writeText(
            json.encodeToString(
                LauncherConfig(
                    executable = executable,
                    repoDir = repoDir,
                    updatedAt = System.currentTimeMillis()
                )
            ),
            StandardCharsets.UTF_8
        )

        val hostScript = File(appDataDir, "snaptube-native-host.py")
        hostScript.writeText(loadNativeHostScript(cwd), StandardCharsets.UTF_8)
        hostScript.setExecutable(true, false)

        val nativeHostTargetPath = if (os == HostOs.WINDOWS) {
            val bat = File(appDataDir, "snaptube-native-host.bat")
            bat.writeText(
                """
                @echo off
                where py >nul 2>nul && (py -3 "%~dp0snaptube-native-host.py" %*) || (python "%~dp0snaptube-native-host.py" %*)
                """.trimIndent() + "\r\n",
                StandardCharsets.UTF_8
            )
            bat.absolutePath
        } else {
            hostScript.absolutePath
        }

        val chromiumIds = (listOf(CHROMIUM_EXTENSION_ID) + extraChromiumExtensionIds)
            .map { it.trim() }
            .filter { it.isNotEmpty() }
            .distinct()
        val chromiumOrigins = chromiumIds.map { "chrome-extension://$it/" }

        val chromiumManifestJson = json.encodeToString(
            ChromiumNativeManifest(
                name = NATIVE_HOST_NAME,
                description = "Snaptube Desktop Browser Native Messaging Host",
                path = nativeHostTargetPath,
                allowed_origins = chromiumOrigins
            )
        )
        val firefoxManifestJson = json.encodeToString(
            FirefoxNativeManifest(
                name = NATIVE_HOST_NAME,
                description = "Snaptube Desktop Browser Native Messaging Host",
                path = nativeHostTargetPath,
                allowed_extensions = listOf(FIREFOX_EXTENSION_ID)
            )
        )

        when (os) {
            HostOs.WINDOWS -> {
                val chromFile = File(appDataDir, "$NATIVE_HOST_NAME.chromium.json")
                val ffFile = File(appDataDir, "$NATIVE_HOST_NAME.firefox.json")
                chromFile.writeText(chromiumManifestJson, StandardCharsets.UTF_8)
                ffFile.writeText(firefoxManifestJson, StandardCharsets.UTF_8)
                if (runXdgRegistration) {
                    for (spec in windowsBrowsers) {
                        val target = if (spec.family == "firefox") ffFile.absolutePath else chromFile.absolutePath
                        runQuickCommand(listOf("reg", "add", spec.windowsRegKey, "/ve", "/t", "REG_SZ", "/d", target, "/f"))
                    }
                    val openCmd = "\"$executable\" \"%1\""
                    runQuickCommand(listOf("reg", "add", "HKCU\\Software\\Classes\\snaptube", "/ve", "/d", "URL:Snaptube Desktop Protocol", "/f"))
                    runQuickCommand(listOf("reg", "add", "HKCU\\Software\\Classes\\snaptube", "/v", "URL Protocol", "/d", "", "/f"))
                    runQuickCommand(listOf("reg", "add", "HKCU\\Software\\Classes\\snaptube\\shell\\open\\command", "/ve", "/d", openCmd, "/f"))
                }
            }

            HostOs.MAC -> {
                for (spec in macBrowsers) {
                    val hostDir = File(homeDir, spec.nativeHostsRelative)
                    hostDir.mkdirs()
                    File(hostDir, "$NATIVE_HOST_NAME.json").writeText(
                        if (spec.family == "firefox") firefoxManifestJson else chromiumManifestJson,
                        StandardCharsets.UTF_8
                    )
                }
            }

            HostOs.LINUX -> {
                for (spec in linuxBrowsers) {
                    val hostDir = File(homeDir, spec.nativeHostsRelative)
                    hostDir.mkdirs()
                    File(hostDir, "$NATIVE_HOST_NAME.json").writeText(
                        if (spec.family == "firefox") firefoxManifestJson else chromiumManifestJson,
                        StandardCharsets.UTF_8
                    )
                }

                val appsDir = File(homeDir, ".local/share/applications").apply { mkdirs() }
                val desktopFile = File(appsDir, "snaptube-desktop-handler.desktop")
                val launchCmd = if (File(executable).canExecute()) {
                    "\"$executable\" %u"
                } else {
                    "\"${hostScript.absolutePath}\" --uri %u"
                }
                val iconLine = listOf(
                    "/opt/snaptube-desktop/lib/SnaptubeDesktop.png",
                    File(cwd, "src/main/resources/icon.png").absolutePath
                ).firstOrNull { File(it).isFile } ?: "video-x-generic"

                desktopFile.writeText(
                    """
                    [Desktop Entry]
                    Name=Snaptube Desktop Share Handler
                    Comment=Share URLs directly into Snaptube Desktop
                    Exec=$launchCmd
                    Icon=$iconLine
                    Terminal=false
                    Type=Application
                    Categories=AudioVideo;Network;
                    MimeType=x-scheme-handler/snaptube;
                    NoDisplay=true
                    StartupNotify=true
                    """.trimIndent() + "\n",
                    StandardCharsets.UTF_8
                )

                if (runXdgRegistration) {
                    runQuickCommand(listOf("xdg-mime", "default", desktopFile.name, "x-scheme-handler/snaptube"))
                    runQuickCommand(listOf("update-desktop-database", appsDir.absolutePath))
                }
            }
        }

        return inspectStatus(homeDir = homeDir, appDataDir = appDataDir, cwd = cwd)
    }

    private fun runQuickCommand(cmd: List<String>): String? {
        return runCatching {
            val proc = ProcessBuilder(cmd).redirectErrorStream(true).start()
            val out = proc.inputStream.bufferedReader().readText()
            proc.waitFor()
            if (proc.exitValue() == 0) out.trim() else null
        }.getOrNull()
    }

    private fun loadNativeHostScript(cwd: File): String {
        val fromClasspath = Thread.currentThread().contextClassLoader
            ?.getResourceAsStream("snaptube-native-host.py")
            ?.bufferedReader(StandardCharsets.UTF_8)
            ?.use { it.readText() }
        if (!fromClasspath.isNullOrBlank()) return fromClasspath

        val fallbackFile = File(cwd, "src/main/resources/snaptube-native-host.py")
        if (fallbackFile.isFile) return fallbackFile.readText(StandardCharsets.UTF_8)

        throw IllegalStateException("Bundled snaptube-native-host.py resource is missing")
    }
}
