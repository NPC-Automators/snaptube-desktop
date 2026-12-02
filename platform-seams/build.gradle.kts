plugins {
    `java-library`
    kotlin("jvm") version "2.4.10"
}

// Identity for the composite-build dependency substitution in
// platform-android's standalone build (harmless in the desktop build,
// where the module is consumed as project(":platform-seams")).
group = "com.snaptube.desktop"
version = "0.0.1"

kotlin {
    jvmToolchain(21)
}

dependencies {
    // The seam interfaces expose `suspend` functions, so coroutines is an
    // `api` dependency: every consumer of the seam needs it on its compile
    // classpath.
    api("org.jetbrains.kotlinx:kotlinx-coroutines-core:1.11.0")

    testImplementation(kotlin("test"))
}
