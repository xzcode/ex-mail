package com.xzcode.mailex

import android.app.Activity
import android.content.ClipData
import android.content.Intent
import android.webkit.MimeTypeMap
import androidx.core.content.FileProvider
import app.tauri.annotation.Command
import app.tauri.annotation.InvokeArg
import app.tauri.annotation.TauriPlugin
import app.tauri.plugin.Invoke
import app.tauri.plugin.JSObject
import app.tauri.plugin.Plugin
import java.io.File
import java.util.Locale
import java.util.UUID

class AttachmentFileProvider : FileProvider()

@InvokeArg
class AttachmentShareArgs {
    lateinit var path: String
}

@TauriPlugin
class AttachmentSharePlugin(private val activity: Activity) : Plugin(activity) {
    @Command
    fun shareAttachment(invoke: Invoke) {
        try {
            val args = invoke.parseArgs(AttachmentShareArgs::class.java)
            val root = File(activity.cacheDir, "mail-ex-share").canonicalFile
            val file = File(args.path).canonicalFile
            val ticket = file.parentFile ?: throw IllegalArgumentException("Missing ticket")
            // Permit precisely one staged file under a generated operation
            // directory. A caller cannot share the mail DB, key, or any
            // arbitrary path using this bridge.
            require(ticket.parentFile == root)
            require(UUID.fromString(ticket.name).toString() == ticket.name)
            require(file.isFile)
            val uri = FileProvider.getUriForFile(activity, activity.packageName + ".mail-ex-share", file)
            val ext = file.extension.lowercase(Locale.ROOT)
            val mime = MimeTypeMap.getSingleton().getMimeTypeFromExtension(ext) ?: "application/octet-stream"
            val intent = Intent(Intent.ACTION_SEND).apply {
                type = mime
                putExtra(Intent.EXTRA_STREAM, uri)
                clipData = ClipData.newRawUri("Attachment", uri)
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
            }
            activity.runOnUiThread {
                try {
                    val chooser = Intent.createChooser(intent, null).apply {
                        addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
                    }
                    activity.startActivity(chooser)
                    // This confirms only that the sheet was opened, not that
                    // any recipient received the attachment.
                    invoke.resolve(JSObject())
                } catch (_: Exception) {
                    invoke.reject("Cannot open Android share sheet")
                }
            }
        } catch (_: Exception) {
            invoke.reject("Invalid or unavailable attachment")
        }
    }
}
