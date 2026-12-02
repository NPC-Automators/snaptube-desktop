import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    // AGP 9.0.0 is the release line that pairs with Gradle 9.x (the root
    // wrapper is Gradle 9.5.1). If the 9.0.0 plugin marker is unavailable in
    // the CI environment, the fallback is AGP 8.13.x.
    // AGP 8.13.x + explicit Kotlin Android 2.4.10: the AGP 9.0.0 line
    // removed the legacy BaseVariant API, and every Kotlin-plugin
    // arrangement against it failed in CI — explicit version ("already
    // on the classpath with an unknown version", run 46876120702), no
    // version, and AGP 9's built-in Kotlin (both: KotlinAndroidTarget
    // decoration error on com/android/build/gradle/api/BaseVariant,
    // runs 46876409290 / 46876684143). AGP 8.13 is the last line with
    // the legacy API the Kotlin plugin decorates against.
    id("com.android.library") version "8.13.2"
    // No version: the Kotlin plugin classes are already on this build's
    // classpath from the root project's versioned Kotlin plugins, and a
    // versioned request is rejected with "already on the classpath with
    // an unknown version" (runs 46876120702 / 46877030706). The version
    // that lands is therefore the root's Kotlin 2.4.10.
    kotlin("android")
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
        // AGP 8.13 accepts a JDK 21 toolchain, so the Android module
        // matches the rest of the project's Java/Kotlin 21 level.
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
    implementation(project(":platform-seams"))
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")

    testImplementation("junit:junit:4.13.2")
}
