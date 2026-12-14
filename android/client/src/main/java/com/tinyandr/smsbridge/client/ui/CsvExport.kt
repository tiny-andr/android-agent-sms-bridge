package com.tinyandr.smsbridge.client.ui

import android.content.Context
import android.net.Uri
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.io.IOException
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

/**
 * Writes the CSV text the repository renders into the document the user picked
 * via `ActivityResultContracts.CreateDocument("text/csv")`.
 */
object CsvExport {

    /** ASCII-only default file name; the Documents UI lets the user rename it. */
    fun fileName(prefix: String, now: Long = System.currentTimeMillis()): String {
        val stamp = SimpleDateFormat("yyyyMMdd-HHmm", Locale.US).format(Date(now))
        return "$prefix-$stamp.csv"
    }

    /** Number of data rows (the CSV always has one header line). */
    fun rowCount(csv: String): Int =
        (csv.lineSequence().count { it.isNotBlank() } - 1).coerceAtLeast(0)

    suspend fun write(context: Context, uri: Uri, csv: String) = withContext(Dispatchers.IO) {
        val stream = context.contentResolver.openOutputStream(uri, "wt")
            ?: throw IOException("cannot open $uri")
        stream.use { it.write(csv.toByteArray(Charsets.UTF_8)) }
    }
}
