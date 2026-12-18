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
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

class CrashActivity : Activity() {
    companion object {
        private const val REQ_EXPORT_CRASH = 4201
        private const val COLOR_BG = 0xFF0A0B0F.toInt()
        private const val COLOR_CARD = 0xFF14161D.toInt()
        private const val COLOR_BORDER = 0xFF262A36.toInt()
        private const val COLOR_TEXT_PRIMARY = 0xFFF4F5F7.toInt()
        private const val COLOR_TEXT_SECONDARY = 0xFF9CA3AF.toInt()
        private const val COLOR_PRIMARY_BTN_BG = 0xFFFFFFFF.toInt()
        private const val COLOR_PRIMARY_BTN_TEXT = 0xFF0A0B0F.toInt()
        private const val COLOR_SECONDARY_BTN_BG = 0xFF1C1F29.toInt()
    }

    private var reportText: String = ""
    private var projectName: String = "_no_project"
    private var reportPath: String = ""
    private lateinit var statusView: TextView
    private lateinit var saveDownloadsBtn: Button

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        applyDisplayStyle()

        reportPath = intent.getStringExtra(CrashHandler.EXTRA_REPORT_PATH).orEmpty()
        projectName = CrashHandler.sanitizeProjectName(
            intent.getStringExtra(CrashHandler.EXTRA_PROJECT_NAME).orEmpty()
        )
        val crashTitle = intent.getStringExtra(CrashHandler.EXTRA_CRASH_TITLE).orEmpty()

        reportText = if (reportPath.isNotBlank()) {
            runCatching { File(reportPath).readText(Charsets.UTF_8) }.getOrElse {
                "Failed to read staged crash report\n${it.message.orEmpty()}"
            }
        } else {
            "No crash report path provided."
        }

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

        val logTextView = TextView(this).apply {
            text = reportText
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
        triggerPendingCrashSweep(stagedInPrivate)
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
        Thread {
            val sweepOutcome: Any? = runCatching {
                CrashHandler.sweepPendingCrashes(this)
            }.getOrNull()
            val synced = when (sweepOutcome) {
                is Int -> sweepOutcome > 0
                is Boolean -> sweepOutcome
                null -> false
                else -> true
            }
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
        saveDownloadsBtn.isEnabled = false
        statusView.text = "Saving $fileName to Downloads..."
        Thread {
            val result: Any? = runCatching {
                CrashHandler.exportToDownloads(this, fileName, reportText)
            }.getOrNull()
            val exported = when (result) {
                is Boolean -> result
                is String -> result.isNotBlank()
                null -> false
                else -> true
            }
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
        val ts = SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(Date())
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
                val ok = runCatching {
                    contentResolver.openOutputStream(uri)?.use { out ->
                        out.write(reportText.toByteArray(Charsets.UTF_8))
                        out.flush()
                    } ?: error("Output stream unavailable")
                }.isSuccess
                if (ok) {
                    statusView.text = "Crash report exported via file picker"
                    Toast.makeText(this, "Crash report exported", Toast.LENGTH_SHORT).show()
                } else {
                    Toast.makeText(this, "Failed to write crash report", Toast.LENGTH_SHORT).show()
                }
            }
        }
    }

    private fun copyLogToClipboard() {
        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        if (cm != null) {
            cm.setPrimaryClip(ClipData.newPlainText("BBE Crash Report", reportText))
            Toast.makeText(this, "Crash log copied to clipboard", Toast.LENGTH_SHORT).show()
        }
    }

    private fun restartEngine() {
        val restartIntent = Intent(this, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
        }
        startActivity(restartIntent)
        finish()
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
