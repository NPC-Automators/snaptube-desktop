package com.snaptube.desktop.util

import java.awt.Toolkit
import java.awt.datatransfer.DataFlavor

object ClipboardHelper {
    fun readText(): String {
        return runCatching {
            val clipboard = Toolkit.getDefaultToolkit().systemClipboard
            if (clipboard.isDataFlavorAvailable(DataFlavor.stringFlavor)) {
                (clipboard.getData(DataFlavor.stringFlavor) as? String)?.trim().orEmpty()
            } else {
                ""
            }
        }.getOrDefault("")
    }
}
