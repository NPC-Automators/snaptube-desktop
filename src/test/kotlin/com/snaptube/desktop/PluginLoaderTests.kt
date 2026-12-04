package com.snaptube.desktop

import com.snaptube.desktop.extractor.PageContext
import com.snaptube.desktop.extractor.SiteExtractor
import com.snaptube.desktop.model.ExtractedMediaInfo
import com.snaptube.desktop.platform.PluginId
import com.snaptube.desktop.platform.PluginLoader
import com.snaptube.desktop.platform.PluginRuntime
import com.snaptube.desktop.platform.PluginVerificationException
import com.snaptube.desktop.platform.PluginVersion
import java.io.File
import java.util.jar.Attributes
import java.util.jar.JarEntry
import java.util.jar.JarOutputStream
import java.util.jar.Manifest
import kotlin.io.path.createTempDirectory
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFailsWith
import kotlin.test.assertTrue

/** Plugin class shipped inside the test JARs (public no-arg constructor). */
class FakePluginExtractor : SiteExtractor {
    override val id: String = "fake-plugin"
    override fun hostMatches(url: String): Boolean = url.contains("fake.example")
    override suspend fun extract(context: PageContext): ExtractedMediaInfo =
        ExtractedMediaInfo(url = context.url, title = "fake")
}

/**
 * Wave K3 tests: the hardened desktop plugin loader (§1.2 divergence).
 *
 * The original Android loader performs ZERO signature verification; ours
 * must refuse unsigned and untrusted JARs. Signed fixtures are produced at
 * test time with the JDK's keytool/jarsigner; when those tools are absent
 * the signing tests return early (and say so on stdout) rather than fail.
 */
class PluginLoaderTests {

    private fun buildJar(dir: File, name: String, withManifestAttribute: Boolean = true): File {
        val jarFile = File(dir, name)
        val manifest = Manifest()
        manifest.mainAttributes[Attributes.Name.MANIFEST_VERSION] = "1.0"
        if (withManifestAttribute) {
            manifest.mainAttributes[Attributes.Name(PluginLoader.MANIFEST_PLUGIN_CLASS)] =
                FakePluginExtractor::class.java.name
        }
        JarOutputStream(jarFile.outputStream(), manifest).use { out ->
            val entryName = FakePluginExtractor::class.java.name.replace('.', '/') + ".class"
            val bytes = FakePluginExtractor::class.java.classLoader
                .getResourceAsStream(entryName)?.readBytes()
                ?: error("FakePluginExtractor class bytes not found on the test classpath")
            out.putNextEntry(JarEntry(entryName))
            out.write(bytes)
            out.closeEntry()
        }
        return jarFile
    }

    @Test
    fun unsignedJarIsRejected() {
        val dir = createTempDirectory("plugin-unsigned").toFile()
        val jar = buildJar(dir, "unsigned.jar")
        // No signers at all: fingerprint extraction is empty...
        assertTrue(PluginLoader.signerFingerprints(jar).isEmpty())
        // ...and loading is refused before any class is instantiated.
        val loader = PluginLoader(setOf("00".repeat(32)))
        val e = assertFailsWith<PluginVerificationException> { loader.load(jar) }
        assertTrue(e.message!!.contains("unsigned"), "unexpected message: ${e.message}")
    }

    @Test
    fun missingManifestAttributeIsRejected() {
        val dir = createTempDirectory("plugin-noattr").toFile()
        val jar = buildJar(dir, "noattr.jar", withManifestAttribute = false)
        val loader = PluginLoader(setOf("00".repeat(32)))
        val e = assertFailsWith<PluginVerificationException> { loader.load(jar) }
        assertTrue(
            e.message!!.contains(PluginLoader.MANIFEST_PLUGIN_CLASS),
            "unexpected message: ${e.message}"
        )
    }

    @Test
    fun emptyTrustedSetIsRefusedAtConstruction() {
        assertFailsWith<IllegalArgumentException> { PluginLoader(emptySet()) }
    }

    // ------------------------------------------------------------------
    // Signed fixtures (keytool + jarsigner at test time)
    // ------------------------------------------------------------------

    private fun jdkTool(name: String): File? =
        File(System.getProperty("java.home"), "bin/$name").takeIf { it.exists() }

    private fun runTool(vararg args: String): String {
        val process = ProcessBuilder(*args)
            .redirectErrorStream(true)
            .start()
        val output = process.inputStream.readBytes().decodeToString()
        val exit = process.waitFor()
        check(exit == 0) { "tool failed ($exit): ${args.joinToString(" ")}\n$output" }
        return output
    }

    private fun makeKeyStore(dir: File, name: String, alias: String, dname: String): File {
        val keytool = jdkTool("keytool") ?: error("no keytool")
        val ks = File(dir, name)
        runTool(
            keytool.absolutePath,
            "-genkeypair", "-alias", alias,
            "-keyalg", "RSA", "-keysize", "2048", "-validity", "365",
            "-keystore", ks.absolutePath,
            "-storepass", "changeit", "-keypass", "changeit",
            "-dname", dname
        )
        return ks
    }

    private fun signJar(jar: File, keyStore: File, alias: String) {
        val jarsigner = jdkTool("jarsigner") ?: error("no jarsigner")
        runTool(
            jarsigner.absolutePath,
            "-keystore", keyStore.absolutePath,
            "-storepass", "changeit", "-keypass", "changeit",
            jar.absolutePath, alias
        )
    }

    @Test
    fun signedJarLoadsOnlyWithPinnedSigner() {
        if (jdkTool("keytool") == null || jdkTool("jarsigner") == null) {
            println("PluginLoaderTests: keytool/jarsigner absent — signing tests skipped")
            return
        }
        val dir = createTempDirectory("plugin-signed").toFile()
        val ksA = makeKeyStore(dir, "a.jks", "a", "CN=Signer A, O=Test")
        val ksB = makeKeyStore(dir, "b.jks", "b", "CN=Signer B, O=Test")

        val jarA = buildJar(dir, "plugin-a.jar")
        signJar(jarA, ksA, "a")
        val jarB = buildJar(dir, "plugin-b.jar")
        signJar(jarB, ksB, "b")

        val fingerprintsA = PluginLoader.signerFingerprints(jarA)
        val fingerprintsB = PluginLoader.signerFingerprints(jarB)
        assertTrue(fingerprintsA.isNotEmpty(), "signed JAR A must expose signer fingerprints")
        assertTrue(fingerprintsB.isNotEmpty(), "signed JAR B must expose signer fingerprints")
        assertTrue(fingerprintsA.intersect(fingerprintsB).isEmpty())

        // (b) Wrong/untrusted signer: A's JAR with only B's fingerprint pinned.
        val wrongLoader = PluginLoader(fingerprintsB)
        val e = assertFailsWith<PluginVerificationException> { wrongLoader.load(jarA) }
        assertTrue(e.message!!.contains("not trusted"), "unexpected message: ${e.message}")

        // (c) Happy path: A's fingerprint pinned -> the extractor loads and works.
        // Note: URLClassLoader is parent-first, so the class may resolve
        // from the test classpath rather than the JAR — the signature gate
        // (the behaviour under test) runs before any class loading either way.
        val loader = PluginLoader(fingerprintsA)
        loader.load(jarA).use { loaded ->
            assertEquals("fake-plugin", loaded.extractor.id)
            assertTrue(loaded.extractor.hostMatches("https://fake.example/video"))
        }
    }

    // ------------------------------------------------------------------
    // Hot-swap connection (K6-1): PluginLoader.load via the PluginId.p gate
    // ------------------------------------------------------------------

    @Test
    fun loadNewestIntoConnectsLoaderToTheHotSwapGate() {
        if (jdkTool("keytool") == null || jdkTool("jarsigner") == null) {
            println("PluginLoaderTests: keytool/jarsigner absent — signing tests skipped")
            return
        }
        val dir = createTempDirectory("plugin-hotswap").toFile()
        val ks = makeKeyStore(dir, "hs.jks", "hs", "CN=HotSwap Signer, O=Test")
        val jarV1 = buildJar(dir, "plugin-v1.jar")
        signJar(jarV1, ks, "hs")
        val jarV2 = buildJar(dir, "plugin-v2.jar")
        signJar(jarV2, ks, "hs")
        val loader = PluginLoader(PluginLoader.signerFingerprints(jarV1))
        val runtime = PluginRuntime()

        // Hot-swap plugin: first load installs, second load swaps in place.
        val first = loader.loadNewestInto(runtime, PluginId.SITE_EXTRACTOR, PluginVersion.parse("2.24.504"), jarV1)
        assertTrue(first != null)
        assertEquals(PluginVersion.parse("2.24.504"), runtime.activeVersion(PluginId.SITE_EXTRACTOR))
        val second = loader.loadNewestInto(runtime, PluginId.SITE_EXTRACTOR, PluginVersion.parse("2.25.0"), jarV2)
        assertTrue(second != null)
        assertEquals(PluginVersion.parse("2.25.0"), runtime.activeVersion(PluginId.SITE_EXTRACTOR))
        assertEquals(setOf("2.24.504", "2.25.0"), runtime.versionsInUse(PluginId.SITE_EXTRACTOR))

        // Non-hot-swap plugin (ffmpeg): the first load installs, but once
        // supported the p gate is closed — a second load is not even
        // attempted, which an UNSIGNED jar proves (verification would
        // throw if the loader had touched it; the gate returns null).
        val ffmpegFirst = loader.loadNewestInto(runtime, PluginId.FFMPEG, PluginVersion.parse("6.0.5"), jarV1)
        assertTrue(ffmpegFirst != null)
        val unsigned = buildJar(dir, "unsigned.jar")
        val gated = loader.loadNewestInto(runtime, PluginId.FFMPEG, PluginVersion.parse("6.1.0"), unsigned)
        assertEquals(null, gated)
        assertEquals(PluginVersion.parse("6.0.5"), runtime.activeVersion(PluginId.FFMPEG))
    }

    @Test
    fun loadNewestIntoReturnsNullOnVerificationFailureWithoutInstalling() {
        val dir = createTempDirectory("plugin-hotswap-bad").toFile()
        val jar = buildJar(dir, "unsigned.jar")
        val loader = PluginLoader(setOf("00".repeat(32)))
        val runtime = PluginRuntime()
        // Gate open (nothing loaded yet) but verification fails: p-style
        // load failure -> null, nothing installed, plugin not supported.
        val result = loader.loadNewestInto(runtime, PluginId.SITE_EXTRACTOR, PluginVersion.parse("2.24.504"), jar)
        assertEquals(null, result)
        assertEquals(null, runtime.activeVersion(PluginId.SITE_EXTRACTOR))
        assertTrue(!runtime.isSupported(PluginId.SITE_EXTRACTOR))
    }
}
