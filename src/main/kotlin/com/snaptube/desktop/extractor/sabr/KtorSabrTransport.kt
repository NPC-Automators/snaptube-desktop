package com.snaptube.desktop.extractor.sabr

import io.ktor.client.HttpClient
import io.ktor.client.request.header
import io.ktor.client.request.preparePost
import io.ktor.client.request.setBody
import io.ktor.client.statement.bodyAsChannel
import io.ktor.http.ContentType
import io.ktor.http.content.ByteArrayContent
import io.ktor.utils.io.jvm.javaio.toInputStream
import java.io.InputStream

/**
 * Wave K4c - the Ktor-backed [SabrTransport]: POST the raw UMP request
 * body with the helper's headers and return the response body as a
 * blocking [InputStream] for the (blocking) UMP stream parser.
 *
 * The request is issued with `preparePost` + `execute()` (the same
 * streaming shape [com.snaptube.desktop.engine.MtDownloader] uses with
 * `prepareGet`), and the response channel is bridged with
 * `io.ktor.utils.io.jvm.javaio.toInputStream` (ktor-io JVM, Ktor
 * 3.6.2). The returned stream owns the response: the caller (the
 * request helper) closes it with `use`, which completes the response
 * body consumption. No status check is applied - the original's
 * host-bridged transport surfaces the response stream to the parser
 * the same way, and a non-UMP body simply parses as an empty/truncated
 * response in the helper's ladder.
 */
class KtorSabrTransport(private val client: HttpClient) : SabrTransport {

    override suspend fun post(url: String, headers: Map<String, String>, body: ByteArray): InputStream {
        // Content-Type travels on the body, not as a plain header: Ktor
        // drops a manually-set Content-Type header when the body defines
        // none (CI run 46881452923: the wire request carried no
        // Content-Type at all).
        val contentType = headers.entries
            .firstOrNull { it.key.equals("Content-Type", ignoreCase = true) }?.value
        val response = client.preparePost(url) {
            for ((name, value) in headers) {
                if (name.equals("Content-Type", ignoreCase = true)) continue
                header(name, value)
            }
            if (contentType != null) {
                setBody(ByteArrayContent(body, ContentType.parse(contentType)))
            } else {
                setBody(body)
            }
        }.execute()
        return response.bodyAsChannel().toInputStream()
    }
}
