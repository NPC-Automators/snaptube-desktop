// Standalone settings for the seams module. The desktop root build
// ignores this file (only the root settings.gradle.kts is read there);
// it exists so platform-android's standalone build can include this
// module as a composite build with its own plugin/dependency
// repositories.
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

rootProject.name = "platform-seams"
