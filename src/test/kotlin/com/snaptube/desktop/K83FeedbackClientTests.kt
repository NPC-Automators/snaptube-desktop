package com.snaptube.desktop

import com.snaptube.desktop.platform.FeedbackClient
import com.snaptube.desktop.platform.FeedbackComment
import com.snaptube.desktop.platform.FeedbackCreateUpdateRequest
import com.snaptube.desktop.platform.FeedbackHosts
import com.snaptube.desktop.platform.FeedbackHttpRequest
import com.snaptube.desktop.platform.FeedbackTicket
import com.snaptube.desktop.platform.FeedbackTransport
import com.snaptube.desktop.platform.FileFeedbackApiPreference
import com.snaptube.desktop.platform.InMemoryFeedbackApiPreference
import kotlinx.coroutines.runBlocking
import java.io.File
import java.nio.file.Files
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertTrue

/**
 * Wave K8.3-G7 — feedback client: host selection EXACTLY per `o.pdd`
 * (deposited `o/pdd.java`), request shapes per `o.hp3` / `o.qq3`
 * annotations, and the two-step upload-then-create ordering — all
 * against a recording fake transport (no network).
 */
class K83FeedbackClientTests {

    private class RecordingTransport(
        private val responder: (FeedbackHttpRequest) -> String = { "{}" }
    ) : FeedbackTransport {
        val requests = mutableListOf<FeedbackHttpRequest>()
        override suspend fun execute(request: FeedbackHttpRequest): String {
            requests += request
            return responder(request)
        }
    }

    // ------------------------------------------------------------ host selection (o.pdd)

    @Test
    fun hostSelectionDefaultsToProduction() {
        // No stored value -> getString("api", "online") -> "online" -> production.
        assertEquals(
            "https://api.thejeu.com",
            FeedbackHosts.ticketBaseUrl(InMemoryFeedbackApiPreference(null))
        )
        assertEquals(
            "https://api.thejeu.com",
            FeedbackHosts.ticketBaseUrl(InMemoryFeedbackApiPreference("online"))
        )
    }

    @Test
    fun hostSelectionAnyOtherValueIsStaging() {
        // pdd.i() is TextUtils.equals("online", value): anything else -> staging.
        for (value in listOf("staging", "offline", "", "ONLINE", " online")) {
            assertEquals(
                "https://staging.api.snappea.com",
                FeedbackHosts.ticketBaseUrl(InMemoryFeedbackApiPreference(value)),
                "value=$value"
            )
        }
    }

    @Test
    fun filePreferenceReadsApiKeyFromPrefsNamedFile() {
        val dir = Files.createTempDirectory("fb-prefs").toFile()
        try {
            assertEquals(
                "https://api.thejeu.com",
                FeedbackHosts.ticketBaseUrl(FileFeedbackApiPreference(dir))
            )
            File(dir, FileFeedbackApiPreference.FILE_NAME).writeText("api=staging\n")
            assertEquals(
                "https://staging.api.snappea.com",
                FeedbackHosts.ticketBaseUrl(FileFeedbackApiPreference(dir))
            )
            assertEquals("com.snaptube.premium", FeedbackHosts.PREFS_FILE)
            assertEquals("com.snaptube.premium.properties", FileFeedbackApiPreference.FILE_NAME)
        } finally {
            dir.deleteRecursively()
        }
    }

    // ------------------------------------------------------------ request shapes (o.hp3)

    @Test
    fun createTicketShape() = runBlocking {
        val transport = RecordingTransport { """{"code":0,"message":"ok","data":"1"}""" }
        val client = FeedbackClient(transport)
        val response = client.createTicket(
            app = "snaptube", udid = "udid-1", uid = "uid-1",
            request = FeedbackCreateUpdateRequest(
                FeedbackTicket(subject = "help", comment = FeedbackComment(body = "broken"))
            )
        )
        assertEquals(0, response.code)
        val req = transport.requests.single()
        assertEquals("POST", req.method)
        assertEquals(
            "https://api.thejeu.com/bc-user-growth-ops-server/api/ticket/create" +
                "?app=snaptube&u=udid-1&uid=uid-1",
            req.url
        )
        val body = req.body ?: ""
        assertTrue(body.contains("\"ticket\""), body)
        assertTrue(body.contains("\"subject\":\"help\""), body)
        assertTrue(body.contains("\"body\":\"broken\""), body)
    }

    @Test
    fun searchCommentsUnreadUpdateShapes() = runBlocking {
        val transport = RecordingTransport { req ->
            when {
                req.url.contains("/search") -> """{"results":[],"count":0}"""
                req.url.contains("/comment/get") -> """{"comments":[],"count":0}"""
                req.url.contains("/unread") -> """{"code":0,"data":{"unread_count":3}}"""
                else -> """{"code":"0","data":"done"}"""
            }
        }
        val client = FeedbackClient(transport)
        client.searchTickets(app = "snaptube", query = "my query", udid = "udid-1")
        client.getComments(app = "snaptube", ticketId = 42L)
        val unread = client.getUnread(app = "snaptube", udid = "udid-1")
        client.updateTicket(
            app = "snaptube", ticketId = 42L, uid = "uid-1",
            request = FeedbackCreateUpdateRequest(FeedbackTicket(comment = FeedbackComment(body = "more")))
        )
        assertEquals(3, unread.data?.unReadCount)
        val (search, comments, unreadReq, update) = transport.requests
        assertEquals("GET", search.method)
        assertEquals(
            "https://api.thejeu.com/bc-user-growth-ops-server/api/ticket/search" +
                "?app=snaptube&query=my%20query&u=udid-1",
            search.url
        )
        assertEquals("GET", comments.method)
        assertEquals(
            "https://api.thejeu.com/bc-user-growth-ops-server/api/ticket/comment/get" +
                "?app=snaptube&ticketId=42",
            comments.url
        )
        assertEquals("GET", unreadReq.method)
        assertEquals(
            "https://api.thejeu.com/bc-user-growth-ops-server/api/ticket/unread" +
                "?app=snaptube&u=udid-1",
            unreadReq.url
        )
        assertEquals("PUT", update.method)
        assertEquals(
            "https://api.thejeu.com/bc-user-growth-ops-server/api/ticket/update" +
                "?app=snaptube&ticketId=42&uid=uid-1",
            update.url
        )
        assertTrue((update.body ?: "").contains("\"body\":\"more\""))
    }

    @Test
    fun stagingPreferenceRoutesTicketCallsToStagingHost() = runBlocking {
        val transport = RecordingTransport { """{"code":0}""" }
        val client = FeedbackClient(transport, InMemoryFeedbackApiPreference("staging"))
        client.getUnread(app = "snaptube", udid = "u")
        assertTrue(
            transport.requests.single().url.startsWith("https://staging.api.snappea.com/"),
            transport.requests.single().url
        )
    }

    // ------------------------------------------------------------ two-step upload (o.qq3)

    @Test
    fun uploadThenCreateOrderingAndTokenAttachment() = runBlocking {
        val transport = RecordingTransport { req ->
            when {
                req.url.contains("/api/v2/uploads.json") ->
                    """{"upload":{"token":"tok-abc","attachment":{"id":7,"file_name":"a.png"}}}"""
                req.url.contains("/ticket/create") -> """{"code":0,"data":"9"}"""
                else -> "{}"
            }
        }
        val client = FeedbackClient(transport)
        client.createTicketWithAttachments(
            app = "snaptube", udid = "udid-1", uid = "uid-1",
            request = FeedbackCreateUpdateRequest(
                FeedbackTicket(subject = "s", comment = FeedbackComment(body = "b"))
            ),
            attachments = listOf("a.png" to "/tmp/a.png")
        )
        // Ordering: the upload MUST precede the create.
        assertEquals(2, transport.requests.size)
        val (upload, create) = transport.requests
        assertEquals("POST", upload.method)
        // qq3's base is the SEPARATE aquila-space literal from pdd.g().
        assertEquals(
            "https://aquila-space.zendesk.com/api/v2/uploads.json?filename=a.png",
            upload.url
        )
        assertEquals("/tmp/a.png", upload.body)
        // The server-returned token is attached as the comment's uploads.
        val createBody = create.body ?: ""
        assertTrue(createBody.contains("\"uploads\":[\"tok-abc\"]"), createBody)
    }

    @Test
    fun uploadWithExistingTokenPassesItAsQueryParam() = runBlocking {
        val transport = RecordingTransport { """{"upload":{"token":"tok-2"}}""" }
        val client = FeedbackClient(transport)
        val result = client.uploadAttachment("b.png", "/tmp/b.png", token = "tok-1")
        assertEquals("tok-2", result.upload?.token)
        assertEquals(
            "https://aquila-space.zendesk.com/api/v2/uploads.json?filename=b.png&token=tok-1",
            transport.requests.single().url
        )
    }
}
