package com.bludosdev.bbe

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.graphics.Typeface
import android.graphics.drawable.GradientDrawable
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Process
import android.util.TypedValue
import android.view.Gravity
import android.view.View
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.widget.Button
import android.widget.HorizontalScrollView
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileInputStream
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

class CrashActivity : Activity() {
    companion object {
        private const val REQ_EXPORT_CRASH = 4201
        private const val MAX_DISPLAY_BYTES = 512 * 1024
        private const val MAX_CLIPBOARD_BYTES = 256 * 1024
        private const val COLOR_BG = 0xFF0A0B0F.toInt()
        private const val COLOR_CARD = 0xFF14161D.toInt()
        private const val COLOR_BORDER = 0xFF262A36.toInt()
        private const val COLOR_TEXT_PRIMARY = 0xFFF4F5F7.toInt()
        private const val COLOR_TEXT_SECONDARY = 0xFF9CA3AF.toInt()
        private const val COLOR_PRIMARY_BTN_BG = 0xFFFFFFFF.toInt()
        private const val COLOR_PRIMARY_BTN_TEXT = 0xFF0A0B0F.toInt()
        private const val COLOR_SECONDARY_BTN_BG = 0xFF1C1F29.toInt()
    }

    @Volatile
    private var reportText: String = ""
    private var projectName: String = "_no_project"
    private var reportPath: String = ""
    private lateinit var statusView: TextView
    private lateinit var logTextView: TextView
    private lateinit var saveDownloadsBtn: Button

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        applyDisplayStyle()

        reportPath = intent.getStringExtra(CrashHandler.EXTRA_REPORT_PATH).orEmpty()
        projectName = CrashHandler.sanitizeProjectName(
            intent.getStringExtra(CrashHandler.EXTRA_PROJECT_NAME).orEmpty()
        )
        val crashTitle = intent.getStringExtra(CrashHandler.EXTRA_CRASH_TITLE).orEmpty()
        val stagedInPrivate = isStagedPrivateReport(reportPath)

        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(COLOR_BG)
            setPadding(dp(20), dp(16), dp(20), dp(16))
        }

        val headerCard = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = roundedBox(COLOR_CARD, COLOR_BORDER, dp(10))
            setPadding(dp(16), dp(12), dp(16), dp(12))
        }

        val titleView = TextView(this).apply {
            text = "BludosBittenEngine Crashed"
            setTextColor(COLOR_TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 18f)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
        }
        headerCard.addView(titleView)

        if (crashTitle.isNotBlank()) {
            val subtitleView = TextView(this).apply {
                text = crashTitle
                setTextColor(COLOR_TEXT_SECONDARY)
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                setPadding(0, dp(4), 0, 0)
            }
            headerCard.addView(subtitleView)
        }

        val initialStatus = if (stagedInPrivate) {
            "Staged in app-private storage (syncing to Downloads...)"
        } else {
            "Crash report ready for export (project: $projectName)"
        }
        statusView = TextView(this).apply {
            text = initialStatus
            setTextColor(COLOR_TEXT_SECONDARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            typeface = Typeface.MONOSPACE
            setPadding(0, dp(4), 0, 0)
        }
        headerCard.addView(statusView)

        val actionScroll = HorizontalScrollView(this).apply {
            isHorizontalScrollBarEnabled = false
        }

        val actionBar = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.START or Gravity.CENTER_VERTICAL
            setPadding(0, dp(12), 0, dp(12))
        }

        saveDownloadsBtn = createButton(
            label = "Save to Downloads",
            bgColor = COLOR_PRIMARY_BTN_BG,
            textColor = COLOR_PRIMARY_BTN_TEXT,
            borderColor = COLOR_PRIMARY_BTN_BG
        ) {
            saveReportToDownloads()
        }
        val exportBtn = createButton(
            label = "Export .txt (SAF)",
            bgColor = COLOR_SECONDARY_BTN_BG,
            textColor = COLOR_TEXT_PRIMARY,
            borderColor = COLOR_BORDER
        ) {
            launchSafExport()
        }
        val copyBtn = createButton(
            label = "Copy Log",
            bgColor = COLOR_SECONDARY_BTN_BG,
            textColor = COLOR_TEXT_PRIMARY,
            borderColor = COLOR_BORDER
        ) {
            copyLogToClipboard()
        }
        val restartBtn = createButton(
            label = "Restart Engine",
            bgColor = COLOR_SECONDARY_BTN_BG,
            textColor = COLOR_TEXT_PRIMARY,
            borderColor = COLOR_BORDER
        ) {
            restartEngine()
        }

        actionBar.addView(saveDownloadsBtn, buttonParams(endMarginDp = 10))
        actionBar.addView(exportBtn, buttonParams(endMarginDp = 10))
        actionBar.addView(copyBtn, buttonParams(endMarginDp = 10))
        actionBar.addView(restartBtn, buttonParams(endMarginDp = 0))
        actionScroll.addView(
            actionBar,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.WRAP_CONTENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        )

        val logCard = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            background = roundedBox(COLOR_CARD, COLOR_BORDER, dp(10))
            setPadding(dp(12), dp(12), dp(12), dp(12))
        }

        val scrollView = ScrollView(this).apply {
            isFillViewport = true
        }

        logTextView = TextView(this).apply {
            text = "Loading crash report..."
            setTextColor(COLOR_TEXT_PRIMARY)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 11.5f)
            typeface = Typeface.MONOSPACE
            setTextIsSelectable(true)
        }

        scrollView.addView(
            logTextView,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        )
        logCard.addView(
            scrollView,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.MATCH_PARENT
            )
        )

        root.addView(
            headerCard,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        )
        root.addView(
            actionScroll,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                LinearLayout.LayoutParams.WRAP_CONTENT
            )
        )
        root.addView(
            logCard,
            LinearLayout.LayoutParams(
                LinearLayout.LayoutParams.MATCH_PARENT,
                0,
                1f
            )
        )

        setContentView(root)
        loadCrashReportAsync()
        triggerPendingCrashSweep(stagedInPrivate)
    }

    private fun loadCrashReportAsync() {
        val pathSnapshot = reportPath
        Thread {
            val loaded = readBoundedCrashReport(pathSnapshot)
            reportText = loaded
            runOnUiThread {
                if (isFinishing || isDestroyed) return@runOnUiThread
                logTextView.text = loaded
            }
        }.apply {
            isDaemon = true
            start()
        }
    }

    private fun readBoundedCrashReport(path: String): String {
        if (path.isBlank()) {
            return "No crash report path provided."
        }
        val file = runCatching { File(path).canonicalFile }.getOrNull()
            ?: return "Crash report path is invalid."
        val allowedRoots = listOfNotNull(
            runCatching { filesDir.canonicalPath }.getOrNull(),
            runCatching { cacheDir.canonicalPath }.getOrNull(),
            runCatching { getExternalFilesDir(null)?.canonicalPath }.getOrNull()
        )
        val canonicalPath = file.path
        val isContained = allowedRoots.any { root ->
            canonicalPath == root || canonicalPath.startsWith(root + File.separator)
        }
        if (!isContained) {
            return "Crash report path is outside allowed app storage."
        }
        if (!file.exists() || !file.isFile) {
            return "Crash report file is missing or unavailable."
        }
        if (file.length() <= 0L) {
            return "Crash report file is empty."
        }
        return runCatching {
            val out = ByteArrayOutputStream()
            val buf = ByteArray(8192)
            var total = 0
            var truncated = false
            FileInputStream(file).use { input ->
                while (true) {
                    val remaining = MAX_DISPLAY_BYTES - total
                    if (remaining <= 0) {
                        if (input.read() != -1) {
                            truncated = true
                        }
                        break
                    }
                    val n = input.read(buf, 0, minOf(buf.size, remaining))
                    if (n <= 0) break
                    out.write(buf, 0, n)
                    total += n
                }
            }
            if (total == 0) {
                return@runCatching "Crash report file is empty."
            }
            val rawBytes = out.toByteArray()
            val safeEnd = if (truncated) trimIncompleteUtf8Tail(rawBytes, rawBytes.size) else rawBytes.size
            val decoded = String(rawBytes, 0, safeEnd, Charsets.UTF_8)
            if (truncated) {
                "$decoded\n\n[Truncated: crash report exceeded 512 KiB display limit]"
            } else {
                decoded
            }
        }.getOrElse {
            "Failed to read staged crash report\n${it.message.orEmpty()}"
        }
    }

    private fun trimIncompleteUtf8Tail(bytes: ByteArray, length: Int): Int {
        if (length <= 0) return 0
        var idx = length - 1
        while (idx >= 0 && (bytes[idx].toInt() and 0xC0) == 0x80) {
            idx -= 1
        }
        if (idx < 0) return 0
        val lead = bytes[idx].toInt() and 0xFF
        val expectedLen = when {
            lead and 0x80 == 0 -> 1
            lead and 0xE0 == 0xC0 -> 2
            lead and 0xF0 == 0xE0 -> 3
            lead and 0xF8 == 0xF0 -> 4
            else -> 1
        }
        return if (idx + expectedLen <= length) length else idx
    }

    private fun truncateUtf8Bytes(text: String, maxBytes: Int, notice: String): String {
        val bytes = text.toByteArray(Charsets.UTF_8)
        if (bytes.size <= maxBytes) {
            return text
        }
        val noticeBytes = notice.toByteArray(Charsets.UTF_8)
        val limit = (maxBytes - noticeBytes.size).coerceAtLeast(0)
        val safeEnd = trimIncompleteUtf8Tail(bytes, limit)
        return String(bytes, 0, safeEnd, Charsets.UTF_8) + notice
    }

    private fun isStagedPrivateReport(path: String): Boolean {
        if (path.isBlank()) return false
        val filesRoot = filesDir.absolutePath
        val noBackupRoot = noBackupFilesDir.absolutePath
        return path.startsWith(filesRoot) ||
            path.startsWith(noBackupRoot) ||
            path.contains("pending_crashes")
    }

    private fun triggerPendingCrashSweep(stagedInPrivate: Boolean) {
        val excludeName = if (stagedInPrivate && reportPath.isNotBlank()) {
            File(reportPath).name
        } else {
            null
        }
        Thread {
            val sweepOutcome: Int = runCatching {
                CrashHandler.sweepPendingCrashes(this, excludeName)
            }.getOrDefault(0)
            val synced = sweepOutcome > 0
            runOnUiThread {
                if (isFinishing || isDestroyed) return@runOnUiThread
                if (synced) {
                    statusView.text = "Exported to Downloads (project: $projectName)"
                } else if (stagedInPrivate) {
                    statusView.text = "Staged in app-private storage — tap Save to Downloads"
                }
            }
        }.apply {
            isDaemon = true
            start()
        }
    }

    private fun saveReportToDownloads() {
        val fileName = buildExportFileName()
        val textSnapshot = reportText
        saveDownloadsBtn.isEnabled = false
        statusView.text = "Saving $fileName to Downloads..."
        Thread {
            val result: String? = runCatching {
                CrashHandler.exportToDownloads(this, fileName, textSnapshot)
            }.getOrNull()
            val exported = !result.isNullOrBlank()
            runOnUiThread {
                if (isFinishing || isDestroyed) return@runOnUiThread
                saveDownloadsBtn.isEnabled = true
                if (exported) {
                    statusView.text = "Saved to Downloads: $fileName"
                    Toast.makeText(this, "Saved to Downloads: $fileName", Toast.LENGTH_SHORT).show()
                } else {
                    statusView.text = "Downloads export unavailable — use Export .txt (SAF)"
                    Toast.makeText(
                        this,
                        "Unable to save to Downloads; use Export .txt (SAF)",
                        Toast.LENGTH_SHORT
                    ).show()
                }
            }
        }.apply {
            isDaemon = true
            start()
        }
    }

    private fun buildExportFileName(): String {
        val ts = SimpleDateFormat("yyyyMMdd_HHmmss_SSS", Locale.US).format(Date())
        return "bbe_crash_${projectName}_${ts}.txt"
    }

    @Suppress("DEPRECATION")
    private fun launchSafExport() {
        val fileName = buildExportFileName()
        val intent = Intent(Intent.ACTION_CREATE_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "text/plain"
            putExtra(Intent.EXTRA_TITLE, fileName)
        }
        val started = runCatching {
            startActivityForResult(intent, REQ_EXPORT_CRASH)
        }.isSuccess
        if (!started) {
            Toast.makeText(this, "Unable to open file picker", Toast.LENGTH_SHORT).show()
        }
    }

    @Suppress("DEPRECATION")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == REQ_EXPORT_CRASH && resultCode == RESULT_OK) {
            val uri: Uri? = data?.data
            if (uri != null) {
                val textSnapshot = reportText
                statusView.text = "Exporting crash report..."
                Thread {
                    val ok = runCatching {
                        contentResolver.openOutputStream(uri)?.use { out ->
                            out.write(textSnapshot.toByteArray(Charsets.UTF_8))
                            out.flush()
                        } ?: error("Output stream unavailable")
                    }.isSuccess
                    runOnUiThread {
                        if (isFinishing || isDestroyed) return@runOnUiThread
                        if (ok) {
                            statusView.text = "Crash report exported via file picker"
                            Toast.makeText(this, "Crash report exported", Toast.LENGTH_SHORT).show()
                        } else {
                            statusView.text = "Failed to export crash report"
                            Toast.makeText(this, "Failed to write crash report", Toast.LENGTH_SHORT).show()
                        }
                    }
                }.apply {
                    isDaemon = true
                    start()
                }
            }
        }
    }

    private fun copyLogToClipboard() {
        if (reportText.isBlank()) {
            Toast.makeText(this, "Crash report is still loading", Toast.LENGTH_SHORT).show()
            return
        }
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        if (cm == null) {
            Toast.makeText(this, "Clipboard unavailable", Toast.LENGTH_SHORT).show()
            return
        }
        val clipText = truncateUtf8Bytes(
            reportText,
            MAX_CLIPBOARD_BYTES,
            "\n\n[Truncated for clipboard: exceeded 256 KiB limit]"
        )
        val copied = runCatching {
            cm.setPrimaryClip(ClipData.newPlainText("BBE Crash Report", clipText))
        }.isSuccess
        if (copied) {
            Toast.makeText(this, "Crash log copied to clipboard", Toast.LENGTH_SHORT).show()
        } else {
            Toast.makeText(this, "Failed to copy crash log to clipboard", Toast.LENGTH_SHORT).show()
        }
    }

    private fun restartEngine() {
        val restartIntent = Intent(this, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
        }
        startActivity(restartIntent)
        finishAndRemoveTask()
        Process.killProcess(Process.myPid())
    }

    private fun createButton(
        label: String,
        bgColor: Int,
        textColor: Int,
        borderColor: Int,
        onClick: () -> Unit
    ): Button {
        return Button(this).apply {
            text = label
            isAllCaps = false
            setTextColor(textColor)
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            typeface = Typeface.create(Typeface.SANS_SERIF, Typeface.BOLD)
            background = roundedBox(bgColor, borderColor, dp(8))
            setPadding(dp(16), dp(8), dp(16), dp(8))
            minHeight = dp(38)
            minimumHeight = dp(38)
            setOnClickListener { onClick() }
        }
    }

    private fun buttonParams(endMarginDp: Int): LinearLayout.LayoutParams {
        return LinearLayout.LayoutParams(
            LinearLayout.LayoutParams.WRAP_CONTENT,
            LinearLayout.LayoutParams.WRAP_CONTENT
        ).apply {
            marginEnd = dp(endMarginDp)
        }
    }

    private fun roundedBox(fillColor: Int, strokeColor: Int, radiusPx: Int): GradientDrawable {
        return GradientDrawable().apply {
            shape = GradientDrawable.RECTANGLE
            setColor(fillColor)
            setStroke(dp(1), strokeColor)
            cornerRadius = radiusPx.toFloat()
        }
    }

    private fun applyDisplayStyle() {
        window.decorView.setBackgroundColor(COLOR_BG)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_NEVER
            }
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            window.insetsController?.let { controller ->
                controller.hide(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars())
                controller.systemBarsBehavior =
                    WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            }
        } else {
            @Suppress("DEPRECATION")
            window.decorView.systemUiVisibility = (
                View.SYSTEM_UI_FLAG_FULLSCREEN or
                    View.SYSTEM_UI_FLAG_HIDE_NAVIGATION or
                    View.SYSTEM_UI_FLAG_IMMERSIVE_STICKY
                )
        }
    }

    private fun dp(value: Int): Int {
        return TypedValue.applyDimension(
            TypedValue.COMPLEX_UNIT_DIP,
            value.toFloat(),
            resources.displayMetrics
        ).toInt()
    }
}
