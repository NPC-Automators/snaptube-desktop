import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    // Standalone build (see settings.gradle.kts) + AGP 9.0.0. Kotlin
    // support is AGP 9's BUILT-IN Kotlin: applying the
    // org.jetbrains.kotlin.android plugin is a hard error since AGP 9.0
    // (CI run 46877928483 quotes AGP itself: "no longer required for
    // Kotlin support since AGP 9.0 ... Remove the plugin"). The kotlin{}
    // block below is the built-in Kotlin extension.
    id("com.android.library") version "9.0.0"
}

android {
    namespace = "com.snaptube.desktop.platform.android"
    compileSdk = 35

    defaultConfig {
        // The original's provider selection takes the WebView-minter branch
        // only on SDK >= 24 (below that it falls back to a host provider,
        // EXTRACTOR-RE.md §2.5B), so 24 is the floor for this module too.
        minSdk = 24
        // No targetSdk: AGP 9 removed it from the library defaultConfig
        // DSL (unresolved reference in CI run 46878357749) — target SDK is
        // the host app's decision, not a library's.
    }

    compileOptions {
        sourceCompatibility = JavaVersion.VERSION_21
        targetCompatibility = JavaVersion.VERSION_21
    }
}

kotlin {
    compilerOptions {
        jvmTarget.set(JvmTarget.JVM_21)
        // AGP 9.0's built-in Kotlin compiler is Kotlin 2.2.0, while the
        // rest of this project (platform-seams, the stdlib it pulls) is
        // compiled with Kotlin 2.4.10 — metadata 2.4.0, which a 2.2
        // compiler refuses by default (CI run 46878882677). The skip
        // flag is the compiler's own suggested remedy; it is scoped to
        // this verification build of the library. A future host app
        // should consume the module with a matched Kotlin/AGP pairing,
        // at which point the flag can go.
        freeCompilerArgs.add("-Xskip-metadata-version-check")
    }
}

dependencies {
    // Substituted by the composite build in settings.gradle.kts.
    implementation("com.snaptube.desktop:platform-seams")
    implementation("org.jetbrains.kotlinx:kotlinx-coroutines-android:1.11.0")

    testImplementation("junit:junit:4.13.2")
}
