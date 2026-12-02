import org.jetbrains.kotlin.gradle.dsl.JvmTarget

plugins {
    // AGP 9.0.0 is the release line that pairs with Gradle 9.x (the root
    // wrapper is Gradle 9.5.1). If the 9.0.0 plugin marker is unavailable in
    // the CI environment, the fallback is AGP 8.13.x.
    id("com.android.library") version "9.0.0"
    // No kotlin("android") application: AGP 9 has built-in Kotlin support
    // and removed the legacy BaseVariant API the external Kotlin plugin
    // decorates against — applying it fails first with "already on the
    // classpath with an unknown version" (explicit version, CI run
    // 46876120702) and then with a KotlinAndroidTarget decoration error
    // (no version, run 46876409290). The kotlin{} block below is AGP 9's
    // built-in Kotlin extension.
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
        // AGP 9 accepts a JDK 21 toolchain, so the Android module matches
        // the rest of the project's Java/Kotlin 21 level (no 17 fallback
        // needed).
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
