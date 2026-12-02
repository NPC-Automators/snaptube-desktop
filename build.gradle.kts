import org.jetbrains.compose.desktop.application.dsl.TargetFormat

plugins {
    kotlin("jvm") version "2.4.10"
    kotlin("plugin.compose") version "2.4.10"
    kotlin("plugin.serialization") version "2.4.10"
    id("org.jetbrains.compose") version "1.11.1"
}

val appVersion: String = providers.gradleProperty("appVersion").orNull
    ?.removePrefix("v")
    ?.trim()
    ?.ifEmpty { null }
    ?: "0.0.1"

group = "com.snaptube.desktop"
version = appVersion

kotlin {
    jvmToolchain(21)
}

val generatedResourcesDir = layout.buildDirectory.dir("generated/version-resources")
val generateVersionProperties by tasks.registering {
    outputs.dir(generatedResourcesDir)
    inputs.property("appVersion", appVersion)
    doLast {
        val outDir = generatedResourcesDir.get().asFile
        outDir.mkdirs()
        outDir.resolve("version.properties").writeText("version=$appVersion\n")
    }
}

sourceSets {
    main {
        resources.srcDir(generateVersionProperties.map { generatedResourcesDir.get().asFile })
    }
}

dependencies {
    implementation(project(":platform-seams"))

    implementation(compose.desktop.currentOs)
    implementation("org.jetbrains.compose.material3:material3:1.9.0")
    implementation("org.jetbrains.compose.material:material-icons-extended:1.7.3")

    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.11.0")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-swing:1.11.0")
    implementation("org.jetbrains.kotlinx:kotlinx-serialization-json:1.11.0")

    implementation("io.ktor:ktor-client-core:3.6.2")
    implementation("io.ktor:ktor-client-cio:3.6.2")
    implementation("io.ktor:ktor-client-content-negotiation:3.6.2")
    implementation("io.ktor:ktor-serialization-kotlinx-json:3.6.2")

    implementation("io.coil-kt.coil3:coil-compose:3.6.3")
    implementation("io.coil-kt.coil3:coil-network-ktor3:3.6.3")

    implementation("io.github.kdroidfilter:composemediaplayer:0.11.4")
    implementation("org.xerial:sqlite-jdbc:3.54.1.0")
    implementation("org.mozilla:rhino:1.8.0")

    testImplementation(kotlin("test"))
    testImplementation("io.ktor:ktor-client-mock:3.6.2")
    testImplementation("org.jetbrains.kotlinx:kotlinx-coroutines-test:1.11.0")
}

compose.desktop {
    application {
        mainClass = "com.snaptube.desktop.MainKt"
        nativeDistributions {
            targetFormats(
                TargetFormat.Deb,
                TargetFormat.Rpm,
                TargetFormat.Msi,
                TargetFormat.Exe,
                TargetFormat.Dmg,
                TargetFormat.Pkg
            )
            packageName = "SnaptubeDesktop"
            packageVersion = appVersion
            description = "Snaptube Desktop Media Downloader, Player & Browser Share Bridge"
            vendor = "NPC Automators"
            includeAllModules = true

            linux {
                packageName = "snaptube-desktop"
                debMaintainer = "dev@npcautomators.local"
                menuGroup = "AudioVideo"
                appCategory = "AudioVideo"
                iconFile.set(project.file("src/main/resources/icon.png"))
                shortcut = true
            }

            windows {
                menuGroup = "Snaptube Desktop"
                shortcut = true
                dirChooser = true
                perUserInstall = true
                upgradeUuid = "9f7d6c3a-4b18-4f5a-9b1f-54c9e2a4c710"
                iconFile.set(project.file("src/main/resources/icon.ico"))
            }

            val macBundleVersion = appVersion.split('.').let { parts ->
                val major = parts.getOrNull(0)?.toIntOrNull() ?: 0
                val minor = parts.getOrNull(1)?.toIntOrNull() ?: 0
                val patch = parts.getOrNull(2)?.toIntOrNull() ?: 1
                if (major <= 0) "1.$minor.$patch" else appVersion
            }

            macOS {
                bundleID = "com.snaptube.desktop"
                packageName = "SnaptubeDesktop"
                packageVersion = macBundleVersion
                packageBuildVersion = macBundleVersion
                dmgPackageVersion = macBundleVersion
                pkgPackageVersion = macBundleVersion
                appCategory = "public.app-category.video"
                iconFile.set(project.file("src/main/resources/icon.icns"))
                infoPlist {
                    extraKeysRawXml = """
                        <key>CFBundleURLTypes</key>
                        <array>
                            <dict>
                                <key>CFBundleURLName</key>
                                <string>com.snaptube.desktop</string>
                                <key>CFBundleURLSchemes</key>
                                <array>
                                    <string>snaptube</string>
                                </array>
                            </dict>
                        </array>
                    """.trimIndent()
                }
            }
        }
    }
}
