import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    // Standalone build (see settings.gradle.kts): with no foreign plugin
    // classpath inherited, the current pairing resolves directly —
    // AGP 9.0.0 (the line built for Gradle 9.x; the wrapper is Gradle
    // 9.5.1) + Kotlin Android 2.4.10 (the project's Kotlin version).
    id("com.android.library") version "9.0.0"
    kotlin("android") version "2.4.10"
}

android {
    namespace = "com.snaptube.desktop.platform.android"
    compileSdk = 35

    defaultConfig {
        // The original's provider selection takes the WebView-minter branch
        // only on SDK >= 24 (below that it falls back to a host provider,
        // EXTRACTOR-RE.md §2.5B), so 24 is the floor for this module too.
        minSdk = 24
        targetSdk = 35
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_21)
    }
}

dependencies {
    // Substituted by the composite build in settings.gradle.kts.
    implementation("com.snaptube.desktop:platform-seams")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")

    testImplementation("junit:junit:4.13.2")
}
