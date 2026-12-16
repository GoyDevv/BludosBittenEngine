package com.bludosdev.bbe

import android.app.Activity
import android.content.Context
import android.content.Intent
import android.graphics.Color
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.os.Environment
import android.os.Handler
import android.os.HandlerThread
import android.os.SystemClock
import android.provider.OpenableColumns
import android.provider.Settings
import android.text.InputType
import android.view.Choreographer
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.Surface
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.WindowInsets
import android.view.WindowInsetsController
import android.view.WindowManager
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.window.OnBackInvokedCallback
import android.window.OnBackInvokedDispatcher
import java.io.ByteArrayOutputStream
import java.io.File
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

object BbeNativeBridge {
    init {
        System.loadLibrary("bbe_android")
    }

    external fun studioSetStorageRoot(path: String)
    external fun studioOnSurfaceCreated(surface: Surface, width: Int, height: Int, density: Float)
    external fun studioOnSurfaceChanged(width: Int, height: Int, density: Float)
    external fun studioOnSurfaceDestroyed()
    external fun studioOnPointerEvent(action: Int, xPx: Float, yPx: Float, pointerId: Int)
    external fun studioOnPinchZoom(
        scaleFactor: Float,
        panDxPx: Float,
        panDyPx: Float,
        focusXPx: Float,
        focusYPx: Float
    )
    external fun studioOnBackPressed(): Boolean
    external fun studioOnTextInput(text: String)
    external fun studioOnKeyEvent(androidKeyCode: Int, pressed: Boolean)
    external fun studioRenderFrame(): Boolean
    external fun drainPlaytestAudioCues(): FloatArray
    external fun studioIsPlaytestRunning(): Boolean
    external fun studioShouldStopAudio(): Boolean
    external fun studioAutoSave()
    external fun studioOnMultiTouch(pointerId: Int, action: Int, x: Float, y: Float)
    external fun studioPollImportRequest(): Boolean
    external fun studioDeliverImportedFile(filename: String, bytes: ByteArray): Boolean
    external fun studioSetConfigDir(path: String)
}

private class StudioSurfaceView(
    context: Context,
    private val onImeActionDone: () -> Unit = {}
) : SurfaceView(context) {
    private var multiTouchActive = false
    private var hasLastCentroid = false
    private var lastCx = 0f
    private var lastCy = 0f
    private var primaryPointerId = MotionEvent.INVALID_POINTER_ID
    private var composingLength = 0

    private val scaleDetector = ScaleGestureDetector(
        context,
        object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
            override fun onScale(detector: ScaleGestureDetector): Boolean {
                val sf = detector.scaleFactor
                if (sf.isFinite() && sf > 0f) {
                    BbeNativeBridge.studioOnPinchZoom(sf, 0f, 0f, detector.focusX, detector.focusY)
                }
                return true
            }
        }
    )

    init {
        isFocusable = true
        isFocusableInTouchMode = true
        scaleDetector.isQuickScaleEnabled = false
    }

    override fun onCheckIsTextEditor(): Boolean = true

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
        outAttrs.inputType = InputType.TYPE_CLASS_TEXT or
            InputType.TYPE_TEXT_FLAG_MULTI_LINE or
            InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI or
            EditorInfo.IME_FLAG_NO_FULLSCREEN or
            EditorInfo.IME_ACTION_DONE
        composingLength = 0
        return object : BaseInputConnection(this, false) {
            private fun clearComposing() {
                for (i in 0 until composingLength) {
                    BbeNativeBridge.studioOnKeyEvent(KeyEvent.KEYCODE_DEL, true)
                    BbeNativeBridge.studioOnKeyEvent(KeyEvent.KEYCODE_DEL, false)
                }
                composingLength = 0
            }

            override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
                clearComposing()
                val s = text?.toString().orEmpty()
                if (s.isNotEmpty()) {
                    BbeNativeBridge.studioOnTextInput(s)
                }
                return true
            }

            override fun setComposingText(text: CharSequence?, newCursorPosition: Int): Boolean {
                clearComposing()
                val s = text?.toString().orEmpty()
                if (s.isNotEmpty()) {
                    BbeNativeBridge.studioOnTextInput(s)
                    composingLength = s.codePointCount(0, s.length)
                }
                return true
            }

            override fun finishComposingText(): Boolean {
                composingLength = 0
                return super.finishComposingText()
            }

            override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
                val before = beforeLength.coerceAtLeast(0)
                val after = afterLength.coerceAtLeast(0)
                composingLength = (composingLength - before).coerceAtLeast(0)
                for (i in 0 until before) {
                    BbeNativeBridge.studioOnKeyEvent(KeyEvent.KEYCODE_DEL, true)
                    BbeNativeBridge.studioOnKeyEvent(KeyEvent.KEYCODE_DEL, false)
                }
                for (i in 0 until after) {
                    BbeNativeBridge.studioOnKeyEvent(KeyEvent.KEYCODE_FORWARD_DEL, true)
                    BbeNativeBridge.studioOnKeyEvent(KeyEvent.KEYCODE_FORWARD_DEL, false)
                }
                return true
            }

            override fun performEditorAction(editorAction: Int): Boolean {
                finishComposingText()
                onImeActionDone()
                return true
            }

            override fun sendKeyEvent(event: KeyEvent): Boolean {
                val pressed = event.action == KeyEvent.ACTION_DOWN
                if (event.action == KeyEvent.ACTION_DOWN || event.action == KeyEvent.ACTION_UP) {
                    if (pressed && event.keyCode == KeyEvent.KEYCODE_DEL && composingLength > 0) {
                        composingLength -= 1
                    }
                    BbeNativeBridge.studioOnKeyEvent(event.keyCode, pressed)
                }
                return true
            }
        }
    }

    private fun isStudioKey(keyCode: Int, event: KeyEvent): Boolean {
        return when (keyCode) {
            KeyEvent.KEYCODE_DEL,
            KeyEvent.KEYCODE_ENTER,
            KeyEvent.KEYCODE_NUMPAD_ENTER,
            KeyEvent.KEYCODE_FORWARD_DEL,
            KeyEvent.KEYCODE_TAB,
            KeyEvent.KEYCODE_ESCAPE,
            KeyEvent.KEYCODE_DPAD_UP,
            KeyEvent.KEYCODE_DPAD_DOWN,
            KeyEvent.KEYCODE_DPAD_LEFT,
            KeyEvent.KEYCODE_DPAD_RIGHT -> true
            else -> event.unicodeChar >= 32
        }
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (!isStudioKey(keyCode, event)) {
            return super.onKeyDown(keyCode, event)
        }
        BbeNativeBridge.studioOnKeyEvent(keyCode, true)
        val uni = event.unicodeChar
        if (uni >= 32) {
            BbeNativeBridge.studioOnTextInput(uni.toChar().toString())
        }
        return true
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        if (!isStudioKey(keyCode, event)) {
            return super.onKeyUp(keyCode, event)
        }
        BbeNativeBridge.studioOnKeyEvent(keyCode, false)
        return true
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val masked = event.actionMasked
        if (masked == MotionEvent.ACTION_DOWN) {
            composingLength = 0
        }
        val playtestActive = BbeNativeBridge.studioIsPlaytestRunning()
        if (playtestActive) {
            multiTouchActive = false
            hasLastCentroid = false
            when (masked) {
                MotionEvent.ACTION_DOWN -> {
                    val idx = event.actionIndex
                    val pid = event.getPointerId(idx)
                    val px = event.getX(idx)
                    val py = event.getY(idx)
                    primaryPointerId = pid
                    BbeNativeBridge.studioOnMultiTouch(pid, 0, px, py)
                    BbeNativeBridge.studioOnPointerEvent(0, px, py, pid)
                }
                MotionEvent.ACTION_POINTER_DOWN -> {
                    val idx = event.actionIndex
                    val pid = event.getPointerId(idx)
                    val px = event.getX(idx)
                    val py = event.getY(idx)
                    BbeNativeBridge.studioOnMultiTouch(pid, 0, px, py)
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP -> {
                    val idx = event.actionIndex
                    val pid = event.getPointerId(idx)
                    val px = event.getX(idx)
                    val py = event.getY(idx)
                    BbeNativeBridge.studioOnMultiTouch(pid, 1, px, py)
                    if (pid == primaryPointerId) {
                        primaryPointerId = MotionEvent.INVALID_POINTER_ID
                        BbeNativeBridge.studioOnPointerEvent(1, px, py, pid)
                    }
                }
                MotionEvent.ACTION_MOVE -> {
                    for (i in 0 until event.pointerCount) {
                        BbeNativeBridge.studioOnMultiTouch(
                            event.getPointerId(i),
                            2,
                            event.getX(i),
                            event.getY(i)
                        )
                    }
                    if (primaryPointerId != MotionEvent.INVALID_POINTER_ID) {
                        val idx = event.findPointerIndex(primaryPointerId)
                        if (idx >= 0) {
                            BbeNativeBridge.studioOnPointerEvent(
                                2,
                                event.getX(idx),
                                event.getY(idx),
                                primaryPointerId
                            )
                        }
                    }
                }
                MotionEvent.ACTION_CANCEL -> {
                    for (i in 0 until event.pointerCount) {
                        BbeNativeBridge.studioOnMultiTouch(
                            event.getPointerId(i),
                            3,
                            event.getX(i),
                            event.getY(i)
                        )
                    }
                    if (event.pointerCount > 0) {
                        val cancelPid = if (primaryPointerId != MotionEvent.INVALID_POINTER_ID) {
                            primaryPointerId
                        } else {
                            event.getPointerId(0)
                        }
                        val cancelIdx = event.findPointerIndex(cancelPid).let { if (it >= 0) it else 0 }
                        BbeNativeBridge.studioOnPointerEvent(
                            3,
                            event.getX(cancelIdx),
                            event.getY(cancelIdx),
                            cancelPid
                        )
                    }
                    primaryPointerId = MotionEvent.INVALID_POINTER_ID
                }
            }
            return true
        }

        scaleDetector.onTouchEvent(event)
        if (masked == MotionEvent.ACTION_CANCEL) {
            multiTouchActive = false
            hasLastCentroid = false
            val cancelPid = if (primaryPointerId != MotionEvent.INVALID_POINTER_ID) {
                primaryPointerId
            } else {
                event.getPointerId(0)
            }
            val cancelIdx = event.findPointerIndex(cancelPid).let { if (it >= 0) it else 0 }
            primaryPointerId = MotionEvent.INVALID_POINTER_ID
            BbeNativeBridge.studioOnPointerEvent(
                3,
                event.getX(cancelIdx),
                event.getY(cancelIdx),
                cancelPid
            )
            return true
        }
        if (masked == MotionEvent.ACTION_DOWN) {
            multiTouchActive = false
            hasLastCentroid = false
            primaryPointerId = event.getPointerId(event.actionIndex)
        } else if (masked == MotionEvent.ACTION_POINTER_DOWN || masked == MotionEvent.ACTION_POINTER_UP) {
            hasLastCentroid = false
        }
        if (event.pointerCount >= 2) {
            if (!multiTouchActive) {
                multiTouchActive = true
                val cancelPid = if (primaryPointerId != MotionEvent.INVALID_POINTER_ID) {
                    primaryPointerId
                } else {
                    event.getPointerId(0)
                }
                val cancelIdx = event.findPointerIndex(cancelPid).let { if (it >= 0) it else 0 }
                primaryPointerId = MotionEvent.INVALID_POINTER_ID
                BbeNativeBridge.studioOnPointerEvent(
                    3,
                    event.getX(cancelIdx),
                    event.getY(cancelIdx),
                    cancelPid
                )
            }
            if (masked == MotionEvent.ACTION_POINTER_DOWN || masked == MotionEvent.ACTION_POINTER_UP) {
                return true
            }
            val cx = (event.getX(0) + event.getX(1)) * 0.5f
            val cy = (event.getY(0) + event.getY(1)) * 0.5f
            if (masked == MotionEvent.ACTION_MOVE && hasLastCentroid) {
                val dx = cx - lastCx
                val dy = cy - lastCy
                if (dx != 0f || dy != 0f) {
                    BbeNativeBridge.studioOnPinchZoom(1.0f, dx, dy, cx, cy)
                }
            }
            lastCx = cx
            lastCy = cy
            hasLastCentroid = true
            return true
        }

        if (multiTouchActive) {
            if (masked == MotionEvent.ACTION_UP) {
                multiTouchActive = false
                hasLastCentroid = false
                primaryPointerId = MotionEvent.INVALID_POINTER_ID
            }
            return true
        }

        when (masked) {
            MotionEvent.ACTION_DOWN -> {
                val idx = event.actionIndex
                val pid = event.getPointerId(idx)
                primaryPointerId = pid
                BbeNativeBridge.studioOnPointerEvent(0, event.getX(idx), event.getY(idx), pid)
            }
            MotionEvent.ACTION_MOVE -> {
                val idx = if (primaryPointerId != MotionEvent.INVALID_POINTER_ID) {
                    event.findPointerIndex(primaryPointerId)
                } else {
                    0
                }
                if (idx >= 0) {
                    BbeNativeBridge.studioOnPointerEvent(
                        2,
                        event.getX(idx),
                        event.getY(idx),
                        event.getPointerId(idx)
                    )
                }
            }
            MotionEvent.ACTION_UP -> {
                val idx = if (primaryPointerId != MotionEvent.INVALID_POINTER_ID) {
                    event.findPointerIndex(primaryPointerId)
                } else {
                    event.actionIndex
                }
                val pid = if (idx >= 0) event.getPointerId(idx) else primaryPointerId
                primaryPointerId = MotionEvent.INVALID_POINTER_ID
                if (idx >= 0) {
                    BbeNativeBridge.studioOnPointerEvent(1, event.getX(idx), event.getY(idx), pid)
                }
            }
            MotionEvent.ACTION_POINTER_UP -> {
                val idx = event.actionIndex
                val pid = event.getPointerId(idx)
                if (pid == primaryPointerId) {
                    primaryPointerId = MotionEvent.INVALID_POINTER_ID
                    BbeNativeBridge.studioOnPointerEvent(1, event.getX(idx), event.getY(idx), pid)
                }
            }
        }
        return true
    }
}

class MainActivity : Activity(), SurfaceHolder.Callback {
    companion object {
        private const val REQUEST_CODE_IMPORT_FILE = 4102
        private const val MAX_IMPORT_BYTES = 32 * 1024 * 1024
    }

    private lateinit var surfaceView: StudioSurfaceView
    private lateinit var renderThread: HandlerThread
    private lateinit var renderHandler: Handler
    private var renderSurfaceReady = false
    private var renderResumed = false
    private var renderFrameScheduled = false
    @Volatile
    private var lastWantsKeyboard = false
    private var imeWasVisible = false
    @Volatile
    private var lastKbToggleMs = 0L
    private var backInvokedCallback: OnBackInvokedCallback? = null
    @Volatile
    private var isActivityDestroyed = false
    private val ioExecutor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "BbeImportIoThread").apply { isDaemon = true }
    }

    private val renderFrameCallback = Choreographer.FrameCallback {
        renderFrameScheduled = false
        if (!renderResumed || !renderSurfaceReady) {
            return@FrameCallback
        }
        val wantsKb = BbeNativeBridge.studioRenderFrame()
        val nowMs = SystemClock.uptimeMillis()
        if (wantsKb != lastWantsKeyboard && nowMs - lastKbToggleMs >= 180L) {
            lastWantsKeyboard = wantsKb
            lastKbToggleMs = nowMs
            runOnUiThread {
                toggleSoftKeyboard(wantsKb)
            }
        }
        if (BbeNativeBridge.studioShouldStopAudio()) {
            BbeAudioPlayer.stopAll()
        }
        val cues = BbeNativeBridge.drainPlaytestAudioCues()
        var idx = 0
        while (idx + 3 < cues.size) {
            BbeAudioPlayer.playCue(
                soundId = cues[idx].toInt(),
                volume = cues[idx + 1],
                pitch = cues[idx + 2],
                looping = cues[idx + 3] > 0.5f
            )
            idx += 4
        }
        if (BbeNativeBridge.studioPollImportRequest()) {
            runOnUiThread {
                launchFileImportPicker()
            }
        }
        scheduleRenderFrameOnThread()
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        applyStorageRoot()
        requestAllFilesAccessIfNeeded()

        renderThread = HandlerThread("BbeRenderThread").apply { start() }
        renderHandler = Handler(renderThread.looper)

        surfaceView = StudioSurfaceView(this) { handleImeDone() }
        surfaceView.holder.addCallback(this)
        surfaceView.setOnApplyWindowInsetsListener { view, insets ->
            val imeVisible = insets.isVisible(WindowInsets.Type.ime())
            if (imeWasVisible && !imeVisible) {
                lastWantsKeyboard = false
                lastKbToggleMs = SystemClock.uptimeMillis()
            }
            imeWasVisible = imeVisible
            view.onApplyWindowInsets(insets)
        }
        applyDisplayCutoutSafeArea()
        setContentView(surfaceView)
        enableImmersiveMode()

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            val callback = OnBackInvokedCallback {
                handleBackAction()
            }
            backInvokedCallback = callback
            onBackInvokedDispatcher.registerOnBackInvokedCallback(
                OnBackInvokedDispatcher.PRIORITY_DEFAULT,
                callback
            )
        }
    }

    override fun onResume() {
        super.onResume()
        applyStorageRoot()
        enableImmersiveMode()
        renderHandler.post {
            renderResumed = true
            scheduleRenderFrameOnThread()
        }
    }

    override fun onPause() {
        runOnRenderThreadSync(1500L) {
            renderResumed = false
            stopRenderFrameOnThread()
            BbeNativeBridge.studioAutoSave()
        }
        toggleSoftKeyboard(false)
        lastWantsKeyboard = false
        imeWasVisible = false
        lastKbToggleMs = SystemClock.uptimeMillis()
        BbeAudioPlayer.stopAll()
        super.onPause()
    }

    override fun onDestroy() {
        isActivityDestroyed = true
        ioExecutor.shutdownNow()
        surfaceView.holder.removeCallback(this)
        runOnRenderThreadSync(1500L) {
            renderResumed = false
            renderSurfaceReady = false
            stopRenderFrameOnThread()
            BbeNativeBridge.studioOnSurfaceDestroyed()
        }
        renderThread.quitSafely()
        try {
            renderThread.join(1500L)
        } catch (_: InterruptedException) {
            Thread.currentThread().interrupt()
        }
        BbeAudioPlayer.stopAll()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
            backInvokedCallback?.let { callback ->
                onBackInvokedDispatcher.unregisterOnBackInvokedCallback(callback)
            }
            backInvokedCallback = null
        }
        super.onDestroy()
    }

    @Suppress("DEPRECATION")
    override fun onBackPressed() {
        handleBackAction()
    }

    private fun handleBackAction() {
        if (!BbeNativeBridge.studioOnBackPressed()) {
            finish()
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        if (hasFocus) {
            enableImmersiveMode()
        }
    }

    override fun surfaceCreated(holder: SurfaceHolder) {
        val surface = holder.surface
        val frame = holder.surfaceFrame
        val w = frame.width().coerceAtLeast(1)
        val h = frame.height().coerceAtLeast(1)
        val density = resources.displayMetrics.density
        renderHandler.post {
            if (surface.isValid) {
                BbeNativeBridge.studioOnSurfaceCreated(surface, w, h, density)
                renderSurfaceReady = true
                scheduleRenderFrameOnThread()
            }
        }
    }

    override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
        val w = width.coerceAtLeast(1)
        val h = height.coerceAtLeast(1)
        val density = resources.displayMetrics.density
        renderHandler.post {
            if (renderSurfaceReady) {
                BbeNativeBridge.studioOnSurfaceChanged(w, h, density)
            }
        }
    }

    override fun surfaceDestroyed(holder: SurfaceHolder) {
        runOnRenderThreadSync(3000L) {
            renderSurfaceReady = false
            stopRenderFrameOnThread()
            BbeNativeBridge.studioOnSurfaceDestroyed()
        }
    }

    private fun runOnRenderThreadSync(timeoutMs: Long, action: () -> Unit) {
        val latch = CountDownLatch(1)
        val posted = renderHandler.post {
            try {
                action()
            } finally {
                latch.countDown()
            }
        }
        if (posted) {
            try {
                latch.await(timeoutMs, TimeUnit.MILLISECONDS)
            } catch (_: InterruptedException) {
                Thread.currentThread().interrupt()
            }
        }
    }

    private fun handleImeDone() {
        BbeNativeBridge.studioOnKeyEvent(KeyEvent.KEYCODE_ENTER, true)
        BbeNativeBridge.studioOnKeyEvent(KeyEvent.KEYCODE_ENTER, false)
        if (lastWantsKeyboard) {
            lastWantsKeyboard = false
            lastKbToggleMs = SystemClock.uptimeMillis()
            toggleSoftKeyboard(false)
        }
    }

    private fun scheduleRenderFrameOnThread() {
        if (!renderFrameScheduled && renderResumed && renderSurfaceReady) {
            renderFrameScheduled = true
            Choreographer.getInstance().postFrameCallback(renderFrameCallback)
        }
    }

    private fun stopRenderFrameOnThread() {
        if (renderFrameScheduled) {
            renderFrameScheduled = false
            Choreographer.getInstance().removeFrameCallback(renderFrameCallback)
        }
    }

    private fun toggleSoftKeyboard(show: Boolean) {
        val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager ?: return
        if (show) {
            surfaceView.post {
                surfaceView.requestFocus()
                imm.showSoftInput(surfaceView, InputMethodManager.SHOW_IMPLICIT)
            }
        } else {
            imm.hideSoftInputFromWindow(surfaceView.windowToken, 0)
        }
    }

    private fun applyStorageRoot() {
        val preferred = if (Environment.isExternalStorageManager()) {
            File(Environment.getExternalStoragePublicDirectory(Environment.DIRECTORY_DOCUMENTS), "BBE")
        } else {
            File(getExternalFilesDir(null) ?: filesDir, "BBE")
        }
        val fallback = File(getExternalFilesDir(null) ?: filesDir, "BBE")
        val root = if ((preferred.exists() || preferred.mkdirs()) && preferred.canWrite()) {
            preferred
        } else {
            fallback.mkdirs()
            fallback
        }
        BbeNativeBridge.studioSetStorageRoot(root.absolutePath)
        BbeNativeBridge.studioSetConfigDir(filesDir.absolutePath)
    }

    private fun requestAllFilesAccessIfNeeded() {
        val prefs = getSharedPreferences("bbe_prefs", Context.MODE_PRIVATE)
        val alreadyRequested = prefs.getBoolean("requested_storage_once", false)
        if (!alreadyRequested && !Environment.isExternalStorageManager()) {
            prefs.edit().putBoolean("requested_storage_once", true).apply()
            val openedPerApp = runCatching {
                val intent = Intent(
                    Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                    Uri.parse("package:$packageName")
                )
                startActivity(intent)
            }.isSuccess
            if (!openedPerApp) {
                runCatching {
                    startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
                }
            }
        }
    }

    @Suppress("DEPRECATION")
    private fun launchFileImportPicker() {
        if (isActivityDestroyed || isFinishing) {
            return
        }
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
        }
        runCatching {
            startActivityForResult(intent, REQUEST_CODE_IMPORT_FILE)
        }
    }

    @Suppress("DEPRECATION")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == REQUEST_CODE_IMPORT_FILE && resultCode == RESULT_OK) {
            val uri = data?.data ?: return
            importSelectedDocument(uri)
        }
    }

    private fun importSelectedDocument(uri: Uri) {
        ioExecutor.execute {
            val name = resolveDisplayName(uri)
            val bytes = readBoundedBytes(uri, MAX_IMPORT_BYTES) ?: return@execute
            if (!isActivityDestroyed) {
                renderHandler.post {
                    if (!isActivityDestroyed) {
                        BbeNativeBridge.studioDeliverImportedFile(name, bytes)
                    }
                }
            }
        }
    }

    private fun resolveDisplayName(uri: Uri): String {
        val queried = runCatching {
            contentResolver.query(
                uri,
                arrayOf(OpenableColumns.DISPLAY_NAME),
                null,
                null,
                null
            )?.use { cursor ->
                val nameIdx = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                if (nameIdx >= 0 && cursor.moveToFirst()) {
                    cursor.getString(nameIdx)
                } else {
                    null
                }
            }
        }.getOrNull()
        val trimmed = queried?.trim().orEmpty()
        return if (trimmed.isNotEmpty()) trimmed else "imported_asset.bin"
    }

    private fun readBoundedBytes(uri: Uri, maxBytes: Int): ByteArray? {
        return runCatching {
            contentResolver.openInputStream(uri)?.use { input ->
                val out = ByteArrayOutputStream()
                val buffer = ByteArray(16 * 1024)
                var total = 0
                while (total < maxBytes) {
                    val toRead = minOf(buffer.size, maxBytes - total)
                    val n = input.read(buffer, 0, toRead)
                    if (n <= 0) break
                    out.write(buffer, 0, n)
                    total += n
                }
                if (total == maxBytes && input.read() != -1) {
                    null
                } else {
                    out.toByteArray()
                }
            }
        }.getOrNull()
    }

    private fun applyDisplayCutoutSafeArea() {
        window.decorView.setBackgroundColor(Color.BLACK)
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_NEVER
            }
        }
    }

    private fun enableImmersiveMode() {
        applyDisplayCutoutSafeArea()
        window.insetsController?.let { controller ->
            controller.hide(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars())
            controller.systemBarsBehavior =
                WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }
    }
}
