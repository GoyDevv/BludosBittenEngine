package com.bludosdev.bbe

import android.content.ContentValues
import android.content.Context
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import java.io.File

/**
 * Manages the external persistent signing key vault directory **outside app-private data**
 * (`Documents/BludosBittenKeys/`) so per-APK signing keys survive app uninstalls and Clear Data.
 *
 * Security:
 * - Only encrypted `.bbkey` vault files (PBKDF2-HMAC-SHA256 + Encrypt-then-MAC) are stored.
 * - Private key bytes are never logged, never stored in app-private volatile storage as the sole
 *   copy, and never bundled inside exported APKs.
 */
object SigningKeyStore {
    private const val VAULT_FOLDER_NAME = "BludosBittenKeys"

    /**
     * Resolves a persistent directory outside app-private data (`Documents/BludosBittenKeys`).
     * Falls back to `getExternalFilesDir("BludosBittenKeys")` only if shared Documents is not
     * directly writable on a restricted OEM build, while still mirroring encrypted `.bbkey` files
     * into MediaStore `Documents/BludosBittenKeys/` so keys are never lost on uninstall.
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
     * Mirrors an encrypted `.bbkey` file into shared `Documents/BludosBittenKeys/` via MediaStore
     * on Android 10+ (API 29+) so it persists outside app-private data across uninstalls without
     * requiring MANAGE_EXTERNAL_STORAGE.
     */
    @JvmStatic
    fun mirrorEncryptedKeyToDocuments(context: Context, keyFilePath: String): Boolean {
        val src = File(keyFilePath)
        if (!src.isFile || !src.name.endsWith(".bbkey")) return false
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

            val values = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, src.name)
                put(MediaStore.MediaColumns.MIME_TYPE, "application/octet-stream")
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
