package com.snaptube.desktop

import com.snaptube.desktop.extractor.wandoujia.Card
import com.snaptube.desktop.extractor.wandoujia.CardAnnotation
import com.snaptube.desktop.extractor.wandoujia.ExtensionMeta
import com.snaptube.desktop.extractor.wandoujia.KtorMixedListTransport
import com.snaptube.desktop.extractor.wandoujia.ListPageResponse
import com.snaptube.desktop.extractor.wandoujia.MixedListClient
import com.snaptube.desktop.extractor.wandoujia.MixedListTransport
import com.snaptube.desktop.extractor.wandoujia.Tab
import com.snaptube.desktop.extractor.wandoujia.TabResponse
import com.snaptube.desktop.extractor.wandoujia.protostuff.AlbumList
import com.snaptube.desktop.extractor.wandoujia.protostuff.AlbumMeta
import com.snaptube.desktop.extractor.wandoujia.protostuff.ProtoCard
import com.snaptube.desktop.extractor.wandoujia.protostuff.ProtoListPageResponse
import com.snaptube.desktop.extractor.wandoujia.protostuff.SingleSong
import com.snaptube.desktop.extractor.wandoujia.protostuff.SongList
import com.snaptube.desktop.extractor.wandoujia.protostuff.SongMeta
import io.ktor.client.HttpClient
import io.ktor.client.engine.mock.MockEngine
import io.ktor.client.engine.mock.respond
import io.ktor.http.HttpStatusCode
import kotlinx.coroutines.runBlocking
import kotlin.test.Test
import kotlin.test.assertContentEquals
import kotlin.test.assertEquals
import kotlin.test.assertNull
import kotlin.test.assertTrue

/**
 * Wave K8.3-G6 — wandoujia-em models. Every golden byte array below
 * was derived BY HAND from the deposited .proto field numbers/types
 * (derivation in comments, protobuf wire format: tag = field<<3|wt,
 * varint little-endian base-128) — never by calling the encoder
 * under test (the SabrWireCodecTests standard).
 */
class K83WandoujiaWireTests {

    private fun bytes(vararg v: Int): ByteArray = ByteArray(v.size) { v[it].toByte() }

    // CardAnnotation: 1:INT32 20002 -> tag 0x08, varint 20002 = A2 9C 01;
    // 2:STRING "Hi" -> 0x12 02 'H' 'i'; 3:INT32 7 -> 0x18 07;
    // 4:INT64 1234567890123 -> 0x20, varint = CB 89 EC 8F F7 23;
    // 5:DOUBLE 1.5 -> 0x29 + LE double 00..00 F8 3F; 6:STRING "act" -> 0x32 03.
    private val annGolden = bytes(
        8, -94, -100, 1, 18, 2, 72, 105, 24, 7, 32, -53, -119, -20, -113, -9, 35,
        41, 0, 0, 0, 0, 0, 0, -8, 63, 50, 3, 97, 99, 116
    )
    private val ann = CardAnnotation(
        annotationId = 20002, stringValue = "Hi", intValue = 7,
        longValue = 1234567890123L, doubleValue = 1.5, action = "act"
    )

    // ExtensionMeta: 1:STRING "https://c.example" (17) -> 0x0A 0x11 ...;
    // 2:STRING "https://d.example" -> 0x12 0x11 ...
    private val extGolden = bytes(
        10, 17, 104, 116, 116, 112, 115, 58, 47, 47, 99, 46, 101, 120, 97, 109, 112, 108, 101,
        18, 17, 104, 116, 116, 112, 115, 58, 47, 47, 100, 46, 101, 120, 97, 109, 112, 108, 101
    )

    // Card: 1:INT32 1000 -> 0x08 E8 07; 2:MSG ann (31) -> 0x12 0x1F ...;
    // 3:MSG subcard{1:INT32 2} (2 bytes: 08 02) -> 0x1A 02 08 02;
    // 5:STRING "act" -> 0x2A 03; 6:STRING "video" -> 0x32 05;
    // 7:MSG ext (38) -> 0x3A 0x26 ...
    private val cardGolden = bytes(
        8, -24, 7, 18, 31,
        8, -94, -100, 1, 18, 2, 72, 105, 24, 7, 32, -53, -119, -20, -113, -9, 35,
        41, 0, 0, 0, 0, 0, 0, -8, 63, 50, 3, 97, 99, 116,
        26, 2, 8, 2, 42, 3, 97, 99, 116, 50, 5, 118, 105, 100, 101, 111, 58, 38,
        10, 17, 104, 116, 116, 112, 115, 58, 47, 47, 99, 46, 101, 120, 97, 109, 112, 108, 101,
        18, 17, 104, 116, 116, 112, 115, 58, 47, 47, 100, 46, 101, 120, 97, 109, 112, 108, 101
    )
    private val card = Card(
        cardId = 1000, annotation = listOf(ann), subcard = listOf(Card(cardId = 2)),
        action = "act", cardType = "video",
        extension = ExtensionMeta("https://c.example", "https://d.example")
    )

    @Test
    fun cardAnnotationGoldenBytes() {
        assertContentEquals(annGolden, ann.encode())
        assertEquals(ann, CardAnnotation.decode(annGolden))
    }

    @Test
    fun extensionMetaGoldenBytes() {
        val ext = ExtensionMeta("https://c.example", "https://d.example")
        assertContentEquals(extGolden, ext.encode())
        assertEquals(ext, ExtensionMeta.decode(extGolden))
    }

    @Test
    fun cardGoldenBytesAndRoundTrip() {
        assertContentEquals(cardGolden, card.encode())
        assertEquals(card, Card.decode(cardGolden))
        assertContentEquals(cardGolden, Card.decode(cardGolden).encode())
    }

    @Test
    fun cardNonWireStateIsNotEncoded() {
        val withState = Card(cardId = 5, isExposed = true, isFixed = true, listId = 99L)
        // Only field 1 on the wire: 0x08 0x05.
        assertContentEquals(bytes(8, 5), withState.encode())
        val decoded = Card.decode(bytes(8, 5))
        assertEquals(5, decoded.cardId)
        assertEquals(false, decoded.isExposed)
        assertNull(decoded.listId)
    }

    // Wire ListPageResponse: 1:MSG card (92) -> 0x0A 0x5C ...;
    // 2:STRING "42" -> 0x12 02 '4' '2'; 3:BOOL true -> 0x18 01;
    // 4:INT64 99 -> 0x20 0x63.
    private val lprGolden = bytes(
        10, 92,
        8, -24, 7, 18, 31,
        8, -94, -100, 1, 18, 2, 72, 105, 24, 7, 32, -53, -119, -20, -113, -9, 35,
        41, 0, 0, 0, 0, 0, 0, -8, 63, 50, 3, 97, 99, 116,
        26, 2, 8, 2, 42, 3, 97, 99, 116, 50, 5, 118, 105, 100, 101, 111, 58, 38,
        10, 17, 104, 116, 116, 112, 115, 58, 47, 47, 99, 46, 101, 120, 97, 109, 112, 108, 101,
        18, 17, 104, 116, 116, 112, 115, 58, 47, 47, 100, 46, 101, 120, 97, 109, 112, 108, 101,
        18, 2, 52, 50, 24, 1, 32, 99
    )

    @Test
    fun wireListPageResponseGoldenBytes() {
        val page = ListPageResponse(
            card = listOf(card), nextOffset = "42", clear = true, totalCount = 99L
        )
        assertContentEquals(lprGolden, page.encode())
        assertEquals(page, ListPageResponse.decode(lprGolden))
    }

    @Test
    fun wireListPageResponseEmptyAndExtrasSemantics() {
        // EMPTY per the deposited static initialiser: clear=false, totalCount=0.
        assertEquals(false, ListPageResponse.EMPTY.clear)
        assertEquals(0L, ListPageResponse.EMPTY.totalCount)
        assertTrue(ListPageResponse.EMPTY.card.isEmpty())
        assertNull(ListPageResponse.EMPTY.nextOffset)
        assertTrue(ListPageResponse.EMPTY.extras.isEmpty())
        // Encoding EMPTY emits only the two present fields: 0x18 00, 0x20 00.
        assertContentEquals(bytes(24, 0, 32, 0), ListPageResponse.EMPTY.encode())
        // Constants verbatim (doc 15 §1.1).
        assertEquals("extras.key.from", ListPageResponse.EXTRAS_KEY_FROM)
        assertEquals("extras.key.producer", ListPageResponse.EXTRAS_KEY_PRODUCER)
        assertEquals("extras.key.total_filter_count", ListPageResponse.EXTRAS_KEY_TOTAL_FILTER_COUNT)
        assertEquals("extras.value.from.cache", ListPageResponse.EXTRAS_VALUE_FROM_CACHE)
        assertEquals("extras.value.from.network", ListPageResponse.EXTRAS_VALUE_FROM_NETWORK)
        // Extras are non-wire: a page carrying them encodes identically
        // to the same page without them.
        val withExtras = ListPageResponse(
            nextOffset = "1",
            extras = mapOf(ListPageResponse.EXTRAS_KEY_FROM to ListPageResponse.EXTRAS_VALUE_FROM_NETWORK),
            recommendExtras = mapOf("k" to "v")
        )
        assertContentEquals(
            ListPageResponse(nextOffset = "1").encode(), withExtras.encode()
        )
    }

    @Test
    fun unknownFieldsArePreserved() {
        // Card + unknown field 9 varint 1 (tag 0x48, 01).
        val withUnknown = cardGolden + bytes(0x48, 1)
        val decoded = Card.decode(withUnknown)
        assertEquals(card.cardId, decoded.cardId)
        assertContentEquals(withUnknown, decoded.encode())
    }

    // Tab: 1:STRING "Home" -> 0x0A 04; 2:STRING "intent://home" (13) -> 0x12 0x0D;
    // 3:BOOL true -> 0x18 01.
    private val tabGolden = bytes(
        10, 4, 72, 111, 109, 101,
        18, 13, 105, 110, 116, 101, 110, 116, 58, 47, 47, 104, 111, 109, 101,
        24, 1
    )

    @Test
    fun tabAndTabResponseGoldenBytes() {
        val tab = Tab(name = "Home", action = "intent://home", selected = true)
        assertContentEquals(tabGolden, tab.encode())
        assertEquals(tab, Tab.decode(tabGolden))
        // TabResponse: 1:MSG tab (23) -> 0x0A 0x17 ...; 2:MSG page{2:"7"} (3: 0x12 01 '7') -> 0x12 03 ...
        val tabRespGolden = bytes(
            10, 23,
            10, 4, 72, 111, 109, 101,
            18, 13, 105, 110, 116, 101, 110, 116, 58, 47, 47, 104, 111, 109, 101,
            24, 1,
            18, 3, 18, 1, 55
        )
        val resp = TabResponse(tab = listOf(tab), page = ListPageResponse(nextOffset = "7"))
        assertContentEquals(tabRespGolden, resp.encode())
        assertEquals(resp, TabResponse.decode(tabRespGolden))
    }

    @Test
    fun protostuffListPageResponseIsDistinctFromWireGeneration() {
        // Protostuff: 1:MSG ProtoCard{1:INT32 3} -> 0x0A 02 08 03;
        // 2:STRING "9" -> 0x12 01 '9'; 3:BOOL false -> 0x18 00.
        // NO totalCount field exists in this generation.
        val golden = bytes(10, 2, 8, 3, 18, 1, 57, 24, 0)
        val page = ProtoListPageResponse(
            card = listOf(ProtoCard(cardId = 3)), nextOffset = "9", clear = false
        )
        assertContentEquals(golden, page.encode())
        assertEquals(page, ProtoListPageResponse.decode(golden))
        // The same bytes read as the WIRE generation land totalCount=null
        // and clear at the same tag — but a wire page's totalCount (tag 4)
        // is an UNKNOWN field to the protostuff codec and is preserved.
        val wireWithTotal = ListPageResponse(nextOffset = "9", clear = false, totalCount = 7L)
        val asProto = ProtoListPageResponse.decode(wireWithTotal.encode())
        assertEquals("9", asProto.nextOffset)
        assertContentEquals(wireWithTotal.encode(), asProto.encode())
    }

    @Test
    fun albumListAndSongListV2TypesGoldenBytes() {
        // AlbumList: 1:MSG AlbumMeta{1:INT32 11 -> 08 0B, 2:STRING "al" -> 12 02 'a' 'l'} (6)
        //   -> 0x0A 06 ...; 2:INT32 nextOffset 30 -> 0x10 0x1E; 3:INT32 total 2 -> 0x18 02.
        val albumGolden = bytes(10, 6, 8, 11, 18, 2, 97, 108, 16, 30, 24, 2)
        val albums = AlbumList(
            albumMeta = listOf(AlbumMeta(albumId = 11, albumAlias = "al")),
            nextOffset = 30, total = 2
        )
        assertContentEquals(albumGolden, albums.encode())
        assertEquals(albums, AlbumList.decode(albumGolden))
        // SongList: 1:MSG SingleSong{1:MSG SongMeta{1:INT32 5} (2: 08 05) -> 0x0A 02 ...} (4)
        //   -> 0x0A 04 ...; 2:INT32 nextOffset 12 -> 0x10 0x0C; 3:INT32 total 1 -> 0x18 01.
        val songGolden = bytes(10, 4, 10, 2, 8, 5, 16, 12, 24, 1)
        val songs = SongList(
            song = listOf(SingleSong(songMeta = SongMeta(songId = 5))),
            nextOffset = 12, total = 1
        )
        assertContentEquals(songGolden, songs.encode())
        assertEquals(songs, SongList.decode(songGolden))
    }

    @Test
    fun mixedListClientDecodesFixturePageVerbatimUrl() = runBlocking {
        var seenUrl: String? = null
        val client = MixedListClient(MixedListTransport { url ->
            seenUrl = url
            lprGolden
        })
        // The URL is the server-supplied page URL, passed verbatim (§1.5 bound).
        val page = client.fetchPage("https://api.example.com/feed/home?offset=0")
        assertEquals("https://api.example.com/feed/home?offset=0", seenUrl)
        assertEquals(1, page.card.size)
        assertEquals(1000, page.card[0].cardId)
        assertEquals("42", page.nextOffset)
        assertEquals(true, page.clear)
        assertEquals(99L, page.totalCount)
    }

    @Test
    fun mixedListClientOverKtorMockEngine() = runBlocking {
        val engine = MockEngine { respond(content = lprGolden, status = HttpStatusCode.OK) }
        val client = MixedListClient(KtorMixedListTransport(HttpClient(engine)))
        val page = client.fetchPage("https://api.example.com/feed")
        assertEquals("42", page.nextOffset)
        assertEquals(1000, page.card.single().cardId)
    }
}
