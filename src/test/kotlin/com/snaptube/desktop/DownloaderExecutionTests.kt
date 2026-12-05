package com.snaptube.desktop

import com.snaptube.desktop.engine.HlsDownloader
import com.snaptube.desktop.engine.MtDownloadRequest
import com.snaptube.desktop.engine.MtDownloader
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpHeaders
import io.ktor.http.HttpStatusCode
import io.ktor.http.headersOf
import kotlinx.coroutines.runBlocking
import java.io.File
import java.io.RandomAccessFile
import java.nio.file.Files
import java.util.concurrent.ConcurrentLinkedQueue
import javax.crypto.Cipher
import javax.crypto.spec.IvParameterSpec
import javax.crypto.spec.SecretKeySpec
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertFalse
import kotlin.test.assertTrue

/**
 * K5-E: end-to-end EXECUTION tests for the download engines (the existing
 * MtDownloaderTests / HlsAndPairingTests cover the pure models only).
 *
 * Both downloaders take an injected Ktor [HttpClient] (MtDownloader.kt:
 * `class MtDownloader(private val httpClient: HttpClient)`;
 * HlsDownloader.kt: `class HlsDownloader(private val httpClient: HttpClient,
 * private val remuxer: HlsRemuxer? = null)`), so the fake transport is a
 * Ktor MockEngine — the same fake pattern the repo already uses in
 * SignatureDeciphererTests / SabrPlaybackIntegrationTests. No network.
 */
class DownloaderExecutionTests {

    // ------------------------------------------------------------ fake server

    /**
     * In-process HTTP range server over [data]: honours `Range: bytes=s-e`
     * with 206 + Content-Range, records every Range header it receives.
     */
    private class FakeRangeServer(val data: ByteArray) {
        val requestedRanges = ConcurrentLinkedQueue<String>()

        val engine = MockEngine { request ->
            val range = request.headers[HttpHeaders.Range]
            requestedRanges += (range ?: "<none>")
            if (range == null) {
                respond(data, status = HttpStatusCode.OK)
            } else {
                val spec = range.removePrefix("bytes=")
                val start = spec.substringBefore('-').toInt()
                val end = spec.substringAfter('-').toInt()
                val slice = data.copyOfRange(start, end + 1)
                respond(
                    slice,
                    status = HttpStatusCode.PartialContent,
                    headers = headersOf(
                        HttpHeaders.ContentRange,
                        "bytes $start-$end/${data.size}"
                    )
                )
            }
        }

        /** Recorded ranges as (start, endInclusive) pairs, excluding the 0-0 probe. */
        fun workerRanges(): List<Pair<Int, Int>> = requestedRanges
            .filter { it.startsWith("bytes=") && it != "bytes=0-0" }
            .map {
                val spec = it.removePrefix("bytes=")
                spec.substringBefore('-').toInt() to spec.substringAfter('-').toInt()
            }
    }

    private fun payload(size: Int): ByteArray = ByteArray(size) { (it % 251).toByte() }

    // ------------------------------------------------------------ MtDownloader

    @Test
    fun mtDownloaderFullDownloadProducesExactBytes() = runBlocking {
        val dir = Files.createTempDirectory("mt-full").toFile()
        try {
            val data = payload(200_000)
            val server = FakeRangeServer(data)
            val downloader = MtDownloader(HttpClient(server.engine))
            val output = File(dir, "out.bin")
            val sections = File(dir, "out.sections.json")

            val result = downloader.download(
                MtDownloadRequest(
                    url = "http://fake.test/file.bin",
                    outputFile = output,
                    sectionsFile = sections,
                    threads = 4
                )
            ) { }

            assertEquals(output, result)
            assertContentEquals(data, output.readBytes())
            // Success deletes the resume-state file.
            assertFalse(sections.exists(), "sections file must be deleted on success")
            // The size probe (Range: bytes=0-0) ran, and workers fetched ranges.
            assertTrue(server.requestedRanges.contains("bytes=0-0"), "probe missing: ${server.requestedRanges}")
            assertTrue(server.workerRanges().isNotEmpty(), "no ranged workers ran")
            // Worker ranges cover the whole file with no gap (the scheduler
            // may resize/split live workers, so ranges may overlap; a gap
            // would mean bytes nobody fetched).
            var coveredEnd = -1
            for ((start, end) in server.workerRanges().sortedBy { it.first }) {
                assertTrue(start <= coveredEnd + 1, "gap before range $start-$end")
                coveredEnd = maxOf(coveredEnd, end)
            }
            assertEquals(data.size - 1, coveredEnd)
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun mtDownloaderResumeFetchesOnlyMissingRanges() = runBlocking {
        val dir = Files.createTempDirectory("mt-resume").toFile()
        try {
            val data = payload(120_000)
            val alreadyHave = 50_000
            val output = File(dir, "out.bin")
            val sections = File(dir, "out.sections.json")

            // Pre-existing partial download: correct prefix bytes, file
            // pre-sized to the total (tryResume requires
            // sections.lastSectionEnd <= fileLength <= total), and the
            // sections file in the LEGACY object shape
            // {"total":<long>,"sections":[...]} that pre-K7 builds
            // wrote — the tolerant one-time read path (K7-A3); new
            // files use the original's bare-array shape (next test).
            RandomAccessFile(output, "rw").use { raf ->
                raf.write(data, 0, alreadyHave)
                raf.setLength(data.size.toLong())
            }
            sections.writeText(
                """{"total":${data.size},"sections":[{"start":0,"length":$alreadyHave}]}"""
            )

            val server = FakeRangeServer(data)
            val downloader = MtDownloader(HttpClient(server.engine))
            downloader.download(
                MtDownloadRequest(
                    url = "http://fake.test/file.bin",
                    outputFile = output,
                    sectionsFile = sections,
                    threads = 3
                )
            ) { }

            assertContentEquals(data, output.readBytes())
            assertFalse(sections.exists(), "sections file must be deleted on success")

            // Resume skips the probe entirely...
            assertFalse(
                server.requestedRanges.contains("bytes=0-0"),
                "resume must not re-probe: ${server.requestedRanges}"
            )
            // ...and every fetched range lies inside the missing tail.
            val ranges = server.workerRanges()
            assertTrue(ranges.isNotEmpty(), "resume fetched nothing")
            for ((start, end) in ranges) {
                assertTrue(start >= alreadyHave, "range $start-$end overlaps the resumed prefix")
                assertTrue(end < data.size, "range $start-$end overruns the file")
            }
            // The fetched ranges cover [alreadyHave, size) with no gap.
            var coveredEnd = alreadyHave - 1
            for ((start, end) in ranges.sortedBy { it.first }) {
                assertTrue(start <= coveredEnd + 1, "gap before range $start-$end")
                coveredEnd = maxOf(coveredEnd, end)
            }
            assertEquals(data.size - 1, coveredEnd)
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun mtDownloaderResumeBareArrayShape() = runBlocking {
        // K7-A3: the original's resume state is the BARE array
        // [{"start":…,"length":…}] (doc 05 §6.3). A bare-array sections
        // file carries no total, so the resumed download re-probes
        // (bytes=0-0) and validates the probed total against the
        // recorded sections before fetching only the missing tail.
        val dir = Files.createTempDirectory("mt-resume-bare").toFile()
        try {
            val data = payload(120_000)
            val alreadyHave = 50_000
            val output = File(dir, "out.bin")
            val sections = File(dir, "out.sections.json")
            RandomAccessFile(output, "rw").use { raf ->
                raf.write(data, 0, alreadyHave)
                raf.setLength(data.size.toLong())
            }
            sections.writeText("""[{"start":0,"length":$alreadyHave}]""")

            val server = FakeRangeServer(data)
            val downloader = MtDownloader(HttpClient(server.engine))
            downloader.download(
                MtDownloadRequest(
                    url = "http://fake.test/file.bin",
                    outputFile = output,
                    sectionsFile = sections,
                    threads = 3
                )
            ) { }

            assertContentEquals(data, output.readBytes())
            assertFalse(sections.exists(), "sections file must be deleted on success")
            assertTrue(
                server.requestedRanges.contains("bytes=0-0"),
                "bare-array resume must probe for the total: ${server.requestedRanges}"
            )
            val ranges = server.workerRanges()
            assertTrue(ranges.isNotEmpty(), "resume fetched nothing")
            for ((start, end) in ranges) {
                assertTrue(start >= alreadyHave, "range $start-$end overlaps the resumed prefix")
                assertTrue(end < data.size, "range $start-$end overruns the file")
            }
        } finally {
            dir.deleteRecursively()
        }
    }

    // ------------------------------------------------------------ HlsDownloader

    /** URL-path -> (content, status) fake HLS origin; records requested paths. */
    private class FakeHlsOrigin(val routes: Map<String, ByteArray>) {
        val requestedPaths = ConcurrentLinkedQueue<String>()

        val engine = MockEngine { request ->
            val path = request.url.encodedPath
            requestedPaths += path
            val body = routes[path]
            if (body == null) {
                respond("", status = HttpStatusCode.NotFound)
            } else {
                respond(body, status = HttpStatusCode.OK)
            }
        }
    }

    @Test
    fun hlsDownloaderMasterPlaylistSelectsMedianVariantAndConcatenatesTs() = runBlocking {
        val dir = Files.createTempDirectory("hls-plain").toFile()
        try {
            val segA = ByteArray(500) { (it % 253).toByte() }
            val segB = ByteArray(700) { (200 - (it % 199)).toByte() }
            val master = """
                #EXTM3U
                #EXT-X-STREAM-INF:BANDWIDTH=100,CODECS="avc1.4d401f",RESOLUTION=640x360
                low.m3u8
                #EXT-X-STREAM-INF:BANDWIDTH=300,CODECS="avc1.4d401f",RESOLUTION=1280x720
                high.m3u8
                #EXT-X-STREAM-INF:BANDWIDTH=200,CODECS="avc1.4d401f",RESOLUTION=854x480
                mid.m3u8
            """.trimIndent()
            val media = """
                #EXTM3U
                #EXT-X-VERSION:3
                #EXT-X-TARGETDURATION:10
                #EXT-X-MEDIA-SEQUENCE:0
                #EXTINF:10,
                segA.ts
                #EXTINF:10,
                segB.ts
                #EXT-X-ENDLIST
            """.trimIndent()
            val origin = FakeHlsOrigin(
                mapOf(
                    "/master.m3u8" to master.toByteArray(),
                    "/mid.m3u8" to media.toByteArray(),
                    "/segA.ts" to segA,
                    "/segB.ts" to segB
                )
            )
            val output = File(dir, "out.ts")
            val progress = mutableListOf<Float>()
            HlsDownloader(HttpClient(origin.engine)).download(
                playlistUrl = "http://hls.test/master.m3u8",
                headers = emptyMap(),
                outputFile = output,
                workers = 2
            ) { progress += it }

            // Median bandwidth (sorted 100/200/300 -> index 1) is mid.m3u8;
            // .ts output is the plain concatenation, no remux.
            assertContentEquals(segA + segB, output.readBytes())
            assertTrue(origin.requestedPaths.contains("/mid.m3u8"))
            assertFalse(origin.requestedPaths.contains("/low.m3u8"))
            assertFalse(origin.requestedPaths.contains("/high.m3u8"))
            assertEquals(1f, progress.lastOrNull())
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun hlsDownloaderDecryptsAes128SegmentWithSequenceNumberIv() = runBlocking {
        val dir = Files.createTempDirectory("hls-aes").toFile()
        try {
            // AES-128 key served from the playlist's EXT-X-KEY URI.
            val keyBytes = ByteArray(16) { (it * 7 + 3).toByte() }
            val plainSeg0 = ByteArray(320) { (it % 241).toByte() }
            val plainSeg1 = ByteArray(100) { (255 - it).toByte() }

            // The encrypted segment is the SECOND segment; the playlist sets
            // MEDIA-SEQUENCE 5, so its sequence number is 6. The playlist
            // carries NO IV attribute, so HlsDownloader derives the IV from
            // the sequence number (its documented s4.2 behaviour: the
            // sequence's binary string left-padded with '0' to 16 chars, as
            // UTF-8 bytes). 6 in binary is "110" -> "0000000000000110".
            // The ciphertext here is produced with the JDK's Cipher (not by
            // any code under test) under exactly that IV.
            val iv = "110".padStart(16, '0').toByteArray(Charsets.UTF_8)
            assertEquals(16, iv.size)
            val cipher = Cipher.getInstance("AES/CBC/PKCS5Padding")
            cipher.init(Cipher.ENCRYPT_MODE, SecretKeySpec(keyBytes, "AES"), IvParameterSpec(iv))
            val encryptedSeg1 = cipher.doFinal(plainSeg1)

            val media = """
                #EXTM3U
                #EXT-X-VERSION:3
                #EXT-X-TARGETDURATION:10
                #EXT-X-MEDIA-SEQUENCE:5
                #EXTINF:10,
                seg0.ts
                #EXT-X-KEY:METHOD=AES-128,URI="key.bin"
                #EXTINF:10,
                seg1.ts
                #EXT-X-ENDLIST
            """.trimIndent()
            val origin = FakeHlsOrigin(
                mapOf(
                    "/media.m3u8" to media.toByteArray(),
                    "/seg0.ts" to plainSeg0,
                    "/seg1.ts" to encryptedSeg1,
                    "/key.bin" to keyBytes
                )
            )
            val output = File(dir, "out.ts")
            HlsDownloader(HttpClient(origin.engine)).download(
                playlistUrl = "http://hls.test/media.m3u8",
                headers = emptyMap(),
                outputFile = output,
                workers = 2
            ) { }

            // Merged output: clear segment verbatim + decrypted segment.
            assertContentEquals(plainSeg0 + plainSeg1, output.readBytes())
            assertTrue(origin.requestedPaths.contains("/key.bin"))
        } finally {
            dir.deleteRecursively()
        }
    }

    @Test
    fun hlsDownloaderDecryptsAes128SegmentWithExplicitIvAttributeRawUtf8Bytes() = runBlocking {
        val dir = Files.createTempDirectory("hls-aes-iv").toFile()
        try {
            val keyBytes = ByteArray(16) { (it * 5 + 11).toByte() }
            val plain = ByteArray(256) { (it % 239).toByte() }

            // Explicit-IV execution (the K5-corrected §4.2 semantics):
            // when EXT-X-KEY carries an IV attribute, HlsDownloader uses
            // the attribute STRING's raw UTF-8 bytes as the IV — it does
            // NOT hex-decode it (the attribute below is not even valid
            // hex) and does NOT fall back to the sequence-number IV.
            // The attribute is exactly 16 ASCII characters, so its raw
            // UTF-8 bytes are a valid 16-byte AES IV. The ciphertext is
            // produced with the JDK's Cipher (not by any code under
            // test) under exactly those bytes: if the downloader
            // hex-decoded the attribute or used the sequence IV instead,
            // decryption would fail or yield different bytes.
            val ivAttribute = "explicit-iv-1234"
            assertEquals(16, ivAttribute.length)
            val iv = ivAttribute.toByteArray(Charsets.UTF_8)
            assertEquals(16, iv.size)
            val cipher = Cipher.getInstance("AES/CBC/PKCS5Padding")
            cipher.init(Cipher.ENCRYPT_MODE, SecretKeySpec(keyBytes, "AES"), IvParameterSpec(iv))
            val encrypted = cipher.doFinal(plain)

            val media = """
                #EXTM3U
                #EXT-X-VERSION:3
                #EXT-X-TARGETDURATION:10
                #EXT-X-MEDIA-SEQUENCE:0
                #EXT-X-KEY:METHOD=AES-128,URI="key.bin",IV=$ivAttribute
                #EXTINF:10,
                seg0.ts
                #EXT-X-ENDLIST
            """.trimIndent()
            val origin = FakeHlsOrigin(
                mapOf(
                    "/media.m3u8" to media.toByteArray(),
                    "/seg0.ts" to encrypted,
                    "/key.bin" to keyBytes
                )
            )
            val output = File(dir, "out.ts")
            HlsDownloader(HttpClient(origin.engine)).download(
                playlistUrl = "http://hls.test/media.m3u8",
                headers = emptyMap(),
                outputFile = output,
                workers = 2
            ) { }

            assertContentEquals(plain, output.readBytes())
            assertTrue(origin.requestedPaths.contains("/key.bin"))
        } finally {
            dir.deleteRecursively()
        }
    }
}
