package com.snaptube.desktop.extractor.wandoujia

import io.ktor.client.HttpClient
import io.ktor.client.request.get
import io.ktor.client.statement.bodyAsBytes

/**
 * Wave K8.3-G6 — the mixed-list / feed fetch client (doc 15 §1.5,
 * `NetworkMixedListFragment` + its injected `o.ut5` producer).
 *
 * Evidence shape: the fragment holds a **server-supplied URL**
 * (fragment argument `"url"`) and a `nextOffset` cursor string, and
 * loads via `ut5.d(url, nextOffset, …, direction == 0, cacheControl)`;
 * each response is a Wire [ListPageResponse] whose `nextOffset`
 * becomes the next cursor. The fragment's own argument/cursor flow is
 * recovered; **`o.ut5`'s internal request construction is NOT** — no
 * deposited source for `ut5` was part of this wave's evidence, so how
 * the cursor is combined with the URL on the wire (query parameter
 * name, encoding) is not evidenced and is NOT invented here.
 *
 * The client therefore takes the COMPLETE URL verbatim from the
 * caller (the server-supplied page URL, exactly as the fragment's
 * argument supplies it) and decodes the response bytes into the
 * protomodel models. Pagination is the caller's composition: read
 * [ListPageResponse.nextOffset] from one page and supply the next
 * complete URL the server gave for it. The transport is an injectable
 * seam; the shipped implementation is the app's Ktor stack.
 */
fun interface MixedListTransport {
    /** GET [url] (verbatim, server-supplied) and return the raw page bytes. */
    suspend fun get(url: String): ByteArray
}

/** Ktor-backed [MixedListTransport] over the app's existing HTTP stack. */
class KtorMixedListTransport(private val httpClient: HttpClient) : MixedListTransport {
    override suspend fun get(url: String): ByteArray =
        httpClient.get(url).bodyAsBytes()
}

class MixedListClient(private val transport: MixedListTransport) {

    /** Fetch one feed page from its complete server-supplied [url]. */
    suspend fun fetchPage(url: String): ListPageResponse =
        ListPageResponse.decode(transport.get(url))

    /** Fetch a multi-tab response from its complete server-supplied [url]. */
    suspend fun fetchTabs(url: String): TabResponse =
        TabResponse.decode(transport.get(url))
}
