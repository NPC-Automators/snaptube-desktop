package com.snaptube.desktop.platform

import io.ktor.client.HttpClient
import io.ktor.client.request.get
import io.ktor.client.request.post
import io.ktor.client.request.put
import io.ktor.client.request.setBody
import io.ktor.client.statement.bodyAsText
import io.ktor.http.ContentType
import io.ktor.http.contentType
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import java.io.File
import java.net.URLEncoder

/**
 * Wave K8.3-G7 — the feedback (Zendesk-shaped ticket) client, ported
 * from the recovered contract:
 *
 *  - Host selection EXACTLY per `o.pdd.c()` / `o.pdd.i()` (full-dex
 *    deposit `o/pdd.java`, doc 27 §2): `pdd.c()` returns
 *    `https://api.thejeu.com` when `pdd.i()` is true, else
 *    `https://staging.api.snappea.com`; `pdd.i()` is
 *    `TextUtils.equals("online", prefs.getString("api", "online"))`
 *    over the SharedPreferences file `hz7.a` =
 *    `"com.snaptube.premium"`. So: stored value exactly `"online"`
 *    (or absent — the default) ⇒ production; ANY other stored value
 *    ⇒ staging. It is a LOCAL preference, not remote config.
 *  - Ticket surface per the Retrofit interface `o.hp3` (deposited):
 *    create/search/comment-get/unread/update with the EXACT paths and
 *    query-parameter names of the annotations (see each method).
 *  - Attachment upload per `o.qq3`: `POST /api/v2/uploads.json` on the
 *    SEPARATE literal base `https://aquila-space.zendesk.com` (set in
 *    `pdd.g()` for the qq3 Retrofit instance — NOT the pdd.c() host),
 *    query `filename` + nullable `token`, body = the filePath string
 *    (the recovered `@Body String` shape). Two-step flow (doc 14
 *    §4.2): upload first, receive `UploadResult.upload.token`, attach
 *    the token to the ticket's comment `uploads` — the token is a
 *    runtime value returned by the server, never a constant here.
 *  - Payload models per `com.wandoujia.feedback.model.*` (deposited
 *    Gson models): only the recovered fields are modelled, with their
 *    recovered `@SerializedName`s. Fields the evidence does not give
 *    are not invented (see the Wave K8.3 doc bound).
 */

// ------------------------------------------------------------------
// Host selection (o.pdd)
// ------------------------------------------------------------------

/**
 * The desktop role of the original's SharedPreferences file
 * `com.snaptube.premium`: reads the `"api"` key. Implementations
 * return null when nothing is stored (the `"online"` default then
 * applies, per `getString("api", "online")`).
 */
fun interface FeedbackApiPreference {
    fun storedApiValue(): String?
}

/** In-memory preference (tests / hosts without a store). */
class InMemoryFeedbackApiPreference(@Volatile var value: String? = null) : FeedbackApiPreference {
    override fun storedApiValue(): String? = value
}

/**
 * File-backed preference in the SharedPreferences role: a
 * `key=value` properties file named after the original's prefs file
 * (`com.snaptube.premium.properties` — the desktop file FORMAT is a
 * modelling choice; the file NAME, key and default are the original's).
 */
class FileFeedbackApiPreference(private val dir: File) : FeedbackApiPreference {
    override fun storedApiValue(): String? {
        val file = File(dir, FILE_NAME)
        if (!file.isFile) return null
        return runCatching {
            file.readLines().firstOrNull { it.startsWith("api=") }
                ?.substringAfter("api=")?.trim()?.ifEmpty { null }
        }.getOrNull()
    }

    companion object {
        const val FILE_NAME = "com.snaptube.premium.properties"
    }
}

object FeedbackHosts {
    /** `o.pdd.c()` production literal. */
    const val PRODUCTION = "https://api.thejeu.com"

    /** `o.pdd.c()` staging literal. */
    const val STAGING = "https://staging.api.snappea.com"

    /** `pdd.g()`'s literal base for the `o.qq3` upload Retrofit instance. */
    const val UPLOAD_BASE = "https://aquila-space.zendesk.com"

    /** SharedPreferences file name (`hz7.a`), key and default (`pdd.i()`). */
    const val PREFS_FILE = "com.snaptube.premium"
    const val PREF_KEY_API = "api"
    const val PREF_DEFAULT_API = "online"

    /** `pdd.i()`: true iff the stored value is exactly `"online"`. */
    fun isOnline(preference: FeedbackApiPreference): Boolean =
        (preference.storedApiValue() ?: PREF_DEFAULT_API) == PREF_DEFAULT_API

    /** `pdd.c()`: the ticket-API base URL for the current preference. */
    fun ticketBaseUrl(preference: FeedbackApiPreference): String =
        if (isOnline(preference)) PRODUCTION else STAGING
}

// ------------------------------------------------------------------
// Payload models (com.wandoujia.feedback.model, recovered fields only)
// ------------------------------------------------------------------

@Serializable
data class FeedbackRequester(
    val email: String? = null,
    val name: String? = null
)

@Serializable
data class FeedbackCustomField(
    val id: Long = 0,
    val value: JsonElement? = null
)

@Serializable
data class FeedbackAttachment(
    val id: Long = 0,
    @SerialName("file_name") val fileName: String? = null,
    @SerialName("content_url") val contentUrl: String? = null,
    @SerialName("content_type") val contentType: String? = null,
    val size: Long = 0,
    val width: Int = 0,
    val height: Int = 0
)

@Serializable
data class FeedbackComment(
    @SerialName("author_id") val authorId: Long? = null,
    val body: String? = null,
    val role: String? = null,
    /** Upload TOKENS attached to this comment (the two-step flow's output). */
    val uploads: List<String>? = null,
    @SerialName("upload_detail") val uploadDetail: List<FeedbackAttachment>? = null,
    val attachments: List<FeedbackAttachment>? = null,
    @SerialName("created_at") val createdAt: Long? = null
)

@Serializable
data class FeedbackTicket(
    val comment: FeedbackComment? = null,
    @SerialName("custom_fields") val customFields: List<FeedbackCustomField>? = null,
    val requester: FeedbackRequester? = null,
    val subject: String? = null,
    val tags: List<String>? = null,
    val id: Long? = null
)

/** `FeedbackCreateUpdateRequest{ticket}` — the wrapper for create AND update. */
@Serializable
data class FeedbackCreateUpdateRequest(
    val ticket: FeedbackTicket? = null
)

@Serializable
data class FeedbackCreateResponse(
    val code: Int = 0,
    val message: String? = null,
    val data: String? = null
)

@Serializable
data class FeedbackUpdateResponse(
    val code: String? = null,
    val message: String? = null,
    val data: String = ""
)

@Serializable
data class FeedbackSearchResponse(
    val results: List<Result>? = null,
    val count: Long? = null
) {
    @Serializable
    data class Result(
        val id: Long = 0,
        val subject: String? = null,
        val description: String? = null,
        val zid: Long = 0,
        @SerialName("author_id") val authorId: Long? = null,
        @SerialName("updated_at") val updatedAt: Long? = null,
        @SerialName("created_at") val createdAt: Long? = null,
        @SerialName("custom_fields") val customFields: List<FeedbackCustomField>? = null
    )
}

@Serializable
data class FeedbackGetCommentResponse(
    val comments: List<FeedbackComment>? = null,
    val count: Long? = null
)

@Serializable
data class FeedbackUnReadResponse(
    val code: Int? = null,
    val message: String? = null,
    val data: Data? = null
) {
    @Serializable
    data class Data(
        @SerialName("ticket_id") val ticketId: Long? = null,
        val body: String? = null,
        val email: String? = null,
        @SerialName("unread_count") val unReadCount: Int? = null,
        @SerialName("author_id") val authorId: Long? = null,
        @SerialName("created_at") val createdAt: Long? = null,
        @SerialName("comment_id") val commentId: Int? = null
    )
}

@Serializable
data class FeedbackUploadData(
    val token: String? = null,
    val attachment: FeedbackAttachment? = null,
    val attachments: List<FeedbackAttachment>? = null
)

@Serializable
data class FeedbackUploadResult(
    val upload: FeedbackUploadData? = null
)

// ------------------------------------------------------------------
// Transport seam + client
// ------------------------------------------------------------------

/** One HTTP exchange for the feedback client (method, full URL, optional JSON body). */
data class FeedbackHttpRequest(
    val method: String,
    val url: String,
    val body: String? = null
)

/** Injectable transport behind the existing Ktor stack; tests fake it. */
fun interface FeedbackTransport {
    suspend fun execute(request: FeedbackHttpRequest): String
}

/** Ktor-backed transport (the shipped stack). */
class KtorFeedbackTransport(private val httpClient: HttpClient) : FeedbackTransport {
    override suspend fun execute(request: FeedbackHttpRequest): String {
        return when (request.method) {
            "GET" -> httpClient.get(request.url).bodyAsText()
            "PUT" -> httpClient.put(request.url) {
                request.body?.let { contentType(ContentType.Application.Json); setBody(it) }
            }.bodyAsText()
            else -> httpClient.post(request.url) {
                if (request.body != null) {
                    contentType(ContentType.Application.Json); setBody(request.body)
                }
            }.bodyAsText()
        }
    }
}

class FeedbackClient(
    private val transport: FeedbackTransport,
    private val apiPreference: FeedbackApiPreference = InMemoryFeedbackApiPreference()
) {
    private val json = Json { ignoreUnknownKeys = true; isLenient = true }

    /** `pdd.c()` for the current preference value. */
    fun ticketBaseUrl(): String = FeedbackHosts.ticketBaseUrl(apiPreference)

    private fun q(value: String): String =
        URLEncoder.encode(value, Charsets.UTF_8.name()).replace("+", "%20")

    private fun ticketUrl(path: String, query: String): String =
        "${ticketBaseUrl()}$path?$query"

    /** `hp3.e`: POST `/bc-user-growth-ops-server/api/ticket/create?app&u&uid`, body = the request wrapper. */
    suspend fun createTicket(
        app: String,
        udid: String,
        uid: String,
        request: FeedbackCreateUpdateRequest
    ): FeedbackCreateResponse {
        val text = transport.execute(
            FeedbackHttpRequest(
                "POST",
                ticketUrl(
                    "/bc-user-growth-ops-server/api/ticket/create",
                    "app=${q(app)}&u=${q(udid)}&uid=${q(uid)}"
                ),
                json.encodeToString(FeedbackCreateUpdateRequest.serializer(), request)
            )
        )
        return json.decodeFromString(FeedbackCreateResponse.serializer(), text)
    }

    /** `hp3.c`: GET `/bc-user-growth-ops-server/api/ticket/search?app&query&u`. */
    suspend fun searchTickets(
        app: String,
        query: String,
        udid: String
    ): FeedbackSearchResponse {
        val text = transport.execute(
            FeedbackHttpRequest(
                "GET",
                ticketUrl(
                    "/bc-user-growth-ops-server/api/ticket/search",
                    "app=${q(app)}&query=${q(query)}&u=${q(udid)}"
                )
            )
        )
        return json.decodeFromString(FeedbackSearchResponse.serializer(), text)
    }

    /** `hp3.d`: GET `/bc-user-growth-ops-server/api/ticket/comment/get?app&ticketId`. */
    suspend fun getComments(app: String, ticketId: Long): FeedbackGetCommentResponse {
        val text = transport.execute(
            FeedbackHttpRequest(
                "GET",
                ticketUrl(
                    "/bc-user-growth-ops-server/api/ticket/comment/get",
                    "app=${q(app)}&ticketId=$ticketId"
                )
            )
        )
        return json.decodeFromString(FeedbackGetCommentResponse.serializer(), text)
    }

    /** `hp3.a`: GET `/bc-user-growth-ops-server/api/ticket/unread?app&u`. */
    suspend fun getUnread(app: String, udid: String): FeedbackUnReadResponse {
        val text = transport.execute(
            FeedbackHttpRequest(
                "GET",
                ticketUrl(
                    "/bc-user-growth-ops-server/api/ticket/unread",
                    "app=${q(app)}&u=${q(udid)}"
                )
            )
        )
        return json.decodeFromString(FeedbackUnReadResponse.serializer(), text)
    }

    /** `hp3.b`: PUT `/bc-user-growth-ops-server/api/ticket/update?app&ticketId&uid`, body = the request wrapper. */
    suspend fun updateTicket(
        app: String,
        ticketId: Long,
        uid: String,
        request: FeedbackCreateUpdateRequest
    ): FeedbackUpdateResponse {
        val text = transport.execute(
            FeedbackHttpRequest(
                "PUT",
                ticketUrl(
                    "/bc-user-growth-ops-server/api/ticket/update",
                    "app=${q(app)}&ticketId=$ticketId&uid=${q(uid)}"
                ),
                json.encodeToString(FeedbackCreateUpdateRequest.serializer(), request)
            )
        )
        return json.decodeFromString(FeedbackUpdateResponse.serializer(), text)
    }

    /**
     * `qq3.a`: POST `https://aquila-space.zendesk.com/api/v2/uploads.json`
     * with query `filename` and (nullable) `token`, body = [filePath]
     * verbatim (the recovered `@Body String` shape). Returns the
     * parsed [FeedbackUploadResult]; its `upload.token` is the value
     * the two-step flow attaches to the ticket.
     */
    suspend fun uploadAttachment(
        fileName: String,
        filePath: String,
        token: String? = null
    ): FeedbackUploadResult {
        val query = buildString {
            append("filename=").append(q(fileName))
            if (token != null) append("&token=").append(q(token))
        }
        val text = transport.execute(
            FeedbackHttpRequest(
                "POST",
                "${FeedbackHosts.UPLOAD_BASE}/api/v2/uploads.json?$query",
                filePath
            )
        )
        return json.decodeFromString(FeedbackUploadResult.serializer(), text)
    }

    /**
     * The two-step flow (doc 14 §4.2/§4.3, `ZendeskMainViewModel`):
     * upload EVERY chosen file first (each upload's returned token is
     * collected), then create the ticket with the tokens attached as
     * the ticket comment's `uploads`. No token is ever fabricated: a
     * file whose upload returns no token contributes nothing.
     */
    suspend fun createTicketWithAttachments(
        app: String,
        udid: String,
        uid: String,
        request: FeedbackCreateUpdateRequest,
        attachments: List<Pair<String, String>>
    ): FeedbackCreateResponse {
        val tokens = mutableListOf<String>()
        for ((fileName, filePath) in attachments) {
            val result = uploadAttachment(fileName, filePath)
            result.upload?.token?.let { tokens += it }
        }
        val ticket = request.ticket ?: FeedbackTicket()
        val comment = (ticket.comment ?: FeedbackComment()).copy(
            uploads = ((ticket.comment?.uploads ?: emptyList()) + tokens)
                .ifEmpty { null }
        )
        return createTicket(app, udid, uid, FeedbackCreateUpdateRequest(ticket.copy(comment = comment)))
    }
}
