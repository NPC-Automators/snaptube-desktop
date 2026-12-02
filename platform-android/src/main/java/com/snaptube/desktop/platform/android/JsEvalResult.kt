package com.snaptube.desktop.platform.android

/**
 * Pure-Kotlin unwrapping of `android.webkit.WebView.evaluateJavascript`
 * results (Wave K4d).
 *
 * Android delivers the result JSON-encoded: a JS string arrives wrapped in
 * double quotes with JSON escapes, JS `null`/`undefined` arrives as the
 * bare literal `null`, and numbers/booleans arrive bare.
 *
 * The K3 providers consume the RAW string, not the JSON encoding:
 *  - `BaseJsPatchPoTokenProvider`'s mint parses the result as a JSON
 *    object and reads its `pot` field (a quoted result would parse as a
 *    JSON string, not an object, and the token would be missed), and its
 *    bare-token fallback rejects strings starting with `{` — meaningless
 *    if every string arrived quoted.
 *  - `BotGuardPoTokenProvider` interpolates the result directly into the
 *    GenerateIT request body as the BotGuard response; a quoted/escaped
 *    form would corrupt that payload.
 *  - The desktop test fake (`FakeBridge`) returns raw strings.
 *
 * So exactly one JSON string layer is removed when the result is a quoted
 * string; bare literals pass through unchanged, and the bare `null`
 * literal maps to Kotlin null (the seam's "no result"). A JS string whose
 * content is literally `null` arrives quoted (`"null"`) and unwraps to
 * the string "null", so the two cases stay distinguishable.
 */
internal fun unwrapEvaluateJavascriptResult(raw: String?): String? {
    if (raw == null) return null
    if (raw == "null") return null
    if (raw.length >= 2 && raw.first() == '"' && raw.last() == '"') {
        return decodeJsonString(raw.substring(1, raw.length - 1))
    }
    return raw
}

/** Decode the body of a JSON string literal (the part between the quotes). */
private fun decodeJsonString(body: String): String {
    if (!body.contains('\\')) return body
    val out = StringBuilder(body.length)
    var i = 0
    while (i < body.length) {
        val c = body[i]
        if (c != '\\' || i + 1 >= body.length) {
            out.append(c)
            i++
            continue
        }
        when (val esc = body[i + 1]) {
            '"' -> { out.append('"'); i += 2 }
            '\\' -> { out.append('\\'); i += 2 }
            '/' -> { out.append('/'); i += 2 }
            'b' -> { out.append('\b'); i += 2 }
            'f' -> { out.append('\u000C'); i += 2 }
            'n' -> { out.append('\n'); i += 2 }
            'r' -> { out.append('\r'); i += 2 }
            't' -> { out.append('\t'); i += 2 }
            'u' -> {
                val hex = body.substring(i + 2, minOf(i + 6, body.length))
                val code = hex.toIntOrNull(16)
                if (code != null && hex.length == 4) {
                    out.append(code.toChar())
                    i += 6
                } else {
                    // Malformed unicode escape: keep it verbatim rather
                    // than dropping characters.
                    out.append(esc)
                    i += 2
                }
            }
            else -> { out.append(esc); i += 2 }
        }
    }
    return out.toString()
}
