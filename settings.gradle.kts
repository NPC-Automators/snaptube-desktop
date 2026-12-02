pluginManagement {
    repositories {
        gradlePluginPortal()
        mavenCentral()
        google()
    }
}

dependencyResolutionManagement {
    repositories {
        mavenCentral()
        google()
    }
}

rootProject.name = "snaptube-desktop"

include(":platform-seams")

// platform-android is deliberately NOT included here: it is a standalone
// Gradle build (its own settings + wrapper in platform-android/) so the
// AGP/Kotlin plugin pairing can never break the desktop build's plugin
// classpath (four CI failures in the K4d wave, runs 46876120702 ..
// 46877330249, all in the Android module's plugin resolution). It
// consumes :platform-seams through a composite build instead. The CI
// android-host job runs platform-android's own wrapper.
