// Standalone build for the Android platform actuals (K4d). This module
// is intentionally NOT part of the desktop root build: inside the root
// build, the root project's versioned Compose/Kotlin plugins pollute
// the plugin classpath and every AGP/Kotlin pairing failed plugin
// resolution or class decoration in CI (runs 46876120702 ..
// 46877330249). As its own build, the AGP + Kotlin Android versions
// below resolve cleanly, and the desktop build can never be broken by
// them. CI's android-host job runs this build's own wrapper.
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

rootProject.name = "snaptube-platform-android"

includeBuild("../platform-seams") {
    dependencySubstitution {
        substitute(module("com.snaptube.desktop:platform-seams"))
            .using(project(":"))
    }
}
