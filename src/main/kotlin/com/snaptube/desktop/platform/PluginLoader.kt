package com.snaptube.desktop.platform

import com.snaptube.desktop.extractor.SiteExtractor
import java.io.File
import java.net.URLClassLoader
import java.security.MessageDigest
import java.security.cert.Certificate
import java.security.cert.X509Certificate
import java.util.jar.JarFile

/**
 * Wave K3 — desktop plugin loader (EXTRACTOR-RE.md §1.2).
 *
 * ## DELIBERATE HARDENING — divergence from the original, by design
 *
 * The original loads downloadable plugin APKs with `DexClassLoader` and
 * performs **ZERO signature verification**: the RE evidence (§1.2) is
 * explicit — no `PackageManager` signature/`GET_SIGNATURES` check, no
 * certificate comparison, no hash computed before loading. Any APK the
 * update channel delivers is executed as-is.
 *
 * **That gap is NOT replicated here.** This loader refuses to load any
 * plugin JAR that is not signed by a certificate whose SHA-256 fingerprint
 * is in the loader's pinned trusted set ([PluginLoader.trustedCertSha256]).
 * Verification is mandatory and there is **no bypass flag**: unsigned JARs,
 * untrusted signers, partially-signed JARs and a missing manifest attribute
 * all fail with [PluginVerificationException] before any plugin class is
 * loaded.
 *
 * ## Desktop plugin format
 *
 *  - A plugin is a **signed JAR** containing a [SiteExtractor]
 *    implementation with a public no-arg constructor.
 *  - The JAR manifest must carry `Snaptube-Plugin-Class: <fqcn>` naming
 *    that implementation class.
 *  - Classes are loaded through a per-plugin [URLClassLoader] whose parent
 *    is this app's classloader, so the plugin's `SiteExtractor` interface
 *    is the app's own (the desktop analogue of the original's host/plugin
 *    shared-classname rebinding, without the reflection dance).
 *
 * ## What the verification covers — and what it does not
 *
 * Covered: the JAR is opened with signature verification enabled
 * (`JarFile(file, verify = true)`); **every** entry is fully read (which is
 * what triggers digest verification in `JarFile`), and every non-directory
 * entry must carry signing certificates, all entries must share **one**
 * identical signer-certificate set, and every certificate in that set must
 * have its SHA-256 fingerprint pinned in the trusted set. Directory entries
 * and the standard signature files themselves (the .SF, .RSA, .DSA and
 * .EC files under META-INF, plus META-INF/MANIFEST.MF) carry no code and are exempt
 * from the per-entry certificate requirement — the manifest is covered by
 * the signature file's digest chain, which `JarFile` verification checks.
 *
 * Not covered: JARs signed with algorithms the running JDK rejects fail
 * closed (verification exception), which is the desired behaviour; the
 * loader does not check certificate expiry or revocation (pinning replaces
 * PKI trust — an expired-but-pinned cert still loads, a valid-but-unpinned
 * cert never does); and code loaded from a verified JAR runs with the app's
 * privileges, as in the original — verification authenticates the signer,
 * it does not sandbox the plugin.
 *
 * Loaded extractors are returned to the caller, which registers them into
 * `ExtractorRegistry` itself; plain [load] never mutates any registry.
 * The one connecting entry point is [loadNewestInto] (K6-1), which loads
 * through the original's `PluginId.p` hot-swap gate into a [PluginRuntime].
 * Each successful [load] hands back a [LoadedPlugin] holding the
 * classloader — call [LoadedPlugin.close] to release it.
 */
class PluginVerificationException(message: String, cause: Throwable? = null) :
    Exception(message, cause)

/** A successfully loaded and verified plugin: the extractor plus its classloader. */
class LoadedPlugin(
    val extractor: SiteExtractor,
    val pluginClassName: String,
    val jarFile: File,
    private val classLoader: URLClassLoader
) : AutoCloseable {
    override fun close() {
        classLoader.close()
    }
}

class PluginLoader(
    private val trustedCertSha256: Set<String>
) {
    init {
        require(trustedCertSha256.isNotEmpty()) {
            "trustedCertSha256 must not be empty: plugin loading without a pinned signer is refused by design"
        }
    }

    /** Normalized (lowercase hex, separators stripped) copy of the trusted set. */
    private val trustedNormalized: Set<String> = trustedCertSha256.map { normalizeFingerprint(it) }.toSet()

    /**
     * Verify and load the plugin in [pluginJar].
     * @throws PluginVerificationException on any verification failure.
     */
    fun load(pluginJar: File): LoadedPlugin {
        if (!pluginJar.isFile) {
            throw PluginVerificationException("Plugin JAR does not exist: ${pluginJar.path}")
        }
        val pluginClassName = verifyAndFindPluginClass(pluginJar)
        val classLoader = URLClassLoader(
            arrayOf(pluginJar.toURI().toURL()),
            PluginLoader::class.java.classLoader
        )
        try {
            val clazz = Class.forName(pluginClassName, true, classLoader)
            if (!SiteExtractor::class.java.isAssignableFrom(clazz)) {
                throw PluginVerificationException(
                    "Plugin class $pluginClassName does not implement SiteExtractor"
                )
            }
            val constructor = try {
                clazz.getConstructor()
            } catch (e: NoSuchMethodException) {
                throw PluginVerificationException(
                    "Plugin class $pluginClassName has no public no-arg constructor", e
                )
            }
            val instance = constructor.newInstance() as SiteExtractor
            return LoadedPlugin(instance, pluginClassName, pluginJar, classLoader)
        } catch (e: PluginVerificationException) {
            classLoader.close()
            throw e
        } catch (e: Exception) {
            classLoader.close()
            throw PluginVerificationException("Failed to instantiate plugin $pluginClassName: ${e.message}", e)
        }
    }

    /**
     * Load [pluginJar] as [version] of [plugin] through the original's
     * hot-swap gate (`PluginId.p`, ported as
     * [PluginRuntime.tryLoadNewestVersion]): the JAR is verified and
     * loaded only when the plugin is not yet supported/loaded OR
     * supports hot swap. On success the [LoadedPlugin] becomes the
     * runtime's active incarnation (replacing — and closing — the old
     * one in place, no restart) and is also returned to the caller.
     *
     * Returns null when the gate is closed (already supported and no
     * hot swap — the JAR is not even opened), or when verification /
     * loading fails (the gate swallows load failures the way `p` does,
     * recording them as a failed load rather than throwing).
     */
    fun loadNewestInto(
        runtime: PluginRuntime,
        plugin: PluginId,
        version: PluginVersion,
        pluginJar: File
    ): LoadedPlugin? {
        var loaded: LoadedPlugin? = null
        val ok = runtime.tryLoadNewestVersion(plugin, version) {
            load(pluginJar).also { loaded = it }
        }
        if (!ok) {
            // The gate closed after a load began, or the swap failed:
            // never leak a loaded-but-inactive plugin.
            loaded?.let { runCatching { it.close() } }
            return null
        }
        return loaded
    }

    /**
     * Load every `*.jar` in [dir] (sorted by name). One bad JAR fails the
     * whole call — there is no skip-on-error, by the same fail-closed rule.
     */
    fun loadAll(dir: File): List<LoadedPlugin> {
        if (!dir.isDirectory) throw PluginVerificationException("Plugin directory does not exist: ${dir.path}")
        val jars = dir.listFiles { f -> f.isFile && f.name.lowercase().endsWith(".jar") }
            ?.sortedBy { it.name }
            ?: emptyList()
        val loaded = mutableListOf<LoadedPlugin>()
        try {
            for (jar in jars) {
                loaded += load(jar)
            }
            return loaded
        } catch (e: Exception) {
            loaded.forEach { runCatching { it.close() } }
            throw e
        }
    }

    /**
     * Verify the JAR's signatures and return the plugin class name from the
     * manifest. See the class KDoc for exactly what is covered.
     */
    internal fun verifyAndFindPluginClass(pluginJar: File): String {
        val jar = try {
            JarFile(pluginJar, true)
        } catch (e: Exception) {
            throw PluginVerificationException("Cannot open plugin JAR ${pluginJar.name}: ${e.message}", e)
        }
        jar.use { jarFile ->
            val manifest = jarFile.manifest
                ?: throw PluginVerificationException("Plugin JAR ${pluginJar.name} has no manifest")
            val pluginClassName = manifest.mainAttributes.getValue(MANIFEST_PLUGIN_CLASS)?.trim()
                ?: throw PluginVerificationException(
                    "Plugin JAR ${pluginJar.name} is missing the $MANIFEST_PLUGIN_CLASS manifest attribute"
                )

            var signerCerts: Set<Certificate>? = null
            val entries = jarFile.entries()
            while (entries.hasMoreElements()) {
                val entry = entries.nextElement()
                // Fully reading the entry is what makes JarFile verify its digest.
                try {
                    jarFile.getInputStream(entry).use { input -> input.readBytes() }
                } catch (e: Exception) {
                    throw PluginVerificationException(
                        "Signature verification failed for entry ${entry.name} in ${pluginJar.name}: ${e.message}", e
                    )
                }
                if (entry.isDirectory || isSignatureFile(entry.name)) continue
                val certs = entry.certificates
                    ?: throw PluginVerificationException(
                        "Plugin JAR ${pluginJar.name} entry ${entry.name} is unsigned — " +
                            "every entry must be signed by the pinned signer"
                    )
                val certSet = certs.toSet()
                val existing = signerCerts
                if (existing == null) {
                    signerCerts = certSet
                } else if (existing != certSet) {
                    throw PluginVerificationException(
                        "Plugin JAR ${pluginJar.name} entries are signed by different certificate sets"
                    )
                }
            }

            val signers = signerCerts
                ?: throw PluginVerificationException("Plugin JAR ${pluginJar.name} is unsigned")
            for (cert in signers) {
                val fingerprint = certificateSha256(cert)
                if (fingerprint !in trustedNormalized) {
                    throw PluginVerificationException(
                        "Plugin JAR ${pluginJar.name} signer is not trusted " +
                            "(SHA-256 ${formatFingerprint(fingerprint)} is not in the pinned set)"
                    )
                }
            }
            return pluginClassName
        }
    }

    companion object {
        /** Manifest attribute naming the [SiteExtractor] implementation class. */
        const val MANIFEST_PLUGIN_CLASS = "Snaptube-Plugin-Class"

        /** SHA-256 fingerprint (lowercase hex) of a signing certificate. */
        fun certificateSha256(cert: Certificate): String {
            val digest = MessageDigest.getInstance("SHA-256").digest(cert.encoded)
            return digest.joinToString("") { "%02x".format(it) }
        }

        /** The signer fingerprints of a JAR's first signed entry (empty if unsigned). */
        fun signerFingerprints(jarFile: File): Set<String> {
            JarFile(jarFile, true).use { jar ->
                val entries = jar.entries()
                while (entries.hasMoreElements()) {
                    val entry = entries.nextElement()
                    if (entry.isDirectory || isSignatureFile(entry.name)) continue
                    jar.getInputStream(entry).use { input -> input.readBytes() }
                    val certs = entry.certificates ?: continue
                    return certs.map { certificateSha256(it) }.toSet()
                }
            }
            return emptySet()
        }

        internal fun normalizeFingerprint(fingerprint: String): String =
            fingerprint.lowercase().filter { it in '0'..'9' || it in 'a'..'f' }

        internal fun formatFingerprint(hex: String): String =
            hex.chunked(2).joinToString(":")

        internal fun isSignatureFile(entryName: String): Boolean {
            val upper = entryName.uppercase()
            if (!upper.startsWith("META-INF/")) return false
            val leaf = upper.removePrefix("META-INF/")
            if (leaf.contains('/')) return false
            return leaf == "MANIFEST.MF" ||
                leaf.endsWith(".SF") ||
                leaf.endsWith(".RSA") ||
                leaf.endsWith(".DSA") ||
                leaf.endsWith(".EC") ||
                leaf.startsWith("SIG-")
        }

        /** Human-readable signer summary for diagnostics (subject DN when X.509). */
        fun describeCertificate(cert: Certificate): String =
            if (cert is X509Certificate) cert.subjectX500Principal.name else cert.type
    }
}
