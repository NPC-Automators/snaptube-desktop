package com.snaptube.desktop.extractor.wandoujia

import com.snaptube.desktop.extractor.sabr.wire.WireCodec
import com.snaptube.desktop.extractor.sabr.wire.WireReader
import com.snaptube.desktop.extractor.sabr.wire.WireWriter
import java.io.ByteArrayOutputStream

/**
 * Wave K8.3-G6 — the wandoujia-em **Wire protomodel** generation
 * (`com.wandoujia.em.common.protomodel`, doc 15 §1.1, doc 22 §4 file 7,
 * deposited `com_wandoujia_em_common_protomodel_wire.proto` + the
 * protomodel sources in the full-dex evidence tree).
 *
 * Hand-written codecs in the same style as `extractor/sabr/wire`:
 * PROTO_2 presence semantics (singular fields nullable, encode omits
 * nulls, fields in ascending tag order), unknown fields preserved
 * verbatim in `unknownFields` and re-emitted on encode.
 *
 * Wire facts, per message, from the deposited sources (NOT the
 * Protostuff generation in [com.snaptube.desktop.extractor.wandoujia.protostuff],
 * which is a DISTINCT package with a distinct `ListPageResponse`):
 *
 *  - `Card`: cardId INT32 tag 1 **REQUIRED** (the Wire builder throws
 *    on a missing cardId; this codec follows the SABR leniency rule —
 *    a missing required field decodes as null instead of throwing),
 *    annotation repeated tag 2, subcard repeated tag 3 (recursive),
 *    action STRING tag 5, cardType STRING tag 6, extension tag 7.
 *    Non-wire client state in the original (`data`, `isExposed`,
 *    `isFixed`, `isIndependentContainer`, `listId`) is carried as
 *    plain properties here and never encoded.
 *  - `CardAnnotation`: annotationId INT32 tag 1, stringValue STRING
 *    tag 2, intValue INT32 tag 3, longValue INT64 tag 4, doubleValue
 *    DOUBLE tag 5, action STRING tag 6 (the adapter's decode switch in
 *    the deposited source). `hypertextValue` is a non-wire property
 *    (no tag in the adapter), carried locally only.
 *  - `ExtensionMeta`: clickUrl STRING tag 1, downloadUrl STRING tag 2.
 *  - `ListPageResponse` (Wire): card repeated tag 1 (elements are the
 *    **Protostuff-generation** `com.wandoujia.em.common.proto.Card`
 *    adapter in the original — its field numbers are identical to the
 *    protomodel Card's, so the bytes are the same shape; this codec
 *    decodes them as protomodel Cards), nextOffset STRING tag 2,
 *    clear BOOL tag 3, totalCount INT64 tag 4 (the source field is
 *    `Long` with an INT32 adapter annotation in one listing and INT64
 *    in the decode switch — the DECODE SWITCH is authoritative:
 *    `ProtoAdapter.INT64.decode`, doc 15 §1.1 agrees: INT64).
 *    Plus the non-wire `extras` / `recommendExtras` maps and the
 *    `EXTRAS_KEY_*` / `EXTRAS_VALUE_*` constants + [EMPTY].
 *  - `Tab`: name STRING tag 1 REQUIRED, action STRING tag 2 REQUIRED,
 *    selected BOOL tag 3.
 *  - `TabResponse`: tab repeated tag 1, page (Wire ListPageResponse)
 *    tag 2.
 */

private fun WireReader.captureUnknown(bytes: ByteArray, start: Int, unk: ByteArrayOutputStream) {
    unk.write(bytes, start, pos - start)
}

// ---------------------------------------------------------------- CardAnnotation

data class CardAnnotation(
    val annotationId: Int? = null,
    val stringValue: String? = null,
    val intValue: Int? = null,
    val longValue: Long? = null,
    val doubleValue: Double? = null,
    val action: String? = null,
    /** Non-wire in the original (no tag in the adapter); never encoded. */
    val hypertextValue: String? = null
) {
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        annotationId?.let { w.writeTag(1, 0); w.writeInt32(it) }
        stringValue?.let { w.writeTag(2, 2); w.writeString(it) }
        intValue?.let { w.writeTag(3, 0); w.writeInt32(it) }
        longValue?.let { w.writeTag(4, 0); w.writeInt64(it) }
        doubleValue?.let { w.writeTag(5, 1); w.writeDouble(it) }
        action?.let { w.writeTag(6, 2); w.writeString(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is CardAnnotation) return false
        return annotationId == other.annotationId && stringValue == other.stringValue &&
            intValue == other.intValue && longValue == other.longValue &&
            doubleValue == other.doubleValue && action == other.action &&
            hypertextValue == other.hypertextValue &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var r = annotationId.hashCode()
        r = 31 * r + stringValue.hashCode(); r = 31 * r + intValue.hashCode()
        r = 31 * r + longValue.hashCode(); r = 31 * r + doubleValue.hashCode()
        r = 31 * r + action.hashCode(); r = 31 * r + hypertextValue.hashCode()
        r = 31 * r + WireCodec.bytesHash(unknownFields)
        return r
    }

    companion object {
        fun decode(bytes: ByteArray): CardAnnotation {
            val r = WireReader(bytes); val unk = ByteArrayOutputStream()
            var id: Int? = null; var sv: String? = null; var iv: Int? = null
            var lv: Long? = null; var dv: Double? = null; var act: String? = null
            while (!r.exhausted) {
                val start = r.pos; val rawTag = r.readTag(); if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) id = r.readVarint().toInt() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    2 -> if (wt == 2) sv = r.readString() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    3 -> if (wt == 0) iv = r.readVarint().toInt() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    4 -> if (wt == 0) lv = r.readVarint() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    5 -> if (wt == 1) dv = r.readDouble() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    6 -> if (wt == 2) act = r.readString() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    else -> { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                }
            }
            return CardAnnotation(id, sv, iv, lv, dv, act).apply { unknownFields = unk.toByteArray() }
        }
    }
}

// ---------------------------------------------------------------- ExtensionMeta

data class ExtensionMeta(
    val clickUrl: String? = null,
    val downloadUrl: String? = null
) {
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        clickUrl?.let { w.writeTag(1, 2); w.writeString(it) }
        downloadUrl?.let { w.writeTag(2, 2); w.writeString(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is ExtensionMeta) return false
        return clickUrl == other.clickUrl && downloadUrl == other.downloadUrl &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var r = clickUrl.hashCode(); r = 31 * r + downloadUrl.hashCode()
        r = 31 * r + WireCodec.bytesHash(unknownFields); return r
    }

    companion object {
        fun decode(bytes: ByteArray): ExtensionMeta {
            val r = WireReader(bytes); val unk = ByteArrayOutputStream()
            var cu: String? = null; var du: String? = null
            while (!r.exhausted) {
                val start = r.pos; val rawTag = r.readTag(); if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) cu = r.readString() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    2 -> if (wt == 2) du = r.readString() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    else -> { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                }
            }
            return ExtensionMeta(cu, du).apply { unknownFields = unk.toByteArray() }
        }
    }
}

// ---------------------------------------------------------------- Card

data class Card(
    val cardId: Int? = null,
    val annotation: List<CardAnnotation> = emptyList(),
    val subcard: List<Card> = emptyList(),
    val action: String? = null,
    val cardType: String? = null,
    val extension: ExtensionMeta? = null,
    // Non-wire client-side state (doc 15 §1.1); never encoded.
    val isExposed: Boolean = false,
    val isFixed: Boolean = false,
    val isIndependentContainer: Boolean = false,
    val listId: Long? = null
) {
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        cardId?.let { w.writeTag(1, 0); w.writeInt32(it) }
        for (a in annotation) { w.writeTag(2, 2); w.writeMessage(a.encode()) }
        for (c in subcard) { w.writeTag(3, 2); w.writeMessage(c.encode()) }
        action?.let { w.writeTag(5, 2); w.writeString(it) }
        cardType?.let { w.writeTag(6, 2); w.writeString(it) }
        extension?.let { w.writeTag(7, 2); w.writeMessage(it.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is Card) return false
        return cardId == other.cardId && annotation == other.annotation &&
            subcard == other.subcard && action == other.action &&
            cardType == other.cardType && extension == other.extension &&
            isExposed == other.isExposed && isFixed == other.isFixed &&
            isIndependentContainer == other.isIndependentContainer &&
            listId == other.listId &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var r = cardId.hashCode()
        r = 31 * r + annotation.hashCode(); r = 31 * r + subcard.hashCode()
        r = 31 * r + action.hashCode(); r = 31 * r + cardType.hashCode()
        r = 31 * r + extension.hashCode(); r = 31 * r + isExposed.hashCode()
        r = 31 * r + isFixed.hashCode(); r = 31 * r + isIndependentContainer.hashCode()
        r = 31 * r + listId.hashCode(); r = 31 * r + WireCodec.bytesHash(unknownFields)
        return r
    }

    companion object {
        fun decode(bytes: ByteArray): Card {
            val r = WireReader(bytes); val unk = ByteArrayOutputStream()
            var id: Int? = null; val ann = mutableListOf<CardAnnotation>()
            val sub = mutableListOf<Card>(); var act: String? = null
            var ct: String? = null; var ext: ExtensionMeta? = null
            while (!r.exhausted) {
                val start = r.pos; val rawTag = r.readTag(); if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 0) id = r.readVarint().toInt() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    2 -> if (wt == 2) ann += CardAnnotation.decode(r.readBytes()) else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    3 -> if (wt == 2) sub += decode(r.readBytes()) else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    5 -> if (wt == 2) act = r.readString() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    6 -> if (wt == 2) ct = r.readString() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    7 -> if (wt == 2) ext = ExtensionMeta.decode(r.readBytes()) else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    else -> { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                }
            }
            return Card(id, ann, sub, act, ct, ext).apply { unknownFields = unk.toByteArray() }
        }
    }
}

// ---------------------------------------------------------------- ListPageResponse (Wire generation)

data class ListPageResponse(
    val card: List<Card> = emptyList(),
    val nextOffset: String? = null,
    val clear: Boolean? = null,
    val totalCount: Long? = null,
    /** Non-wire (doc 15 §1.1); never encoded. */
    val extras: Map<String, String> = emptyMap(),
    /** Non-wire (doc 15 §1.1); never encoded. Values are untyped in the original. */
    val recommendExtras: Map<String, Any?> = emptyMap()
) {
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        for (c in card) { w.writeTag(1, 2); w.writeMessage(c.encode()) }
        nextOffset?.let { w.writeTag(2, 2); w.writeString(it) }
        clear?.let { w.writeTag(3, 0); w.writeBool(it) }
        totalCount?.let { w.writeTag(4, 0); w.writeInt64(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is ListPageResponse) return false
        return card == other.card && nextOffset == other.nextOffset &&
            clear == other.clear && totalCount == other.totalCount &&
            extras == other.extras && recommendExtras == other.recommendExtras &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var r = card.hashCode()
        r = 31 * r + nextOffset.hashCode(); r = 31 * r + clear.hashCode()
        r = 31 * r + totalCount.hashCode(); r = 31 * r + extras.hashCode()
        r = 31 * r + recommendExtras.hashCode(); r = 31 * r + WireCodec.bytesHash(unknownFields)
        return r
    }

    companion object {
        const val EXTRAS_KEY_FROM = "extras.key.from"
        const val EXTRAS_KEY_PRODUCER = "extras.key.producer"
        const val EXTRAS_KEY_TOTAL_FILTER_COUNT = "extras.key.total_filter_count"
        const val EXTRAS_VALUE_FROM_CACHE = "extras.value.from.cache"
        const val EXTRAS_VALUE_FROM_NETWORK = "extras.value.from.network"

        /**
         * The original's static `EMPTY`: built as
         * `Builder().clear(false).totalCount(0).build()` (deposited
         * static initialiser) — empty card list, no nextOffset, empty
         * extras maps.
         */
        val EMPTY: ListPageResponse = ListPageResponse(clear = false, totalCount = 0L)

        fun decode(bytes: ByteArray): ListPageResponse {
            val r = WireReader(bytes); val unk = ByteArrayOutputStream()
            val cards = mutableListOf<Card>(); var no: String? = null
            var cl: Boolean? = null; var tc: Long? = null
            while (!r.exhausted) {
                val start = r.pos; val rawTag = r.readTag(); if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) cards += Card.decode(r.readBytes()) else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    2 -> if (wt == 2) no = r.readString() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    3 -> if (wt == 0) cl = r.readVarint() != 0L else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    4 -> if (wt == 0) tc = r.readVarint() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    else -> { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                }
            }
            return ListPageResponse(cards, no, cl, tc).apply { unknownFields = unk.toByteArray() }
        }
    }
}

// ---------------------------------------------------------------- Tab / TabResponse

data class Tab(
    val name: String? = null,
    val action: String? = null,
    val selected: Boolean? = null
) {
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        name?.let { w.writeTag(1, 2); w.writeString(it) }
        action?.let { w.writeTag(2, 2); w.writeString(it) }
        selected?.let { w.writeTag(3, 0); w.writeBool(it) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is Tab) return false
        return name == other.name && action == other.action && selected == other.selected &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var r = name.hashCode(); r = 31 * r + action.hashCode()
        r = 31 * r + selected.hashCode(); r = 31 * r + WireCodec.bytesHash(unknownFields)
        return r
    }

    companion object {
        fun decode(bytes: ByteArray): Tab {
            val r = WireReader(bytes); val unk = ByteArrayOutputStream()
            var n: String? = null; var a: String? = null; var sel: Boolean? = null
            while (!r.exhausted) {
                val start = r.pos; val rawTag = r.readTag(); if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) n = r.readString() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    2 -> if (wt == 2) a = r.readString() else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    3 -> if (wt == 0) sel = r.readVarint() != 0L else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    else -> { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                }
            }
            return Tab(n, a, sel).apply { unknownFields = unk.toByteArray() }
        }
    }
}

data class TabResponse(
    val tab: List<Tab> = emptyList(),
    val page: ListPageResponse? = null
) {
    var unknownFields: ByteArray = byteArrayOf()

    fun encode(): ByteArray {
        val w = WireWriter()
        for (t in tab) { w.writeTag(1, 2); w.writeMessage(t.encode()) }
        page?.let { w.writeTag(2, 2); w.writeMessage(it.encode()) }
        w.writeRaw(unknownFields)
        return w.toByteArray()
    }

    override fun equals(other: Any?): Boolean {
        if (this === other) return true
        if (other !is TabResponse) return false
        return tab == other.tab && page == other.page &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }

    override fun hashCode(): Int {
        var r = tab.hashCode(); r = 31 * r + page.hashCode()
        r = 31 * r + WireCodec.bytesHash(unknownFields); return r
    }

    companion object {
        fun decode(bytes: ByteArray): TabResponse {
            val r = WireReader(bytes); val unk = ByteArrayOutputStream()
            val tabs = mutableListOf<Tab>(); var pg: ListPageResponse? = null
            while (!r.exhausted) {
                val start = r.pos; val rawTag = r.readTag(); if (rawTag == -1) break
                val wt = rawTag and 7
                when (rawTag ushr 3) {
                    1 -> if (wt == 2) tabs += Tab.decode(r.readBytes()) else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    2 -> if (wt == 2) pg = ListPageResponse.decode(r.readBytes()) else { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                    else -> { r.skip(wt); r.captureUnknown(bytes, start, unk) }
                }
            }
            return TabResponse(tabs, pg).apply { unknownFields = unk.toByteArray() }
        }
    }
}
