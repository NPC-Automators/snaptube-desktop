package com.snaptube.desktop.extractor.wandoujia.protostuff

import com.snaptube.desktop.extractor.sabr.wire.WireCodec
import com.snaptube.desktop.extractor.sabr.wire.WireReader
import com.snaptube.desktop.extractor.sabr.wire.WireWriter
import java.io.ByteArrayOutputStream

/**
 * Wave K8.3-G6 — the wandoujia-em **Protostuff generation**
 * (`com.wandoujia.em.common.proto`, doc 22 §4 files 1–6, deposited
 * `com_wandoujia_em_common_proto_protostuff_v2.proto` — the v2 file
 * with the three doc-27-resolved types). Hand-written codecs in the
 * SABR-wire style (presence semantics, unknown-field preservation).
 *
 * These are DISTINCT messages from the Wire protomodel generation in
 * `com.snaptube.desktop.extractor.wandoujia`, in a distinct package —
 * most importantly the two `ListPageResponse`s differ: the Protostuff
 * one has NO `totalCount` field (card=1, nextOffset STRING=2,
 * clear BOOL=3 — v2-resolved), while the Wire one carries
 * totalCount INT64=4. They are modelled separately here, never merged.
 *
 * Modelled subset (the messages the desktop app can exercise for the
 * album/song list surfaces, per the wave scope): [ProtoListPageResponse]
 * with its [ProtoCard] tree, [AlbumList], [SongList], and the nested
 * metas those two carry ([AlbumMeta], [SingleSong] with [SongMeta] /
 * [AlbumMeta] / [ArtistMeta], [Photo]).
 *
 * Documented structural modelling: [SongMeta.videoInfo] (tag 7, the
 * Protostuff `Video` message — a 20-field message outside this wave's
 * subset) is carried as its raw encoded bytes, preserved verbatim and
 * re-emitted on encode, exactly like an unknown field but at its
 * recovered tag. No `Video` fields are interpreted.
 */

/** Shared decode loop: [handler] returns true when it consumed the field. */
internal fun decodeFields(
    bytes: ByteArray,
    handler: (field: Int, wireType: Int, reader: WireReader) -> Boolean
): ByteArray {
    val r = WireReader(bytes); val unk = ByteArrayOutputStream()
    while (!r.exhausted) {
        val start = r.pos; val rawTag = r.readTag(); if (rawTag == -1) break
        val wt = rawTag and 7
        if (!handler(rawTag ushr 3, wt, r)) {
            r.skip(wt); unk.write(bytes, start, r.pos - start)
        }
    }
    return unk.toByteArray()
}

internal fun WireWriter.str(tag: Int, v: String?) { v?.let { writeTag(tag, 2); writeString(it) } }
internal fun WireWriter.i32(tag: Int, v: Int?) { v?.let { writeTag(tag, 0); writeInt32(it) } }
internal fun WireWriter.i64(tag: Int, v: Long?) { v?.let { writeTag(tag, 0); writeInt64(it) } }
internal fun WireWriter.bool(tag: Int, v: Boolean?) { v?.let { writeTag(tag, 0); writeBool(it) } }
internal fun WireWriter.msg(tag: Int, v: ByteArray?) { v?.let { writeTag(tag, 2); writeMessage(it) } }

// ---------------------------------------------------------------- Photo

data class Photo(
    val artist_80_80: String? = null,
    val song_120_50: String? = null,
    val album_120_180: String? = null,
    val album_375_120: String? = null,
    val artist_50_50: String? = null
) {
    var unknownFields: ByteArray = byteArrayOf()
    fun encode(): ByteArray {
        val w = WireWriter()
        w.str(1, artist_80_80); w.str(2, song_120_50); w.str(3, album_120_180)
        w.str(4, album_375_120); w.str(5, artist_50_50); w.writeRaw(unknownFields)
        return w.toByteArray()
    }
    override fun equals(other: Any?): Boolean {
        if (this === other) return true; if (other !is Photo) return false
        return artist_80_80 == other.artist_80_80 && song_120_50 == other.song_120_50 &&
            album_120_180 == other.album_120_180 && album_375_120 == other.album_375_120 &&
            artist_50_50 == other.artist_50_50 && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }
    override fun hashCode(): Int {
        var r = artist_80_80.hashCode(); r = 31 * r + song_120_50.hashCode()
        r = 31 * r + album_120_180.hashCode(); r = 31 * r + album_375_120.hashCode()
        r = 31 * r + artist_50_50.hashCode(); r = 31 * r + WireCodec.bytesHash(unknownFields); return r
    }
    companion object {
        fun decode(bytes: ByteArray): Photo {
            var a: String? = null; var b: String? = null; var c: String? = null
            var d: String? = null; var e: String? = null
            val unk = decodeFields(bytes) { f, wt, r ->
                when {
                    f == 1 && wt == 2 -> { a = r.readString(); true }
                    f == 2 && wt == 2 -> { b = r.readString(); true }
                    f == 3 && wt == 2 -> { c = r.readString(); true }
                    f == 4 && wt == 2 -> { d = r.readString(); true }
                    f == 5 && wt == 2 -> { e = r.readString(); true }
                    else -> false
                }
            }
            return Photo(a, b, c, d, e).apply { unknownFields = unk }
        }
    }
}

// ---------------------------------------------------------------- AlbumMeta

data class AlbumMeta(
    val albumId: Int? = null,
    val albumAlias: String? = null,
    val photo: Photo? = null,
    val albumGenre: List<String> = emptyList(),
    val albumIntro: String? = null,
    val publishDate: Long? = null,
    val songCount: Int? = null,
    val publishDateStr: String? = null,
    val artistId: Int? = null,
    val artistName: String? = null
) {
    var unknownFields: ByteArray = byteArrayOf()
    fun encode(): ByteArray {
        val w = WireWriter()
        w.i32(1, albumId); w.str(2, albumAlias); w.msg(3, photo?.encode())
        for (g in albumGenre) w.str(4, g)
        w.str(5, albumIntro); w.i64(6, publishDate); w.i32(7, songCount)
        w.str(8, publishDateStr); w.i32(9, artistId); w.str(10, artistName)
        w.writeRaw(unknownFields); return w.toByteArray()
    }
    override fun equals(other: Any?): Boolean {
        if (this === other) return true; if (other !is AlbumMeta) return false
        return albumId == other.albumId && albumAlias == other.albumAlias && photo == other.photo &&
            albumGenre == other.albumGenre && albumIntro == other.albumIntro &&
            publishDate == other.publishDate && songCount == other.songCount &&
            publishDateStr == other.publishDateStr && artistId == other.artistId &&
            artistName == other.artistName && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }
    override fun hashCode(): Int {
        var r = albumId.hashCode(); r = 31 * r + albumAlias.hashCode(); r = 31 * r + photo.hashCode()
        r = 31 * r + albumGenre.hashCode(); r = 31 * r + albumIntro.hashCode()
        r = 31 * r + publishDate.hashCode(); r = 31 * r + songCount.hashCode()
        r = 31 * r + publishDateStr.hashCode(); r = 31 * r + artistId.hashCode()
        r = 31 * r + artistName.hashCode(); r = 31 * r + WireCodec.bytesHash(unknownFields); return r
    }
    companion object {
        fun decode(bytes: ByteArray): AlbumMeta {
            var id: Int? = null; var alias: String? = null; var ph: Photo? = null
            val genre = mutableListOf<String>(); var intro: String? = null
            var pd: Long? = null; var sc: Int? = null; var pds: String? = null
            var aid: Int? = null; var an: String? = null
            val unk = decodeFields(bytes) { f, wt, r ->
                when {
                    f == 1 && wt == 0 -> { id = r.readVarint().toInt(); true }
                    f == 2 && wt == 2 -> { alias = r.readString(); true }
                    f == 3 && wt == 2 -> { ph = Photo.decode(r.readBytes()); true }
                    f == 4 && wt == 2 -> { genre += r.readString(); true }
                    f == 5 && wt == 2 -> { intro = r.readString(); true }
                    f == 6 && wt == 0 -> { pd = r.readVarint(); true }
                    f == 7 && wt == 0 -> { sc = r.readVarint().toInt(); true }
                    f == 8 && wt == 2 -> { pds = r.readString(); true }
                    f == 9 && wt == 0 -> { aid = r.readVarint().toInt(); true }
                    f == 10 && wt == 2 -> { an = r.readString(); true }
                    else -> false
                }
            }
            return AlbumMeta(id, alias, ph, genre, intro, pd, sc, pds, aid, an)
                .apply { unknownFields = unk }
        }
    }
}

// ---------------------------------------------------------------- ArtistMeta

data class ArtistMeta(
    val artistId: Int? = null,
    val artistAlias: String? = null,
    val photo: Photo? = null,
    val artistIntro: String? = null,
    val artistBorn: String? = null,
    val artistHeight: String? = null
) {
    var unknownFields: ByteArray = byteArrayOf()
    fun encode(): ByteArray {
        val w = WireWriter()
        w.i32(1, artistId); w.str(2, artistAlias); w.msg(3, photo?.encode())
        w.str(4, artistIntro); w.str(5, artistBorn); w.str(6, artistHeight)
        w.writeRaw(unknownFields); return w.toByteArray()
    }
    override fun equals(other: Any?): Boolean {
        if (this === other) return true; if (other !is ArtistMeta) return false
        return artistId == other.artistId && artistAlias == other.artistAlias && photo == other.photo &&
            artistIntro == other.artistIntro && artistBorn == other.artistBorn &&
            artistHeight == other.artistHeight && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }
    override fun hashCode(): Int {
        var r = artistId.hashCode(); r = 31 * r + artistAlias.hashCode(); r = 31 * r + photo.hashCode()
        r = 31 * r + artistIntro.hashCode(); r = 31 * r + artistBorn.hashCode()
        r = 31 * r + artistHeight.hashCode(); r = 31 * r + WireCodec.bytesHash(unknownFields); return r
    }
    companion object {
        fun decode(bytes: ByteArray): ArtistMeta {
            var id: Int? = null; var alias: String? = null; var ph: Photo? = null
            var intro: String? = null; var born: String? = null; var h: String? = null
            val unk = decodeFields(bytes) { f, wt, r ->
                when {
                    f == 1 && wt == 0 -> { id = r.readVarint().toInt(); true }
                    f == 2 && wt == 2 -> { alias = r.readString(); true }
                    f == 3 && wt == 2 -> { ph = Photo.decode(r.readBytes()); true }
                    f == 4 && wt == 2 -> { intro = r.readString(); true }
                    f == 5 && wt == 2 -> { born = r.readString(); true }
                    f == 6 && wt == 2 -> { h = r.readString(); true }
                    else -> false
                }
            }
            return ArtistMeta(id, alias, ph, intro, born, h).apply { unknownFields = unk }
        }
    }
}

// ---------------------------------------------------------------- SongMeta

data class SongMeta(
    val songId: Int? = null,
    val songAlias: String? = null,
    val photo: Photo? = null,
    val duration: Int? = null,
    val trackIndex: Int? = null,
    val videoId: Int? = null,
    /** Tag 7 `Video` — carried as raw encoded bytes (see file doc). */
    val videoInfo: ByteArray? = null,
    val durationStr: String? = null
) {
    var unknownFields: ByteArray = byteArrayOf()
    fun encode(): ByteArray {
        val w = WireWriter()
        w.i32(1, songId); w.str(2, songAlias); w.msg(3, photo?.encode())
        w.i32(4, duration); w.i32(5, trackIndex); w.i32(6, videoId)
        w.msg(7, videoInfo); w.str(8, durationStr)
        w.writeRaw(unknownFields); return w.toByteArray()
    }
    override fun equals(other: Any?): Boolean {
        if (this === other) return true; if (other !is SongMeta) return false
        return songId == other.songId && songAlias == other.songAlias && photo == other.photo &&
            duration == other.duration && trackIndex == other.trackIndex && videoId == other.videoId &&
            WireCodec.bytesEquals(videoInfo, other.videoInfo) && durationStr == other.durationStr &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }
    override fun hashCode(): Int {
        var r = songId.hashCode(); r = 31 * r + songAlias.hashCode(); r = 31 * r + photo.hashCode()
        r = 31 * r + duration.hashCode(); r = 31 * r + trackIndex.hashCode(); r = 31 * r + videoId.hashCode()
        r = 31 * r + WireCodec.bytesHash(videoInfo); r = 31 * r + durationStr.hashCode()
        r = 31 * r + WireCodec.bytesHash(unknownFields); return r
    }
    companion object {
        fun decode(bytes: ByteArray): SongMeta {
            var id: Int? = null; var alias: String? = null; var ph: Photo? = null
            var dur: Int? = null; var ti: Int? = null; var vid: Int? = null
            var vinfo: ByteArray? = null; var ds: String? = null
            val unk = decodeFields(bytes) { f, wt, r ->
                when {
                    f == 1 && wt == 0 -> { id = r.readVarint().toInt(); true }
                    f == 2 && wt == 2 -> { alias = r.readString(); true }
                    f == 3 && wt == 2 -> { ph = Photo.decode(r.readBytes()); true }
                    f == 4 && wt == 0 -> { dur = r.readVarint().toInt(); true }
                    f == 5 && wt == 0 -> { ti = r.readVarint().toInt(); true }
                    f == 6 && wt == 0 -> { vid = r.readVarint().toInt(); true }
                    f == 7 && wt == 2 -> { vinfo = r.readBytes(); true }
                    f == 8 && wt == 2 -> { ds = r.readString(); true }
                    else -> false
                }
            }
            return SongMeta(id, alias, ph, dur, ti, vid, vinfo, ds).apply { unknownFields = unk }
        }
    }
}

// ---------------------------------------------------------------- SingleSong

data class SingleSong(
    val songMeta: SongMeta? = null,
    val albumMeta: AlbumMeta? = null,
    val artistMeta: ArtistMeta? = null
) {
    var unknownFields: ByteArray = byteArrayOf()
    fun encode(): ByteArray {
        val w = WireWriter()
        w.msg(1, songMeta?.encode()); w.msg(2, albumMeta?.encode()); w.msg(3, artistMeta?.encode())
        w.writeRaw(unknownFields); return w.toByteArray()
    }
    override fun equals(other: Any?): Boolean {
        if (this === other) return true; if (other !is SingleSong) return false
        return songMeta == other.songMeta && albumMeta == other.albumMeta &&
            artistMeta == other.artistMeta && WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }
    override fun hashCode(): Int {
        var r = songMeta.hashCode(); r = 31 * r + albumMeta.hashCode()
        r = 31 * r + artistMeta.hashCode(); r = 31 * r + WireCodec.bytesHash(unknownFields); return r
    }
    companion object {
        fun decode(bytes: ByteArray): SingleSong {
            var sm: SongMeta? = null; var am: AlbumMeta? = null; var arm: ArtistMeta? = null
            val unk = decodeFields(bytes) { f, wt, r ->
                when {
                    f == 1 && wt == 2 -> { sm = SongMeta.decode(r.readBytes()); true }
                    f == 2 && wt == 2 -> { am = AlbumMeta.decode(r.readBytes()); true }
                    f == 3 && wt == 2 -> { arm = ArtistMeta.decode(r.readBytes()); true }
                    else -> false
                }
            }
            return SingleSong(sm, am, arm).apply { unknownFields = unk }
        }
    }
}

// ---------------------------------------------------------------- AlbumList / SongList

data class AlbumList(
    val albumMeta: List<AlbumMeta> = emptyList(),
    /** v2-resolved (doc 27): INT32, tag 2. */
    val nextOffset: Int? = null,
    val total: Int? = null
) {
    var unknownFields: ByteArray = byteArrayOf()
    fun encode(): ByteArray {
        val w = WireWriter()
        for (m in albumMeta) w.msg(1, m.encode())
        w.i32(2, nextOffset); w.i32(3, total)
        w.writeRaw(unknownFields); return w.toByteArray()
    }
    override fun equals(other: Any?): Boolean {
        if (this === other) return true; if (other !is AlbumList) return false
        return albumMeta == other.albumMeta && nextOffset == other.nextOffset && total == other.total &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }
    override fun hashCode(): Int {
        var r = albumMeta.hashCode(); r = 31 * r + nextOffset.hashCode()
        r = 31 * r + total.hashCode(); r = 31 * r + WireCodec.bytesHash(unknownFields); return r
    }
    companion object {
        fun decode(bytes: ByteArray): AlbumList {
            val metas = mutableListOf<AlbumMeta>(); var no: Int? = null; var tot: Int? = null
            val unk = decodeFields(bytes) { f, wt, r ->
                when {
                    f == 1 && wt == 2 -> { metas += AlbumMeta.decode(r.readBytes()); true }
                    f == 2 && wt == 0 -> { no = r.readVarint().toInt(); true }
                    f == 3 && wt == 0 -> { tot = r.readVarint().toInt(); true }
                    else -> false
                }
            }
            return AlbumList(metas, no, tot).apply { unknownFields = unk }
        }
    }
}

data class SongList(
    val song: List<SingleSong> = emptyList(),
    /** v2-resolved (doc 27): INT32, tag 2. */
    val nextOffset: Int? = null,
    val total: Int? = null
) {
    var unknownFields: ByteArray = byteArrayOf()
    fun encode(): ByteArray {
        val w = WireWriter()
        for (s in song) w.msg(1, s.encode())
        w.i32(2, nextOffset); w.i32(3, total)
        w.writeRaw(unknownFields); return w.toByteArray()
    }
    override fun equals(other: Any?): Boolean {
        if (this === other) return true; if (other !is SongList) return false
        return song == other.song && nextOffset == other.nextOffset && total == other.total &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }
    override fun hashCode(): Int {
        var r = song.hashCode(); r = 31 * r + nextOffset.hashCode()
        r = 31 * r + total.hashCode(); r = 31 * r + WireCodec.bytesHash(unknownFields); return r
    }
    companion object {
        fun decode(bytes: ByteArray): SongList {
            val songs = mutableListOf<SingleSong>(); var no: Int? = null; var tot: Int? = null
            val unk = decodeFields(bytes) { f, wt, r ->
                when {
                    f == 1 && wt == 2 -> { songs += SingleSong.decode(r.readBytes()); true }
                    f == 2 && wt == 0 -> { no = r.readVarint().toInt(); true }
                    f == 3 && wt == 0 -> { tot = r.readVarint().toInt(); true }
                    else -> false
                }
            }
            return SongList(songs, no, tot).apply { unknownFields = unk }
        }
    }
}

// ---------------------------------------------------------------- Protostuff Card tree + ListPageResponse

data class ProtoCardAnnotation(
    val annotationId: Int? = null,
    val stringValue: String? = null,
    val intValue: Int? = null,
    val longValue: Long? = null,
    val doubleValue: Double? = null,
    val action: String? = null
) {
    var unknownFields: ByteArray = byteArrayOf()
    fun encode(): ByteArray {
        val w = WireWriter()
        w.i32(1, annotationId); w.str(2, stringValue); w.i32(3, intValue)
        w.i64(4, longValue)
        doubleValue?.let { w.writeTag(5, 1); w.writeDouble(it) }
        w.str(6, action); w.writeRaw(unknownFields); return w.toByteArray()
    }
    override fun equals(other: Any?): Boolean {
        if (this === other) return true; if (other !is ProtoCardAnnotation) return false
        return annotationId == other.annotationId && stringValue == other.stringValue &&
            intValue == other.intValue && longValue == other.longValue &&
            doubleValue == other.doubleValue && action == other.action &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }
    override fun hashCode(): Int {
        var r = annotationId.hashCode(); r = 31 * r + stringValue.hashCode()
        r = 31 * r + intValue.hashCode(); r = 31 * r + longValue.hashCode()
        r = 31 * r + doubleValue.hashCode(); r = 31 * r + action.hashCode()
        r = 31 * r + WireCodec.bytesHash(unknownFields); return r
    }
    companion object {
        fun decode(bytes: ByteArray): ProtoCardAnnotation {
            var id: Int? = null; var sv: String? = null; var iv: Int? = null
            var lv: Long? = null; var dv: Double? = null; var act: String? = null
            val unk = decodeFields(bytes) { f, wt, r ->
                when {
                    f == 1 && wt == 0 -> { id = r.readVarint().toInt(); true }
                    f == 2 && wt == 2 -> { sv = r.readString(); true }
                    f == 3 && wt == 0 -> { iv = r.readVarint().toInt(); true }
                    f == 4 && wt == 0 -> { lv = r.readVarint(); true }
                    f == 5 && wt == 1 -> { dv = r.readDouble(); true }
                    f == 6 && wt == 2 -> { act = r.readString(); true }
                    else -> false
                }
            }
            return ProtoCardAnnotation(id, sv, iv, lv, dv, act).apply { unknownFields = unk }
        }
    }
}

data class ProtoExtensionMeta(
    val clickUrl: String? = null,
    val downloadUrl: String? = null
) {
    var unknownFields: ByteArray = byteArrayOf()
    fun encode(): ByteArray {
        val w = WireWriter(); w.str(1, clickUrl); w.str(2, downloadUrl)
        w.writeRaw(unknownFields); return w.toByteArray()
    }
    override fun equals(other: Any?): Boolean {
        if (this === other) return true; if (other !is ProtoExtensionMeta) return false
        return clickUrl == other.clickUrl && downloadUrl == other.downloadUrl &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }
    override fun hashCode(): Int {
        var r = clickUrl.hashCode(); r = 31 * r + downloadUrl.hashCode()
        r = 31 * r + WireCodec.bytesHash(unknownFields); return r
    }
    companion object {
        fun decode(bytes: ByteArray): ProtoExtensionMeta {
            var cu: String? = null; var du: String? = null
            val unk = decodeFields(bytes) { f, wt, r ->
                when {
                    f == 1 && wt == 2 -> { cu = r.readString(); true }
                    f == 2 && wt == 2 -> { du = r.readString(); true }
                    else -> false
                }
            }
            return ProtoExtensionMeta(cu, du).apply { unknownFields = unk }
        }
    }
}

data class ProtoCard(
    val cardId: Int? = null,
    val annotation: List<ProtoCardAnnotation> = emptyList(),
    val subcard: List<ProtoCard> = emptyList(),
    val action: String? = null,
    val cardType: String? = null,
    val extension: ProtoExtensionMeta? = null
) {
    var unknownFields: ByteArray = byteArrayOf()
    fun encode(): ByteArray {
        val w = WireWriter()
        w.i32(1, cardId)
        for (a in annotation) w.msg(2, a.encode())
        for (c in subcard) w.msg(3, c.encode())
        w.str(5, action); w.str(6, cardType); w.msg(7, extension?.encode())
        w.writeRaw(unknownFields); return w.toByteArray()
    }
    override fun equals(other: Any?): Boolean {
        if (this === other) return true; if (other !is ProtoCard) return false
        return cardId == other.cardId && annotation == other.annotation && subcard == other.subcard &&
            action == other.action && cardType == other.cardType && extension == other.extension &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }
    override fun hashCode(): Int {
        var r = cardId.hashCode(); r = 31 * r + annotation.hashCode(); r = 31 * r + subcard.hashCode()
        r = 31 * r + action.hashCode(); r = 31 * r + cardType.hashCode(); r = 31 * r + extension.hashCode()
        r = 31 * r + WireCodec.bytesHash(unknownFields); return r
    }
    companion object {
        fun decode(bytes: ByteArray): ProtoCard {
            var id: Int? = null; val ann = mutableListOf<ProtoCardAnnotation>()
            val sub = mutableListOf<ProtoCard>(); var act: String? = null
            var ct: String? = null; var ext: ProtoExtensionMeta? = null
            val unk = decodeFields(bytes) { f, wt, r ->
                when {
                    f == 1 && wt == 0 -> { id = r.readVarint().toInt(); true }
                    f == 2 && wt == 2 -> { ann += ProtoCardAnnotation.decode(r.readBytes()); true }
                    f == 3 && wt == 2 -> { sub += decode(r.readBytes()); true }
                    f == 5 && wt == 2 -> { act = r.readString(); true }
                    f == 6 && wt == 2 -> { ct = r.readString(); true }
                    f == 7 && wt == 2 -> { ext = ProtoExtensionMeta.decode(r.readBytes()); true }
                    else -> false
                }
            }
            return ProtoCard(id, ann, sub, act, ct, ext).apply { unknownFields = unk }
        }
    }
}

/**
 * Protostuff-generation `ListPageResponse` — DISTINCT from the Wire
 * generation's: card=1, nextOffset STRING=2, clear BOOL=3 (v2-resolved),
 * and NO totalCount field.
 */
data class ProtoListPageResponse(
    val card: List<ProtoCard> = emptyList(),
    val nextOffset: String? = null,
    val clear: Boolean? = null
) {
    var unknownFields: ByteArray = byteArrayOf()
    fun encode(): ByteArray {
        val w = WireWriter()
        for (c in card) w.msg(1, c.encode())
        w.str(2, nextOffset); w.bool(3, clear)
        w.writeRaw(unknownFields); return w.toByteArray()
    }
    override fun equals(other: Any?): Boolean {
        if (this === other) return true; if (other !is ProtoListPageResponse) return false
        return card == other.card && nextOffset == other.nextOffset && clear == other.clear &&
            WireCodec.bytesEquals(unknownFields, other.unknownFields)
    }
    override fun hashCode(): Int {
        var r = card.hashCode(); r = 31 * r + nextOffset.hashCode(); r = 31 * r + clear.hashCode()
        r = 31 * r + WireCodec.bytesHash(unknownFields); return r
    }
    companion object {
        fun decode(bytes: ByteArray): ProtoListPageResponse {
            val cards = mutableListOf<ProtoCard>(); var no: String? = null; var cl: Boolean? = null
            val unk = decodeFields(bytes) { f, wt, r ->
                when {
                    f == 1 && wt == 2 -> { cards += ProtoCard.decode(r.readBytes()); true }
                    f == 2 && wt == 2 -> { no = r.readString(); true }
                    f == 3 && wt == 0 -> { cl = r.readVarint() != 0L; true }
                    else -> false
                }
            }
            return ProtoListPageResponse(cards, no, cl).apply { unknownFields = unk }
        }
    }
}
