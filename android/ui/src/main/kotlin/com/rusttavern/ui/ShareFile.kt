package com.rusttavern.ui

import android.content.Context
import android.content.Intent
import android.widget.Toast
import androidx.core.content.FileProvider
import java.io.File

/** Shares an exported character/backup file via the system chooser. */
fun shareFile(context: Context, fileName: String, bytes: ByteArray) {
    try {
        val file = File(context.cacheDir, fileName)
        file.writeBytes(bytes)
        val uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
        val intent = Intent(Intent.ACTION_SEND).apply {
            type = "application/octet-stream"
            putExtra(Intent.EXTRA_STREAM, uri)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        context.startActivity(Intent.createChooser(intent, "导出"))
    } catch (t: Throwable) {
        Toast.makeText(context, "导出失败: ${t.message}", Toast.LENGTH_SHORT).show()
    }
}
