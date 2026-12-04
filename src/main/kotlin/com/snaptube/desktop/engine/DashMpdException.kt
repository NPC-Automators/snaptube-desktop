package com.snaptube.desktop.engine

import java.io.IOException

/**
 * Wave K5 — DASH-MPD download error vocabulary (EXTRACTOR-RE.md §4.3),
 * ported verbatim from the original
 * `mtdownload/dashmpd/download/DashMpdException.java` (Kotlin class, single
 * field `int errorNo`). The audit (2026-12-02) confirmed this table was
 * missing entirely from the desktop tree.
 *
 * Only the exception type survived the original's source filtering — no
 * MPD parser/downloader was recovered — so this type carries the errno
 * vocabulary only; it does not imply a DASH download path exists. From the
 * vocabulary (§4.3): parse MPD (8), download segments incl. byte-subrange
 * segments (2, 5), merge into one file (6), live rejected (4), encrypted
 * streams rejected (7).
 */
class DashMpdException(val errorNo: Int, message: String) : IOException(message) {

    companion object {
        const val ERRNO_UNKNOWN = 0
        const val ERRNO_ERROR_SAVE_PATH = 1
        const val ERRNO_DOWNLOAD_FILE_INVALID = 2
        const val ERRNO_ERROR_URL = 3
        const val ERRNO_NOT_SUPPORT_LIVE_STREAM = 4
        const val ERRNO_PARSE_SUBRANGE_SEGMENT = 5
        const val ERRNO_MERGE_SEGMENTS = 6
        const val ERRNO_ENCRYPT_STREAM = 7
        const val ERRNO_PARSE = 8
    }
}
