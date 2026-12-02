plugins {
    `java-library`
    kotlin("jvm") version "2.4.10"
}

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
