package com.bludosdev.bbe

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentValues
import android.content.Context
import android.os.Build
import android.os.Environment
import android.os.Process
import android.os.SystemClock
import android.provider.MediaStore
import android.widget.Toast
import java.io.BufferedReader
import java.io.InputStreamReader
import java.lang.ref.WeakReference
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong

object AutoLogcatWatchdog {
    private const val STALL_THRESHOLD_MS = 4000L
    private const val NO_FRAME_THRESHOLD_MS = 3000L
    private const val POST_OPEN_DELAY_MS = 10000L
    private const val COOLDOWN_MS = 15000L
    private const val MAX_CLIPBOARD_CHARS = 48000

    private val running = AtomicBoolean(false)
    private val resumed = AtomicBoolean(false)
    private val inFrame = AtomicBoolean(false)
    private val stallCapturedForCurrentFrame = AtomicBoolean(false)
    private val frameStartMs = AtomicLong(0L)
    private val lastFrameEndMs = AtomicLong(0L)
    private val frameCount = AtomicLong(0L)
    private val lastStatus = AtomicInteger(0)
    private val noFrameSinceMs = AtomicLong(0L)
    private val pendingProjectCaptureAtMs = AtomicLong(0L)
    private val lastCaptureMs = AtomicLong(0L)

    @Volatile
    private var activeProjectName: String = ""

    @Volatile
    private var activityRef: WeakReference<Activity>? = null

    @Volatile
    private var renderThreadRef: WeakReference<Thread>? = null

    @Volatile
    private var watchdogThread: Thread? = null

    fun start(activity: Activity, renderThread: Thread) {
        activityRef = WeakReference(activity)
        renderThreadRef = WeakReference(renderThread)
        if (!running.compareAndSet(false, true)) {
            return
        }
        val t = Thread({ loop() }, "BbeLogcatWatchdog")
        t.isDaemon = true
        watchdogThread = t
        t.start()
    }

    fun onResume() {
        resumed.set(true)
    }

    fun onPause() {
        resumed.set(false)
    }

    fun stop() {
        running.set(false)
        resumed.set(false)
        watchdogThread?.interrupt()
        watchdogThread = null
        activityRef = null
        renderThreadRef = null
    }

    fun onFrameBegin() {
        frameStartMs.set(SystemClock.uptimeMillis())
        stallCapturedForCurrentFrame.set(false)
        inFrame.set(true)
    }

    fun onFrameEnd(status: Int) {
        val now = SystemClock.uptimeMillis()
        inFrame.set(false)
        lastFrameEndMs.set(now)
        lastStatus.set(status)
        frameCount.incrementAndGet()
        val rendered = status > 0 && (status and BbeNativeBridge.FRAME_STATUS_FRAME_RENDERED) != 0
        if (rendered) {
            noFrameSinceMs.set(0L)
        } else {
            noFrameSinceMs.compareAndSet(0L, now)
        }
    }

    fun onProjectChanged(projectName: String) {
        activeProjectName = projectName
        if (projectName.isNotBlank()) {
            pendingProjectCaptureAtMs.set(SystemClock.uptimeMillis() + POST_OPEN_DELAY_MS)
        } else {
            pendingProjectCaptureAtMs.set(0L)
        }
    }

    private fun loop() {
        while (running.get()) {
            try {
                Thread.sleep(1000L)
            } catch (_: InterruptedException) {
                if (!running.get()) {
                    return
                }
            }
            if (!resumed.get()) {
                continue
            }
            val now = SystemClock.uptimeMillis()
            val sinceLastCapture = now - lastCaptureMs.get()
            if (inFrame.get()) {
                val elapsed = now - frameStartMs.get()
                if (elapsed >= STALL_THRESHOLD_MS && stallCapturedForCurrentFrame.compareAndSet(false, true)) {
                    capture("STALL_IN_RENDER_${elapsed}ms")
                    continue
                }
            }
            val noFrameStart = noFrameSinceMs.get()
            if (noFrameStart > 0L && (now - noFrameStart) >= NO_FRAME_THRESHOLD_MS && sinceLastCapture >= COOLDOWN_MS) {
                capture("NO_FRAME_RENDERED_${now - noFrameStart}ms")
                continue
            }
            val postOpenAt = pendingProjectCaptureAtMs.get()
            if (postOpenAt > 0L && now >= postOpenAt) {
                pendingProjectCaptureAtMs.set(0L)
                if (sinceLastCapture >= 3000L) {
                    capture("POST_OPEN_10S")
                }
            }
        }
    }

    private fun capture(reason: String) {
        val activity = activityRef?.get() ?: return
        if (activity.isFinishing || activity.isDestroyed) {
            return
        }
        lastCaptureMs.set(SystemClock.uptimeMillis())
        val stamp = SimpleDateFormat("yyyyMMdd_HHmmss", Locale.US).format(Date())
        val report = buildReport(reason, stamp)
        val savedName = saveToDownloads(activity.applicationContext, stamp, report)
        val clipText = if (report.length > MAX_CLIPBOARD_CHARS) {
            report.substring(report.length - MAX_CLIPBOARD_CHARS)
        } else {
            report
        }
        activity.runOnUiThread {
            if (activity.isFinishing || activity.isDestroyed) {
                return@runOnUiThread
            }
            try {
                val cm = activity.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                cm?.setPrimaryClip(ClipData.newPlainText("BBE Logcat", clipText))
            } catch (_: Throwable) {
            }
            val msg = if (savedName != null) {
                "Logcat copied & saved: Downloads/BBE_Logs/$savedName ($reason)"
            } else {
                "Logcat copied to clipboard ($reason)"
            }
            Toast.makeText(activity.applicationContext, msg, Toast.LENGTH_SHORT).show()
        }
    }

    private fun buildReport(reason: String, stamp: String): String {
        val sb = StringBuilder(16384)
        val now = SystemClock.uptimeMillis()
        sb.append("=== BBE AUTO LOGCAT ===\n")
        sb.append("timestamp=").append(stamp).append('\n')
        sb.append("reason=").append(reason).append('\n')
        sb.append("device=").append(Build.MANUFACTURER).append(' ').append(Build.MODEL)
            .append(" API=").append(Build.VERSION.SDK_INT).append('\n')
        sb.append("project=").append(activeProjectName.ifBlank { "<none>" }).append('\n')
        sb.append("frames=").append(frameCount.get())
            .append(" inFrame=").append(inFrame.get())
            .append(" inFrameElapsedMs=").append(if (inFrame.get()) now - frameStartMs.get() else 0L)
            .append(" lastStatus=0x").append(Integer.toHexString(lastStatus.get()))
            .append('\n')
        val rt = renderThreadRef?.get()
        if (rt != null) {
            sb.append("--- BbeRenderThread state=").append(rt.state).append(" ---\n")
            for (el in rt.stackTrace.take(24)) {
                sb.append("  at ").append(el.toString()).append('\n')
            }
        }
        sb.append("--- logcat --pid=").append(Process.myPid()).append(" ---\n")
        sb.append(readOwnLogcat())
        return sb.toString()
    }

    private fun readOwnLogcat(): String {
        return try {
            val proc = ProcessBuilder(
                "logcat",
                "-d",
                "-v",
                "time",
                "--pid=${Process.myPid()}"
            ).redirectErrorStream(true).start()
            val out = StringBuilder(16384)
            BufferedReader(InputStreamReader(proc.inputStream)).use { reader ->
                var line = reader.readLine()
                while (line != null) {
                    out.append(line).append('\n')
                    line = reader.readLine()
                }
            }
            if (!proc.waitFor(3L, TimeUnit.SECONDS)) {
                proc.destroyForcibly()
            }
            out.toString()
        } catch (t: Throwable) {
            "logcat_error=${t.javaClass.simpleName}: ${t.message}\n"
        }
    }

    private fun saveToDownloads(context: Context, stamp: String, content: String): String? {
        return try {
            val fileName = "bbe_logcat_${stamp}.txt"
            val values = ContentValues().apply {
                put(MediaStore.Downloads.DISPLAY_NAME, fileName)
                put(MediaStore.Downloads.MIME_TYPE, "text/plain")
                put(MediaStore.Downloads.RELATIVE_PATH, "${Environment.DIRECTORY_DOWNLOADS}/BBE_Logs")
            }
            val resolver = context.contentResolver
            val uri = resolver.insert(MediaStore.Downloads.EXTERNAL_CONTENT_URI, values) ?: return null
            resolver.openOutputStream(uri)?.use { os ->
                os.write(content.toByteArray(Charsets.UTF_8))
                os.flush()
            }
            fileName
        } catch (_: Throwable) {
            null
        }
    }
}
