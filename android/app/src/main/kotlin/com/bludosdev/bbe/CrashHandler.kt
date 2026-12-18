package com.bludosdev.bbe

import android.Manifest
import android.app.ActivityManager
import android.app.ApplicationExitInfo
import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.os.Build
import android.os.Environment
import android.os.Process
import android.provider.MediaStore
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.FileOutputStream
import java.io.PrintWriter
import java.io.StringWriter
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.system.exitProcess

object CrashHandler {
    private const val PREFS_NAME = "bbe_crash_prefs"
    private const val KEY_LAST_STORAGE_ROOT = "last_storage_root"
    private const val KEY_LAST_ACTIVE_PROJECT = "last_active_project"
    private const val KEY_LAST_RECORDED_EXIT_TS = "last_recorded_exit_ts"
    private const val PENDING_CRASHES_DIR = "pending_crashes"
    private const val DOWNLOADS_SUBDIR = "BludosBittenEngine/crashes"
    private const val MAX_TRACE_BYTES = 256 * 1024
    private const val MAX_LOGCAT_BYTES = 512 * 1024

    const val EXTRA_REPORT_PATH = "extra_report_path"
    const val EXTRA_PROJECT_NAME = "extra_project_name"
    const val EXTRA_CRASH_TITLE = "extra_crash_title"

    @Volatile
    var storageRoot: String = ""

    @Volatile
    var activeProjectName: String = ""

    private val installed = AtomicBoolean(false)
    private val handlingCrash = AtomicBoolean(false)
    private val handlingRustCrash = AtomicBoolean(false)
    private val sweepLock = Any()
    private var previousHandler: Thread.UncaughtExceptionHandler? = null
    private val exportExecutor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "BbeCrashExportThread").apply { isDaemon = true }
    }

    fun pendingCrashesDir(context: Context): File {
        val baseContext = context.applicationContext ?: context
        val dir = File(baseContext.noBackupFilesDir, PENDING_CRASHES_DIR)
        if (!dir.exists()) {
            dir.mkdirs()
        }
        return dir
    }

    fun exportToDownloads(context: Context, fileName: String, content: String): String? {
        val bytes = content.toByteArray(Charsets.UTF_8)
        if (bytes.isEmpty()) {
            return null
        }
        val appContext = context.applicationContext ?: context
        val safeName = sanitizeFileName(fileName)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            val resolver = appContext.contentResolver
            val relativePath = Environment.DIRECTORY_DOWNLOADS + "/" + DOWNLOADS_SUBDIR
            val values = ContentValues().apply {
                put(MediaStore.MediaColumns.DISPLAY_NAME, safeName)
                put(MediaStore.MediaColumns.MIME_TYPE, "text/plain")
                put(MediaStore.MediaColumns.RELATIVE_PATH, relativePath)
                put(MediaStore.MediaColumns.IS_PENDING, 1)
            }
            val uri = runCatching {
                resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values)
            }.getOrNull() ?: return null
            val written = runCatching {
                val stream = resolver.openOutputStream(uri, "w") ?: error("Output stream unavailable")
                stream.use { out ->
                    out.write(bytes)
                    out.flush()
                }
                true
            }.getOrDefault(false)
            if (!written) {
                runCatching { resolver.delete(uri, null, null) }
                return null
            }
            val finalizeValues = ContentValues().apply {
                put(MediaStore.MediaColumns.IS_PENDING, 0)
            }
            val finalized = runCatching {
                resolver.update(uri, finalizeValues, null, null) > 0
            }.getOrDefault(false)
            if (!finalized) {
                runCatching { resolver.delete(uri, null, null) }
                return null
            }
            return uri.toString()
        }
        val hasPermission = appContext.checkSelfPermission(Manifest.permission.WRITE_EXTERNAL_STORAGE) ==
            PackageManager.PERMISSION_GRANTED
        if (!hasPermission) {
            return null
        }
        @Suppress("DEPRECATION")
        val downloadsRoot = Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOWNLOADS)
        val targetDir = File(File(downloadsRoot, "BludosBittenEngine"), "crashes")
        if (!targetDir.exists() && !targetDir.mkdirs()) {
            return null
        }
        val outFile = File(targetDir, safeName)
        val ok = writeBytesSynced(outFile, bytes)
        return if (ok && outFile.length() > 0L) outFile.absolutePath else null
    }

    fun sweepPendingCrashes(context: Context): Int {
        val appContext = context.applicationContext ?: context
        synchronized(sweepLock) {
            val dir = pendingCrashesDir(appContext)
            val files = dir.listFiles { f ->
                f.isFile && f.name.endsWith(".txt", ignoreCase = true)
            } ?: return 0
            files.sortBy { it.lastModified() }
            var exportedCount = 0
            for (file in files) {
                if (!file.exists() || file.length() <= 0L) {
                    continue
                }
                val text = runCatching { file.readText(Charsets.UTF_8) }.getOrNull() ?: continue
                if (text.isEmpty()) {
                    continue
                }
                val exported = exportToDownloads(appContext, file.name, text)
                if (exported != null) {
                    runCatching { file.delete() }
                    exportedCount += 1
                }
            }
            return exportedCount
        }
    }

    fun install(context: Context) {
        val appContext = context.applicationContext ?: context
        val prefs = appContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        if (storageRoot.isBlank()) {
            storageRoot = prefs.getString(KEY_LAST_STORAGE_ROOT, "").orEmpty()
        }
        if (activeProjectName.isBlank()) {
            activeProjectName = prefs.getString(KEY_LAST_ACTIVE_PROJECT, "").orEmpty()
        }
        pendingCrashesDir(appContext)
        if (!installed.compareAndSet(false, true)) {
            return
        }
        schedulePendingSweep(appContext)
        previousHandler = Thread.getDefaultUncaughtExceptionHandler()
        Thread.setDefaultUncaughtExceptionHandler { thread, throwable ->
            if (handlingCrash.compareAndSet(false, true)) {
                try {
                    val project = resolveActiveProject(appContext)
                    val root = resolveStorageRoot(appContext)
                    val title = "${throwable.javaClass.simpleName}: ${throwable.message ?: "Uncaught exception"}"
                    val report = buildJvmCrashReport(appContext, thread, throwable, project)
                    val savedFile = saveCrashReport(appContext, root, project, report)
                    appContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
                        .edit()
                        .putLong(KEY_LAST_RECORDED_EXIT_TS, System.currentTimeMillis() + 5000L)
                        .commit()
                    launchCrashActivity(appContext, savedFile.absolutePath, project, title)
                    try {
                        Thread.sleep(150L)
                    } catch (_: InterruptedException) {
                    }
                } catch (_: Throwable) {
                }
            }
            val prev = previousHandler
            if (prev != null) {
                prev.uncaughtException(thread, throwable)
            } else {
                Process.killProcess(Process.myPid())
                exitProcess(10)
            }
        }
    }

    fun updateContext(context: Context, rootPath: String, projectName: String) {
        val appContext = context.applicationContext ?: context
        val editor = appContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE).edit()
        if (rootPath.isNotBlank()) {
            storageRoot = rootPath
            editor.putString(KEY_LAST_STORAGE_ROOT, rootPath)
        }
        val trimmedProject = projectName.trim()
        if (trimmedProject.isNotEmpty()) {
            activeProjectName = trimmedProject
            editor.putString(KEY_LAST_ACTIVE_PROJECT, trimmedProject)
        }
        editor.apply()
    }

    fun updateProject(context: Context, projectName: String) {
        val appContext = context.applicationContext ?: context
        val trimmed = projectName.trim()
        activeProjectName = trimmed
        appContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .edit()
            .putString(KEY_LAST_ACTIVE_PROJECT, trimmed)
            .apply()
    }

    fun handleRustCrash(context: Context, rustReport: String, projectName: String) {
        if (!handlingRustCrash.compareAndSet(false, true)) {
            return
        }
        val appContext = context.applicationContext ?: context
        val resolvedProject = projectName.trim().ifEmpty { resolveActiveProject(appContext) }
        val root = resolveStorageRoot(appContext)
        val firstLine = rustReport.lineSequence().map { it.trim() }.firstOrNull { it.isNotEmpty() }
            ?: "Native Rust panic"
        val title = if (firstLine.length > 120) firstLine.substring(0, 120) else firstLine
        val sb = StringBuilder()
        sb.appendLine("=== BludosBittenEngine Native Rust Crash Report ===")
        sb.appendLine("Timestamp: ${formatIsoTimestamp(System.currentTimeMillis())}")
        sb.appendLine("Project: ${resolvedProject.ifEmpty { "_no_project" }}")
        sb.appendLine()
        sb.appendLine("--- Rust Crash Details ---")
        sb.appendLine(rustReport.trimEnd())
        sb.appendLine()
        sb.appendLine(collectDeviceInfo(appContext))
        sb.appendLine()
        sb.appendLine("--- App Logcat ---")
        sb.appendLine(collectLogcat(Process.myPid()))
        val savedFile = saveCrashReport(appContext, root, resolvedProject, sb.toString())
        launchCrashActivity(appContext, savedFile.absolutePath, resolvedProject, title)
    }

    fun checkPreviousUncleanExit(context: Context, storageRoot: String) {
        val appContext = context.applicationContext ?: context
        schedulePendingSweep(appContext)
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            return
        }
        val am = appContext.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager ?: return
        val reasons = runCatching {
            am.getHistoricalProcessExitReasons(appContext.packageName, 0, 5)
        }.getOrNull() ?: return
        val latest = reasons.firstOrNull { it.processName == appContext.packageName } ?: return
        val isCrashReason = when (latest.reason) {
            ApplicationExitInfo.REASON_CRASH,
            ApplicationExitInfo.REASON_CRASH_NATIVE,
            ApplicationExitInfo.REASON_ANR,
            ApplicationExitInfo.REASON_LOW_MEMORY,
            ApplicationExitInfo.REASON_SIGNALED -> true
            else -> false
        }
        if (!isCrashReason) {
            return
        }
        val prefs = appContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val lastRecordedExitTs = prefs.getLong(KEY_LAST_RECORDED_EXIT_TS, 0L)
        if (latest.timestamp <= lastRecordedExitTs) {
            return
        }
        prefs.edit().putLong(KEY_LAST_RECORDED_EXIT_TS, latest.timestamp).apply()
        val lastProject = prefs.getString(KEY_LAST_ACTIVE_PROJECT, "").orEmpty().trim()
        val reasonName = exitReasonName(latest.reason)
        val title = "Previous Process Exit: $reasonName (status=${latest.status})"
        val traceText = readExitTrace(latest)
        val sb = StringBuilder()
        sb.appendLine("=== BludosBittenEngine Previous Unclean Exit Report ===")
        sb.appendLine("Detected At: ${formatIsoTimestamp(System.currentTimeMillis())}")
        sb.appendLine("Exit Timestamp: ${formatIsoTimestamp(latest.timestamp)}")
        sb.appendLine("Project: ${lastProject.ifEmpty { "_no_project" }}")
        sb.appendLine("Process: ${latest.processName} (pid=${latest.pid})")
        sb.appendLine("Reason: $reasonName (${latest.reason})")
        sb.appendLine("Status: ${latest.status}")
        sb.appendLine("PSS: ${latest.pss} KB | RSS: ${latest.rss} KB")
        sb.appendLine("Description: ${latest.description ?: "none"}")
        sb.appendLine()
        if (traceText.isNotBlank()) {
            sb.appendLine("--- Process Exit Trace ---")
            sb.appendLine(traceText)
            sb.appendLine()
        }
        sb.appendLine(collectDeviceInfo(appContext))
        sb.appendLine()
        sb.appendLine("--- Recent Logcat ---")
        sb.appendLine(collectLogcat(latest.pid))
        val effectiveRoot = storageRoot.ifBlank { resolveStorageRoot(appContext) }
        val savedFile = saveCrashReport(appContext, effectiveRoot, lastProject, sb.toString())
        launchCrashActivity(appContext, savedFile.absolutePath, lastProject, title)
    }

    fun sanitizeProjectName(name: String): String {
        val trimmed = name.trim()
        if (trimmed.isEmpty()) {
            return "_no_project"
        }
        val sanitized = trimmed.replace(Regex("[^A-Za-z0-9._-]"), "_").trim('.')
        return if (sanitized.isEmpty()) "_no_project" else sanitized
    }

    private fun sanitizeFileName(name: String): String {
        val trimmed = name.trim()
        if (trimmed.isEmpty()) {
            return "bbe_crash.txt"
        }
        val base = trimmed.replace(Regex("[^A-Za-z0-9._-]"), "_").trim('.')
        val nonEmpty = if (base.isEmpty()) "bbe_crash" else base
        return if (nonEmpty.endsWith(".txt", ignoreCase = true)) nonEmpty else "$nonEmpty.txt"
    }

    private fun schedulePendingSweep(context: Context) {
        val appContext = context.applicationContext ?: context
        runCatching {
            exportExecutor.execute {
                runCatching { sweepPendingCrashes(appContext) }
            }
        }
    }

    private fun writeBytesSynced(file: File, bytes: ByteArray): Boolean {
        if (bytes.isEmpty()) {
            return false
        }
        return runCatching {
            file.parentFile?.let { parent ->
                if (!parent.exists()) {
                    parent.mkdirs()
                }
            }
            FileOutputStream(file).use { fos ->
                fos.write(bytes)
                fos.flush()
                fos.fd.sync()
            }
            file.exists() && file.length() > 0L
        }.getOrDefault(false)
    }

    private fun resolveStorageRoot(context: Context): String {
        if (storageRoot.isNotBlank()) {
            return storageRoot
        }
        val saved = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .getString(KEY_LAST_STORAGE_ROOT, "")
            .orEmpty()
        if (saved.isNotBlank()) {
            return saved
        }
        return File(context.getExternalFilesDir(null) ?: context.filesDir, "BBE").absolutePath
    }

    private fun resolveActiveProject(context: Context): String {
        if (activeProjectName.isNotBlank()) {
            return activeProjectName
        }
        return context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
            .getString(KEY_LAST_ACTIVE_PROJECT, "")
            .orEmpty()
            .trim()
    }

    private fun buildJvmCrashReport(
        context: Context,
        thread: Thread,
        throwable: Throwable,
        projectName: String
    ): String {
        val sw = StringWriter()
        val pw = PrintWriter(sw)
        throwable.printStackTrace(pw)
        pw.flush()
        val sb = StringBuilder()
        sb.appendLine("=== BludosBittenEngine JVM Crash Report ===")
        sb.appendLine("Timestamp: ${formatIsoTimestamp(System.currentTimeMillis())}")
        sb.appendLine("Project: ${projectName.ifEmpty { "_no_project" }}")
        sb.appendLine("Thread: ${thread.name} (id=${thread.id})")
        sb.appendLine("Exception: ${throwable.javaClass.name}: ${throwable.message ?: ""}")
        sb.appendLine()
        sb.appendLine("--- Stack Trace ---")
        sb.appendLine(sw.toString().trimEnd())
        sb.appendLine()
        sb.appendLine(collectDeviceInfo(context))
        sb.appendLine()
        sb.appendLine("--- App Logcat ---")
        sb.appendLine(collectLogcat(Process.myPid()))
        return sb.toString()
    }

    private fun collectDeviceInfo(context: Context): String {
        val am = context.getSystemService(Context.ACTIVITY_SERVICE) as? ActivityManager
        val memInfo = ActivityManager.MemoryInfo()
        val hasMem = if (am != null) {
            am.getMemoryInfo(memInfo)
            true
        } else {
            false
        }
        val dm = context.resources.displayMetrics
        val pkgInfo = runCatching {
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                context.packageManager.getPackageInfo(
                    context.packageName,
                    PackageManager.PackageInfoFlags.of(0)
                )
            } else {
                @Suppress("DEPRECATION")
                context.packageManager.getPackageInfo(context.packageName, 0)
            }
        }.getOrNull()
        val sb = StringBuilder()
        sb.appendLine("--- Device Information ---")
        if (pkgInfo != null) {
            val versionCode = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
                pkgInfo.longVersionCode
            } else {
                @Suppress("DEPRECATION")
                pkgInfo.versionCode.toLong()
            }
            sb.appendLine("App Version: ${pkgInfo.versionName ?: "unknown"} ($versionCode)")
        }
        sb.appendLine("Manufacturer: ${Build.MANUFACTURER}")
        sb.appendLine("Brand: ${Build.BRAND}")
        sb.appendLine("Model: ${Build.MODEL}")
        sb.appendLine("Device: ${Build.DEVICE}")
        sb.appendLine("Hardware: ${Build.HARDWARE}")
        sb.appendLine("Board: ${Build.BOARD}")
        sb.appendLine("Product: ${Build.PRODUCT}")
        sb.appendLine("Android Release: ${Build.VERSION.RELEASE}")
        sb.appendLine("SDK_INT: ${Build.VERSION.SDK_INT}")
        sb.appendLine("Security Patch: ${Build.VERSION.SECURITY_PATCH}")
        sb.appendLine("Build Fingerprint: ${Build.FINGERPRINT}")
        sb.appendLine("Supported ABIs: ${Build.SUPPORTED_ABIS.joinToString(", ")}")
        if (hasMem) {
            val totalMb = memInfo.totalMem / (1024L * 1024L)
            val availMb = memInfo.availMem / (1024L * 1024L)
            sb.appendLine("RAM: ${availMb} MB available / ${totalMb} MB total (lowMemory=${memInfo.lowMemory})")
        }
        sb.appendLine("Screen: ${dm.widthPixels}x${dm.heightPixels} (densityDpi=${dm.densityDpi}, density=${dm.density})")
        return sb.toString().trimEnd()
    }

    private fun collectLogcat(pid: Int?): String {
        if (pid != null && pid > 0) {
            val pidLog = runLogcatCommand(arrayOf("logcat", "-d", "-v", "threadtime", "--pid=$pid"))
            if (pidLog.isNotBlank()) {
                return pidLog
            }
        }
        val allLog = runLogcatCommand(arrayOf("logcat", "-d", "-v", "threadtime"))
        if (allLog.isBlank()) {
            return "(logcat unavailable)"
        }
        val keywords = arrayOf(
            "com.bludosdev.bbe",
            "bbe",
            "vulkan",
            "libc",
            "androidruntime",
            "fatal",
            "sigsegv",
            "sigabrt",
            "wgpu",
            "debug"
        )
        val filtered = allLog.lineSequence()
            .filter { line ->
                val lower = line.lowercase(Locale.US)
                keywords.any { kw -> lower.contains(kw) }
            }
            .joinToString("\n")
        return if (filtered.isNotBlank()) filtered else allLog
    }

    private fun runLogcatCommand(cmd: Array<String>): String {
        var proc: java.lang.Process? = null
        return try {
            proc = Runtime.getRuntime().exec(cmd)
            val out = ByteArrayOutputStream()
            val buf = ByteArray(8192)
            proc.inputStream.use { input ->
                var total = 0
                while (true) {
                    val n = input.read(buf)
                    if (n <= 0) break
                    val toWrite = minOf(n, MAX_LOGCAT_BYTES - total)
                    if (toWrite > 0) {
                        out.write(buf, 0, toWrite)
                        total += toWrite
                    }
                    if (total >= MAX_LOGCAT_BYTES) {
                        break
                    }
                }
            }
            out.toString(Charsets.UTF_8.name()).trim()
        } catch (_: Throwable) {
            ""
        } finally {
            runCatching { proc?.destroy() }
        }
    }

    private fun readExitTrace(exitInfo: ApplicationExitInfo): String {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            return ""
        }
        return runCatching {
            val stream = exitInfo.traceInputStream ?: return ""
            stream.use { input ->
                val out = ByteArrayOutputStream()
                val buf = ByteArray(8192)
                var total = 0
                while (total < MAX_TRACE_BYTES) {
                    val toRead = minOf(buf.size, MAX_TRACE_BYTES - total)
                    val n = input.read(buf, 0, toRead)
                    if (n <= 0) break
                    out.write(buf, 0, n)
                    total += n
                }
                out.toString(Charsets.UTF_8.name()).trim()
            }
        }.getOrDefault("")
    }

    private fun saveCrashReport(
        context: Context,
        rootPath: String,
        projectName: String,
        report: String
    ): File {
        val appContext = context.applicationContext ?: context
        val sanitized = sanitizeProjectName(projectName)
        val ts = SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(Date())
        val stagedFileName = "bbe_crash_${sanitized}_${ts}.txt"
        val reportBytes = report.toByteArray(Charsets.UTF_8)
        val stagedFile = File(pendingCrashesDir(appContext), stagedFileName)
        writeBytesSynced(stagedFile, reportBytes)

        val fallbackBase = File(appContext.getExternalFilesDir(null) ?: appContext.filesDir, "BBE")
        val targetDir = if (rootPath.isNotBlank()) {
            val primaryDir = File(File(File(rootPath, "projects"), "crashes"), sanitized)
            if ((primaryDir.exists() || primaryDir.mkdirs()) && primaryDir.canWrite()) {
                primaryDir
            } else {
                val fallbackDir = File(File(File(fallbackBase, "projects"), "crashes"), sanitized)
                fallbackDir.mkdirs()
                fallbackDir
            }
        } else {
            val fallbackDir = File(File(File(fallbackBase, "projects"), "crashes"), sanitized)
            fallbackDir.mkdirs()
            fallbackDir
        }
        val latestFile = File(targetDir, "crash.txt")
        val timestampedFile = File(targetDir, "crash_$ts.txt")
        val latestOk = writeBytesSynced(latestFile, reportBytes)
        writeBytesSynced(timestampedFile, reportBytes)

        val exported = exportToDownloads(appContext, stagedFileName, report)
        if (exported != null && latestOk) {
            runCatching { stagedFile.delete() }
        }
        return if (latestOk) latestFile else stagedFile
    }

    private fun launchCrashActivity(
        context: Context,
        reportPath: String,
        projectName: String,
        crashTitle: String
    ) {
        val intent = Intent(context, CrashActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
            putExtra(EXTRA_REPORT_PATH, reportPath)
            putExtra(EXTRA_PROJECT_NAME, sanitizeProjectName(projectName))
            putExtra(EXTRA_CRASH_TITLE, crashTitle)
        }
        runCatching {
            context.startActivity(intent)
        }
    }

    private fun exitReasonName(reason: Int): String {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.R) {
            return "REASON_$reason"
        }
        return when (reason) {
            ApplicationExitInfo.REASON_CRASH -> "REASON_CRASH"
            ApplicationExitInfo.REASON_CRASH_NATIVE -> "REASON_CRASH_NATIVE"
            ApplicationExitInfo.REASON_ANR -> "REASON_ANR"
            ApplicationExitInfo.REASON_LOW_MEMORY -> "REASON_LOW_MEMORY"
            ApplicationExitInfo.REASON_SIGNALED -> "REASON_SIGNALED"
            else -> "REASON_$reason"
        }
    }

    private fun formatIsoTimestamp(timeMs: Long): String {
        return SimpleDateFormat("yyyy-MM-dd HH:mm:ss.SSS Z", Locale.US).format(Date(timeMs))
    }
}
