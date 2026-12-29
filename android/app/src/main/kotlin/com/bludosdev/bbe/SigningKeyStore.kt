package com.bludosdev.bbe

import android.content.ContentValues
import android.content.Context
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import java.io.File

/**
 * Manages the external persistent vault directory **outside app-private data**
 * (`Documents/BludosBittenKeys/`) so per-APK signing keys (`.bbkey`) and each device's permanent
 * MCP identity (`mcp_device_identity.json`) survive app uninstalls and Clear Data.
 *
 * Security:
 * - Only encrypted `.bbkey` vault files (PBKDF2-HMAC-SHA256 + Encrypt-then-MAC) and the device's
 *   permanent MCP identity (`mcp_device_identity.json`) are stored here.
 * - Private signing key bytes are never logged, never stored in app-private volatile storage as the
 *   sole copy, and never bundled inside exported APKs.
 */
object SigningKeyStore {
    private const val VAULT_FOLDER_NAME = "BludosBittenKeys"
    private const val MCP_IDENTITY_FILENAME = "mcp_device_identity.json"

    /**
     * Resolves a persistent directory outside app-private data (`Documents/BludosBittenKeys`).
     * Falls back to `getExternalFilesDir("BludosBittenKeys")` only if shared Documents is not
     * directly writable on a restricted OEM build, while still mirroring vault files into
     * MediaStore `Documents/BludosBittenKeys/` so keys and MCP links are never lost on uninstall.
     */
    @JvmStatic
    fun resolveVaultDir(context: Context): String {
        val publicDocs = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOCUMENTS)
        if (publicDocs != null) {
            val publicVault = File(publicDocs, VAULT_FOLDER_NAME)
            try {
                if (!publicVault.exists()) {
                    publicVault.mkdirs()
                }
                if (publicVault.isDirectory && publicVault.canWrite()) {
                    return publicVault.absolutePath
                }
            } catch (_: Throwable) {
                // Scoped storage on API 30+ may block raw POSIX writes without All-Files access.
            }
        }
        // Fallback staging directory; mirrorEncryptedKeyToDocuments() persists copies via MediaStore.
        val ext = context.getExternalFilesDir(VAULT_FOLDER_NAME)
            ?: File(context.filesDir, VAULT_FOLDER_NAME)
        if (!ext.exists()) {
            ext.mkdirs()
        }
        return ext.absolutePath
    }

    /**
     * Mirrors an encrypted `.bbkey` file or `mcp_device_identity.json` into shared
     * `Documents/BludosBittenKeys/` via MediaStore on Android 10+ (API 29+) so it persists outside
     * app-private data across uninstalls without requiring MANAGE_EXTERNAL_STORAGE.
     */
    @JvmStatic
    fun mirrorEncryptedKeyToDocuments(context: Context, keyFilePath: String): Boolean {
        val src = File(keyFilePath)
        val allowed = src.name.endsWith(".bbkey") || src.name == MCP_IDENTITY_FILENAME
        if (!src.isFile || !allowed) return false
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.Q) return true
        val publicDocs = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOCUMENTS)
        if (publicDocs != null) {
            val publicVault = File(publicDocs, VAULT_FOLDER_NAME)
            if (src.parentFile?.absolutePath == publicVault.absolutePath) {
                return true
            }
        }
        return try {
            val resolver = context.contentResolver
            val relPath = "${Environment.DIRECTORY_DOCUMENTS}/$VAULT_FOLDER_NAME/"
            val collection = MediaStore.Files.getContentUri("external")

            // Remove any older MediaStore entry with the same filename so we update cleanly
            resolver.delete(
                collection,
                "${MediaStore.MediaColumns.DISPLAY_NAME}=? AND ${MediaStore.MediaColumns.RELATIVE_PATH}=?",
                arrayOf(src.name, relPath)
            )

            val mimeType = if (src.name.endsWith(".json")) {
                "application/json"
            } else {
                "application/octet-stream"
            }
            val values = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, src.name)
                put(MediaStore.MediaColumns.MIME_TYPE, mimeType)
                put(MediaStore.MediaColumns.RELATIVE_PATH, relPath)
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }
            val uri = resolver.insert(collection, values) ?: return false
            resolver.openOutputStream(uri)?.use { out ->
                src.inputStream().use { input ->
                    input.copyTo(out)
                }
            }
            values.clear()
            values.put(MediaStore.MediaColumns.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
            true
        } catch (_: Throwable) {
            false
        }
    }
}
