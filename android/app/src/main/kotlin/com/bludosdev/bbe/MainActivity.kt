package com.bludosdev.bbe

import android.app.Activity
import android.content.ClipData
import android.content.ClipboardManager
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
import android.provider.DocumentsContract
import android.provider.OpenableColumns
import android.provider.Settings
import android.text.InputType
import android.view.Choreographer
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.Surface
import android.view.SurfaceHolder
import android.view.LayoutInflater
import android.view.SurfaceView
import android.view.View
import android.view.ViewGroup
import android.widget.FrameLayout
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
import java.util.Locale
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import kotlin.math.hypot

object BbeNativeBridge {
    const val FRAME_STATUS_WANTS_KEYBOARD = 1 shl 0
    const val FRAME_STATUS_WANTS_MULTILINE_IME = 1 shl 1
    const val FRAME_STATUS_HAS_PENDING_CRASH = 1 shl 2
    const val FRAME_STATUS_SHOULD_STOP_AUDIO = 1 shl 3
    const val FRAME_STATUS_HAS_AUDIO_CUES = 1 shl 4
    const val FRAME_STATUS_IMPORT_REQUESTED = 1 shl 5
    const val FRAME_STATUS_PROJECT_IMPORT_REQUESTED = 1 shl 6
    const val FRAME_STATUS_STORAGE_ACCESS_REQUESTED = 1 shl 7
    const val FRAME_STATUS_PLAYTEST_RUNNING = 1 shl 8
    const val FRAME_STATUS_ACTIVE_PROJECT_CHANGED = 1 shl 9
    const val FRAME_STATUS_WANTS_POINTER_CAPTURE = 1 shl 10
    const val FRAME_STATUS_FRAME_RENDERED = 1 shl 11
    const val FRAME_STATUS_MASK_12BIT = 0x0FFF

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
    external fun studioOnKeyWithMeta(keyCode: Int, isDown: Boolean, metaState: Int)
    external fun studioOnMoveCursor(delta: Int)
    external fun studioRenderFrame(frameTimeNanos: Long): Int
    external fun drainPlaytestAudioCues(): FloatArray
    external fun studioIsPlaytestRunning(): Boolean
    external fun studioShouldStopAudio(): Boolean
    external fun studioAutoSave()
    external fun studioOnTrimMemory(level: Int)
    external fun studioOnMultiTouch(pointerId: Int, action: Int, x: Float, y: Float)
    external fun studioPollImportRequest(): Boolean
    external fun studioDeliverImportedFile(filename: String, bytes: ByteArray): Boolean
    external fun studioNotifyImportError(filename: String, reason: String)
    external fun studioReportImportProgress(phase: String, filename: String, progress: Float, detail: String)
    external fun studioSetConfigDir(path: String)
    external fun studioSetImeInset(bottomPx: Int)
    external fun studioWantsMultilineIme(): Boolean
    external fun studioSetStorageAccessGranted(granted: Boolean)
    external fun studioPollStorageAccessRequest(): Boolean
    external fun studioOnPinchEnd()
    external fun studioTakePendingCrashReport(): String
    external fun studioGetActiveProjectName(): String
    external fun studioIsPointInEditorJoystickZone(xPx: Float, yPx: Float): Boolean
    external fun studioSetEditorJoystick(active: Boolean, originXPx: Float, originYPx: Float, dx: Float, dy: Float)
    external fun studioClearTextFocus()
    external fun studioPollProjectImportRequest(): Boolean
    external fun studioImportProjectFromStaging(stagingDir: String, suggestedName: String): String
    external fun studioNotifyProjectImportError(reason: String)
    external fun studioOnMouseRelative(dx: Float, dy: Float, buttonState: Int)
    external fun studioOnMouseScroll(hscroll: Float, vscroll: Float, xPx: Float, yPx: Float)
    external fun studioOnMouseHover(xPx: Float, yPx: Float, buttonState: Int)
    external fun studioOnMouseButton(xPx: Float, yPx: Float, button: Int, pressed: Boolean, buttonState: Int)
    external fun studioOnStylusEvent(action: Int, xPx: Float, yPx: Float, pressure: Float, tilt: Float, pointerId: Int)
    external fun studioSetPendingCrashDir(path: String)
    external fun audioInit(sampleRate: Int): Boolean
    external fun audioLoadClip(clipId: Int, bytes: ByteArray, isOgg: Boolean): Boolean
    external fun audioPlayClip(
        clipId: Int,
        gain: Float,
        pitch: Float,
        looping: Boolean,
        bus: Int,
        isSpatial: Boolean,
        x: Float,
        y: Float,
        z: Float
    ): Long
    external fun audioSetListener(px: Float, py: Float, pz: Float, fx: Float, fy: Float, fz: Float)
    external fun audioSetReverbPreset(preset: Int)
    external fun audioStopAll()
    external fun audioRenderPcm16(outBuffer: ShortArray): Int
    external fun coopHostStart(bindAddr: String, hostName: String, hotelSeed: Long, maxPlayers: Int): String
    external fun coopJoin(hostAddr: String, joinCode: String, playerName: String): Boolean
    external fun coopRelayHostStart(relayAddr: String, hostName: String, hotelSeed: Long, maxPlayers: Int): String
    external fun coopRelayJoin(relayAddr: String, joinCode: String, playerName: String): Boolean
    external fun coopSendVoicePcm16(pcm: ShortArray, sampleRate: Int, x: Float, y: Float, z: Float, maxDist: Float, occlusion: Float): Boolean
    external fun coopStep(dtSec: Float): Int
    external fun coopStop()
    external fun hotelGenerateSummaryJson(seed: Long, floorCount: Int, roomsPerFloor: Int): String
    external fun engineSetQualityPreset(presetId: Int): String
    external fun engineSaveProfileJson(path: String, payloadJson: String): Boolean
    external fun engineLoadProfileJson(path: String): String
    external fun takePendingApkInstallPath(): String?
    external fun setSigningKeyVaultDir(path: String)
    external fun setAndroidTemplateApkPath(path: String)
    external fun setStandaloneGamePakPath(path: String)
    external fun takePendingKeyMirrorPath(): String?
    external fun takePendingClipboardText(): String?
    external fun mcpGetRelayConfigJson(): String?
    external fun mcpReportRelayStatus(connected: Boolean, quotaUsed: Long, quotaLimit: Long)
}

private sealed class ImportReadResult {
    class Success(val bytes: ByteArray) : ImportReadResult()
    class Error(val reason: String) : ImportReadResult()
}

private class StudioSurfaceView(
    context: Context,
    private val onImeActionDone: () -> Unit = {},
    private val onImeBackDismiss: () -> Unit = {},
    private val onPointerTouchEvent: (MotionEvent) -> Boolean = { false },
    private val onPointerCaptureChanged: (Boolean) -> Unit = {}
) : SurfaceView(context) {
    private var multiTouchActive = false
    private var suppressUntilAllUp = false
    private var primaryPointerId = MotionEvent.INVALID_POINTER_ID
    private var pinchId0 = MotionEvent.INVALID_POINTER_ID
    private var pinchId1 = MotionEvent.INVALID_POINTER_ID
    private var lastPinchSpan = 0f
    private var editorJoyPointerId = MotionEvent.INVALID_POINTER_ID
    private var editorJoyOriginX = 0f
    private var editorJoyOriginY = 0f
    private var lastPinchCx = 0f
    private var lastPinchCy = 0f
    private var composingLength = 0

    init {
        isFocusable = true
        isFocusableInTouchMode = true
    }

    override fun onPointerCaptureChange(hasCapture: Boolean) {
        super.onPointerCaptureChange(hasCapture)
        onPointerCaptureChanged(hasCapture)
    }

    override fun onCheckIsTextEditor(): Boolean = true

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection {
        val multiline = BbeNativeBridge.studioWantsMultilineIme()
        outAttrs.inputType = if (multiline) {
            InputType.TYPE_CLASS_TEXT or
                InputType.TYPE_TEXT_FLAG_MULTI_LINE or
                InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        } else {
            InputType.TYPE_CLASS_TEXT or
                InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS
        }
        outAttrs.imeOptions = if (multiline) {
            EditorInfo.IME_FLAG_NO_EXTRACT_UI or
                EditorInfo.IME_FLAG_NO_FULLSCREEN or
                EditorInfo.IME_FLAG_NO_ENTER_ACTION
        } else {
            EditorInfo.IME_FLAG_NO_EXTRACT_UI or
                EditorInfo.IME_FLAG_NO_FULLSCREEN or
                EditorInfo.IME_ACTION_DONE
        }
        val virtualAnchor = 1000
        var virtualCursor = virtualAnchor
        outAttrs.initialSelStart = virtualAnchor
        outAttrs.initialSelEnd = virtualAnchor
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
                if (BbeNativeBridge.studioWantsMultilineIme()) {
                    BbeNativeBridge.studioOnTextInput("\n")
                    return true
                }
                onImeActionDone()
                return true
            }

            override fun getTextBeforeCursor(n: Int, flags: Int): CharSequence {
                val count = n.coerceIn(0, virtualCursor.coerceIn(0, 2000))
                return " ".repeat(count)
            }

            override fun getTextAfterCursor(n: Int, flags: Int): CharSequence {
                val count = n.coerceIn(0, (2000 - virtualCursor).coerceIn(0, 2000))
                return " ".repeat(count)
            }

            override fun getSelectedText(flags: Int): CharSequence? = null

            override fun setSelection(start: Int, end: Int): Boolean {
                val delta = start - virtualCursor
                virtualCursor = start
                if (delta != 0) {
                    BbeNativeBridge.studioOnMoveCursor(delta)
                }
                if (virtualCursor < 128 || virtualCursor > 1872) {
                    virtualCursor = virtualAnchor
                    val imm = context.getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager
                    imm?.updateSelection(this@StudioSurfaceView, virtualAnchor, virtualAnchor, -1, -1)
                }
                return true
            }

            override fun sendKeyEvent(event: KeyEvent): Boolean {
                val pressed = event.action == KeyEvent.ACTION_DOWN
                if (event.action == KeyEvent.ACTION_DOWN || event.action == KeyEvent.ACTION_UP) {
                    if (pressed && event.keyCode == KeyEvent.KEYCODE_DEL && composingLength > 0) {
                        composingLength -= 1
                    }
                    BbeNativeBridge.studioOnKeyWithMeta(event.keyCode, pressed, event.metaState)
                }
                return true
            }
        }
    }

    private fun isStudioKey(keyCode: Int, event: KeyEvent): Boolean {
        if (keyCode in KeyEvent.KEYCODE_A..KeyEvent.KEYCODE_Z ||
            keyCode in KeyEvent.KEYCODE_0..KeyEvent.KEYCODE_9 ||
            keyCode in KeyEvent.KEYCODE_NUMPAD_0..KeyEvent.KEYCODE_NUMPAD_9 ||
            keyCode in KeyEvent.KEYCODE_F1..KeyEvent.KEYCODE_F12
        ) {
            return true
        }
        return when (keyCode) {
            KeyEvent.KEYCODE_DEL,
            KeyEvent.KEYCODE_ENTER,
            KeyEvent.KEYCODE_NUMPAD_ENTER,
            KeyEvent.KEYCODE_FORWARD_DEL,
            KeyEvent.KEYCODE_TAB,
            KeyEvent.KEYCODE_ESCAPE,
            KeyEvent.KEYCODE_SPACE,
            KeyEvent.KEYCODE_DPAD_UP,
            KeyEvent.KEYCODE_DPAD_DOWN,
            KeyEvent.KEYCODE_DPAD_LEFT,
            KeyEvent.KEYCODE_DPAD_RIGHT,
            KeyEvent.KEYCODE_MOVE_HOME,
            KeyEvent.KEYCODE_MOVE_END,
            KeyEvent.KEYCODE_PAGE_UP,
            KeyEvent.KEYCODE_PAGE_DOWN,
            KeyEvent.KEYCODE_INSERT,
            KeyEvent.KEYCODE_CTRL_LEFT,
            KeyEvent.KEYCODE_CTRL_RIGHT,
            KeyEvent.KEYCODE_SHIFT_LEFT,
            KeyEvent.KEYCODE_SHIFT_RIGHT,
            KeyEvent.KEYCODE_ALT_LEFT,
            KeyEvent.KEYCODE_ALT_RIGHT,
            KeyEvent.KEYCODE_META_LEFT,
            KeyEvent.KEYCODE_META_RIGHT,
            KeyEvent.KEYCODE_MINUS,
            KeyEvent.KEYCODE_EQUALS,
            KeyEvent.KEYCODE_LEFT_BRACKET,
            KeyEvent.KEYCODE_RIGHT_BRACKET,
            KeyEvent.KEYCODE_BACKSLASH,
            KeyEvent.KEYCODE_SEMICOLON,
            KeyEvent.KEYCODE_APOSTROPHE,
            KeyEvent.KEYCODE_SLASH,
            KeyEvent.KEYCODE_COMMA,
            KeyEvent.KEYCODE_PERIOD,
            KeyEvent.KEYCODE_GRAVE,
            KeyEvent.KEYCODE_PLUS -> true
            else -> event.unicodeChar >= 32
        }
    }

    override fun onKeyPreIme(keyCode: Int, event: KeyEvent): Boolean {
        if (keyCode == KeyEvent.KEYCODE_BACK && event.action == KeyEvent.ACTION_UP) {
            onImeBackDismiss()
        }
        return super.onKeyPreIme(keyCode, event)
    }

    fun handleHardwareKeyEvent(event: KeyEvent): Boolean {
        val keyCode = event.keyCode
        if (!isStudioKey(keyCode, event)) {
            return false
        }
        val isDown = event.action == KeyEvent.ACTION_DOWN
        if (!isDown && event.action != KeyEvent.ACTION_UP) {
            return false
        }
        if (isDown && keyCode == KeyEvent.KEYCODE_DEL && composingLength > 0) {
            composingLength -= 1
        }
        BbeNativeBridge.studioOnKeyWithMeta(keyCode, isDown, event.metaState)
        if (isDown && !event.isCtrlPressed && !event.isAltPressed && !event.isMetaPressed) {
            val uni = event.unicodeChar
            if (uni >= 32) {
                BbeNativeBridge.studioOnTextInput(uni.toChar().toString())
            }
        }
        return true
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        return if (handleHardwareKeyEvent(event)) {
            true
        } else {
            super.onKeyDown(keyCode, event)
        }
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        return if (handleHardwareKeyEvent(event)) {
            true
        } else {
            super.onKeyUp(keyCode, event)
        }
    }

    private fun releaseEditorJoystick() {
        if (editorJoyPointerId != MotionEvent.INVALID_POINTER_ID) {
            editorJoyPointerId = MotionEvent.INVALID_POINTER_ID
            BbeNativeBridge.studioSetEditorJoystick(false, 0f, 0f, 0f, 0f)
        }
    }

    private fun updateEditorJoystick(px: Float, py: Float) {
        BbeNativeBridge.studioSetEditorJoystick(true, px, py, 0f, 0f)
    }

    private fun resetGestureState() {
        releaseEditorJoystick()
        multiTouchActive = false
        suppressUntilAllUp = false
        primaryPointerId = MotionEvent.INVALID_POINTER_ID
        pinchId0 = MotionEvent.INVALID_POINTER_ID
        pinchId1 = MotionEvent.INVALID_POINTER_ID
        lastPinchSpan = 0f
        lastPinchCx = 0f
        lastPinchCy = 0f
    }

    private fun initPinchTracking(event: MotionEvent, idx0: Int, idx1: Int) {
        val x0 = event.getX(idx0)
        val y0 = event.getY(idx0)
        val x1 = event.getX(idx1)
        val y1 = event.getY(idx1)
        lastPinchSpan = hypot(x1 - x0, y1 - y0)
        lastPinchCx = (x0 + x1) * 0.5f
        lastPinchCy = (y0 + y1) * 0.5f
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        if (onPointerTouchEvent(event)) {
            return true
        }
        val masked = event.actionMasked
        if (masked == MotionEvent.ACTION_DOWN) {
            composingLength = 0
        }
        val playtestActive = BbeNativeBridge.studioIsPlaytestRunning()
        if (playtestActive) {
            releaseEditorJoystick()
            if (multiTouchActive) {
                BbeNativeBridge.studioOnPinchEnd()
            }
            multiTouchActive = false
            suppressUntilAllUp = false
            pinchId0 = MotionEvent.INVALID_POINTER_ID
            pinchId1 = MotionEvent.INVALID_POINTER_ID
            lastPinchSpan = 0f
            lastPinchCx = 0f
            lastPinchCy = 0f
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

        if (masked == MotionEvent.ACTION_CANCEL) {
            if (multiTouchActive) {
                BbeNativeBridge.studioOnPinchEnd()
            } else if (!suppressUntilAllUp && event.pointerCount > 0) {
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
            resetGestureState()
            return true
        }

        if (masked == MotionEvent.ACTION_DOWN) {
            resetGestureState()
            val idx = event.actionIndex
            val pid = event.getPointerId(idx)
            val px = event.getX(idx)
            val py = event.getY(idx)
            if (BbeNativeBridge.studioIsPointInEditorJoystickZone(px, py)) {
                editorJoyPointerId = pid
                editorJoyOriginX = px
                editorJoyOriginY = py
                updateEditorJoystick(px, py)
            } else {
                primaryPointerId = pid
                BbeNativeBridge.studioOnPointerEvent(0, px, py, pid)
            }
            return true
        }

        if (suppressUntilAllUp) {
            if (masked == MotionEvent.ACTION_UP) {
                resetGestureState()
            }
            return true
        }

        if (!multiTouchActive && masked == MotionEvent.ACTION_POINTER_DOWN && event.pointerCount >= 2) {
            val newIdx = event.actionIndex
            val newPid = event.getPointerId(newIdx)
            val newPx = event.getX(newIdx)
            val newPy = event.getY(newIdx)
            if (editorJoyPointerId != MotionEvent.INVALID_POINTER_ID) {
                if (primaryPointerId == MotionEvent.INVALID_POINTER_ID) {
                    primaryPointerId = newPid
                    BbeNativeBridge.studioOnPointerEvent(0, newPx, newPy, newPid)
                }
                return true
            }
            if (BbeNativeBridge.studioIsPointInEditorJoystickZone(newPx, newPy)) {
                editorJoyPointerId = newPid
                editorJoyOriginX = newPx
                editorJoyOriginY = newPy
                updateEditorJoystick(newPx, newPy)
                return true
            }
            releaseEditorJoystick()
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
            multiTouchActive = true
            suppressUntilAllUp = false
            pinchId0 = event.getPointerId(0)
            pinchId1 = event.getPointerId(1)
            initPinchTracking(event, 0, 1)
            return true
        }

        if (multiTouchActive) {
            when (masked) {
                MotionEvent.ACTION_POINTER_DOWN -> {
                    if (event.findPointerIndex(pinchId0) < 0 || event.findPointerIndex(pinchId1) < 0) {
                        if (event.pointerCount >= 2) {
                            pinchId0 = event.getPointerId(0)
                            pinchId1 = event.getPointerId(1)
                            initPinchTracking(event, 0, 1)
                        }
                    }
                }
                MotionEvent.ACTION_POINTER_UP -> {
                    val upIdx = event.actionIndex
                    val upPid = event.getPointerId(upIdx)
                    val remainingCount = event.pointerCount - 1
                    if (remainingCount >= 2) {
                        if (upPid == pinchId0 || upPid == pinchId1) {
                            var firstIdx = -1
                            var secondIdx = -1
                            for (i in 0 until event.pointerCount) {
                                if (i == upIdx) continue
                                if (firstIdx < 0) {
                                    firstIdx = i
                                } else if (secondIdx < 0) {
                                    secondIdx = i
                                    break
                                }
                            }
                            if (firstIdx >= 0 && secondIdx >= 0) {
                                pinchId0 = event.getPointerId(firstIdx)
                                pinchId1 = event.getPointerId(secondIdx)
                                initPinchTracking(event, firstIdx, secondIdx)
                            }
                        }
                    } else {
                        BbeNativeBridge.studioOnPinchEnd()
                        multiTouchActive = false
                        pinchId0 = MotionEvent.INVALID_POINTER_ID
                        pinchId1 = MotionEvent.INVALID_POINTER_ID
                        primaryPointerId = MotionEvent.INVALID_POINTER_ID
                        lastPinchSpan = 0f
                        lastPinchCx = 0f
                        lastPinchCy = 0f
                        suppressUntilAllUp = remainingCount >= 1
                    }
                }
                MotionEvent.ACTION_MOVE -> {
                    if (event.pointerCount >= 2) {
                        val idx0 = event.findPointerIndex(pinchId0)
                        val idx1 = event.findPointerIndex(pinchId1)
                        if (idx0 >= 0 && idx1 >= 0) {
                            val x0 = event.getX(idx0)
                            val y0 = event.getY(idx0)
                            val x1 = event.getX(idx1)
                            val y1 = event.getY(idx1)
                            val currSpan = hypot(x1 - x0, y1 - y0)
                            val cx = (x0 + x1) * 0.5f
                            val cy = (y0 + y1) * 0.5f
                            val dx = cx - lastPinchCx
                            val dy = cy - lastPinchCy
                            val scaleFactor = if (lastPinchSpan >= 32f && currSpan >= 32f) {
                                (currSpan / lastPinchSpan).coerceIn(0.5f, 2.0f)
                            } else {
                                1.0f
                            }
                            BbeNativeBridge.studioOnPinchZoom(scaleFactor, dx, dy, cx, cy)
                            lastPinchSpan = currSpan
                            lastPinchCx = cx
                            lastPinchCy = cy
                        } else {
                            pinchId0 = event.getPointerId(0)
                            pinchId1 = event.getPointerId(1)
                            initPinchTracking(event, 0, 1)
                        }
                    }
                }
                MotionEvent.ACTION_UP -> {
                    BbeNativeBridge.studioOnPinchEnd()
                    resetGestureState()
                }
            }
            return true
        }

        when (masked) {
            MotionEvent.ACTION_MOVE -> {
                if (editorJoyPointerId != MotionEvent.INVALID_POINTER_ID) {
                    val joyIdx = event.findPointerIndex(editorJoyPointerId)
                    if (joyIdx >= 0) {
                        updateEditorJoystick(event.getX(joyIdx), event.getY(joyIdx))
                    }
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
            MotionEvent.ACTION_UP -> {
                val upPid = event.getPointerId(event.actionIndex)
                val upX = event.getX(event.actionIndex)
                val upY = event.getY(event.actionIndex)
                val hadPrimary = primaryPointerId != MotionEvent.INVALID_POINTER_ID
                val primaryUpIdx = if (hadPrimary) event.findPointerIndex(primaryPointerId) else -1
                val primaryPid = primaryPointerId
                resetGestureState()
                if (hadPrimary && primaryUpIdx >= 0) {
                    BbeNativeBridge.studioOnPointerEvent(
                        1,
                        event.getX(primaryUpIdx),
                        event.getY(primaryUpIdx),
                        primaryPid
                    )
                } else if (hadPrimary && upPid == primaryPid) {
                    BbeNativeBridge.studioOnPointerEvent(1, upX, upY, upPid)
                }
            }
            MotionEvent.ACTION_POINTER_UP -> {
                val idx = event.actionIndex
                val pid = event.getPointerId(idx)
                if (pid == editorJoyPointerId) {
                    releaseEditorJoystick()
                } else if (pid == primaryPointerId) {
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
        private const val REQUEST_CODE_IMPORT_PROJECT_TREE = 4103
        private const val MAX_PROJECT_IMPORT_BYTES = 256L * 1024L * 1024L
        private const val MAX_IMPORT_BYTES = 64 * 1024 * 1024
        private const val IMPORT_PROGRESS_BYTES_STEP = 256 * 1024
        private const val IMPORT_PROGRESS_INTERVAL_MS = 60L
        private const val ACTION_APK_INSTALL_STATUS = "com.bludosdev.bbe.ACTION_APK_INSTALL_STATUS"
    }

    private lateinit var surfaceView: StudioSurfaceView
    private var startupOverlay: View? = null
    private var startupOverlayShownAtMs: Long = 0L
    @Volatile
    private var firstFrameRendered = false
    private lateinit var renderThread: HandlerThread
    private lateinit var renderHandler: Handler
    private var renderSurfaceReady = false
    private var renderResumed = false
    private var renderFrameScheduled = false
    @Volatile
    private var lastWantsKeyboard = false
    @Volatile
    private var lastWantsMultiline = false
    private var imeWasVisible = false
    private var lastImeBottomPx = 0
    @Volatile
    private var lastKbToggleMs = 0L
    private var backInvokedCallback: OnBackInvokedCallback? = null
    @Volatile
    private var isActivityDestroyed = false
    @Volatile
    private var isActivityResumed = false
    private var lastSyncedProjectName = ""
    @Volatile
    private var lastWantsPointerCapture = false
    private var pointerCaptureBridge: PointerCaptureBridge? = null
    private val surfaceWindowLocation = IntArray(2)
    private val ioExecutor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "BbeImportIoThread").apply { isDaemon = true }
    }

    private val renderFrameCallback = Choreographer.FrameCallback { frameTimeNanos ->
        renderFrameScheduled = false
        if (!renderResumed || !renderSurfaceReady) {
            return@FrameCallback
        }
        val status = BbeNativeBridge.studioRenderFrame(frameTimeNanos)
        if (status >= 0 && (status and BbeNativeBridge.FRAME_STATUS_HAS_PENDING_CRASH) != 0) {
            val pendingCrash = BbeNativeBridge.studioTakePendingCrashReport()
            if (pendingCrash.isNotEmpty()) {
                renderResumed = false
                stopRenderFrameOnThread()
                McpRelayClient.stop()
        BbeAudioPlayer.stopAll()
                val crashProject = BbeNativeBridge.studioGetActiveProjectName()
                CrashHandler.handleRustCrash(this@MainActivity, pendingCrash, crashProject)
                return@FrameCallback
            }
        }
        if (status <= 0) {
            val pendingCrash = BbeNativeBridge.studioTakePendingCrashReport()
            if (pendingCrash.isNotEmpty()) {
                renderResumed = false
                stopRenderFrameOnThread()
                BbeAudioPlayer.stopAll()
                val crashProject = BbeNativeBridge.studioGetActiveProjectName()
                CrashHandler.handleRustCrash(this@MainActivity, pendingCrash, crashProject)
                return@FrameCallback
            }
            if (status < 0) {
                renderResumed = false
                stopRenderFrameOnThread()
                BbeAudioPlayer.stopAll()
                return@FrameCallback
            }
            scheduleRenderFrameOnThread()
            return@FrameCallback
        }
        val flags = status and BbeNativeBridge.FRAME_STATUS_MASK_12BIT
        if ((flags and BbeNativeBridge.FRAME_STATUS_FRAME_RENDERED) != 0) {
            if (!firstFrameRendered) {
                firstFrameRendered = true
                BbeAudioPlayer.startNativeStream()
                runOnUiThread {
                    dismissStartupOverlay()
                }
            }
            BbeNativeBridge.coopStep(1f / 60f)
            if ((flags and BbeNativeBridge.FRAME_STATUS_ACTIVE_PROJECT_CHANGED) != 0) {
                val activeProject = BbeNativeBridge.studioGetActiveProjectName()
                if (activeProject != lastSyncedProjectName) {
                    lastSyncedProjectName = activeProject
                    CrashHandler.updateProject(this@MainActivity, activeProject)
                }
            }
            val wantsKb = (flags and BbeNativeBridge.FRAME_STATUS_WANTS_KEYBOARD) != 0
            val wantsMultiline = wantsKb && (flags and BbeNativeBridge.FRAME_STATUS_WANTS_MULTILINE_IME) != 0
            val nowMs = SystemClock.uptimeMillis()
            if (wantsKb != lastWantsKeyboard && nowMs - lastKbToggleMs >= 180L) {
                lastWantsKeyboard = wantsKb
                lastWantsMultiline = wantsMultiline
                lastKbToggleMs = nowMs
                runOnUiThread {
                    if (!isActivityResumed || isActivityDestroyed) return@runOnUiThread
                    toggleSoftKeyboard(wantsKb)
                }
            } else if (wantsKb && wantsMultiline != lastWantsMultiline) {
                lastWantsMultiline = wantsMultiline
                runOnUiThread {
                    if (!isActivityResumed || isActivityDestroyed) return@runOnUiThread
                    restartSoftKeyboardInput()
                }
            }
            if ((flags and BbeNativeBridge.FRAME_STATUS_SHOULD_STOP_AUDIO) != 0) {
                BbeNativeBridge.studioShouldStopAudio()
                BbeAudioPlayer.stopAll()
            }
            if ((flags and BbeNativeBridge.FRAME_STATUS_HAS_AUDIO_CUES) != 0) {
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
            }
            BbeNativeBridge.takePendingApkInstallPath()?.let { apkPath ->
                if (apkPath.isNotBlank()) {
                    runOnUiThread { installExportedApk(apkPath) }
                }
            }
            BbeNativeBridge.takePendingKeyMirrorPath()?.let { keyPath ->
                if (keyPath.isNotBlank()) {
                    SigningKeyStore.mirrorEncryptedKeyToDocuments(this, keyPath)
                }
            }
            BbeNativeBridge.takePendingClipboardText()?.let { clipText ->
                if (clipText.isNotEmpty()) {
                    runOnUiThread {
                        val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                        cm?.setPrimaryClip(ClipData.newPlainText("BludosBittenEngine", clipText))
                    }
                }
            }
            if ((flags and BbeNativeBridge.FRAME_STATUS_IMPORT_REQUESTED) != 0) {
                if (BbeNativeBridge.studioPollImportRequest()) {
                    runOnUiThread {
                        launchFileImportPicker()
                    }
                }
            }
            if ((flags and BbeNativeBridge.FRAME_STATUS_PROJECT_IMPORT_REQUESTED) != 0) {
                if (BbeNativeBridge.studioPollProjectImportRequest()) {
                    runOnUiThread {
                        launchProjectFolderPicker()
                    }
                }
            }
            if ((flags and BbeNativeBridge.FRAME_STATUS_STORAGE_ACCESS_REQUESTED) != 0) {
                if (BbeNativeBridge.studioPollStorageAccessRequest()) {
                    runOnUiThread {
                        requestStorageAccess()
                    }
                }
            }
            val wantsCapture = (flags and BbeNativeBridge.FRAME_STATUS_WANTS_POINTER_CAPTURE) != 0
            if (wantsCapture != lastWantsPointerCapture) {
                lastWantsPointerCapture = wantsCapture
                runOnUiThread {
                    if (!isActivityResumed || isActivityDestroyed) return@runOnUiThread
                    pointerCaptureBridge?.setCaptureDesired(wantsCapture)
                }
            }
        }
        scheduleRenderFrameOnThread()
    }

    private var isStandaloneGame: Boolean = false
    private var pendingInstallApkPath: String? = null

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        try {
            val rootAssets = assets.list("") ?: emptyArray()
            if (rootAssets.contains("game.bbpak")) {
                isStandaloneGame = true
                val outPak = java.io.File(filesDir, "standalone_game.bbpak")
                assets.open("game.bbpak").use { input ->
                    outPak.outputStream().use { output -> input.copyTo(output) }
                }
                BbeNativeBridge.setStandaloneGamePakPath(outPak.absolutePath)
            }
        } catch (_: Throwable) {}
        if (!isStandaloneGame) {
            McpRelayClient.start()
        }
        CrashHandler.install(this)
        BbeNativeBridge.studioSetPendingCrashDir(CrashHandler.pendingCrashesDir(this).absolutePath)
        BbeNativeBridge.setSigningKeyVaultDir(SigningKeyStore.resolveVaultDir(this))
        if (!isStandaloneGame) {
            try {
                val selfApk = applicationInfo?.sourceDir
                if (!selfApk.isNullOrBlank()) {
                    BbeNativeBridge.setAndroidTemplateApkPath(selfApk)
                }
            } catch (_: Throwable) {}
        }
        val root = applyStorageRoot()
        if (!isStandaloneGame) {
            try {
                extractBundledExportTemplates(root)
            } catch (_: Throwable) {}
        }
        CrashHandler.updateContext(this, root.absolutePath, "")
        CrashHandler.checkPreviousUncleanExit(this, root.absolutePath)
        if (!isStandaloneGame) {
            requestAllFilesAccessIfNeeded()
        }
        handleApkInstallStatusIntent(intent)

        renderThread = HandlerThread("BbeRenderThread").apply { start() }
        renderHandler = Handler(renderThread.looper)

        surfaceView = StudioSurfaceView(
            context = this,
            onImeActionDone = { handleImeDone() },
            onImeBackDismiss = {
                if (imeWasVisible || lastWantsKeyboard) {
                    BbeNativeBridge.studioClearTextFocus()
                    lastWantsKeyboard = false
                    lastWantsMultiline = false
                    lastKbToggleMs = SystemClock.uptimeMillis()
                }
            },
            onPointerTouchEvent = { ev -> pointerCaptureBridge?.handleTouchEvent(ev) == true },
            onPointerCaptureChanged = { hasCapture ->
                pointerCaptureBridge?.onPointerCaptureChanged(hasCapture)
            }
        )
        val captureBridge = PointerCaptureBridge(
            targetView = surfaceView,
            callbacks = object : PointerCaptureBridge.Callbacks {
                override fun onMouseRelative(dx: Float, dy: Float, buttonState: Int) {
                    BbeNativeBridge.studioOnMouseRelative(dx, dy, buttonState)
                }

                override fun onMouseScroll(hscroll: Float, vscroll: Float, xPx: Float, yPx: Float) {
                    BbeNativeBridge.studioOnMouseScroll(hscroll, vscroll, xPx, yPx)
                }

                override fun onMouseHover(xPx: Float, yPx: Float, buttonState: Int) {
                    BbeNativeBridge.studioOnMouseHover(xPx, yPx, buttonState)
                }

                override fun onMouseButton(
                    xPx: Float,
                    yPx: Float,
                    button: Int,
                    pressed: Boolean,
                    buttonState: Int
                ) {
                    BbeNativeBridge.studioOnMouseButton(xPx, yPx, button, pressed, buttonState)
                }

                override fun onStylusEvent(
                    action: Int,
                    xPx: Float,
                    yPx: Float,
                    pressure: Float,
                    tilt: Float,
                    pointerId: Int
                ) {
                    BbeNativeBridge.studioOnStylusEvent(action, xPx, yPx, pressure, tilt, pointerId)
                }
            }
        )
        captureBridge.attach()
        pointerCaptureBridge = captureBridge
        surfaceView.holder.addCallback(this)
        surfaceView.setOnApplyWindowInsetsListener { view, insets ->
            val imeVisible = insets.isVisible(WindowInsets.Type.ime())
            val imeBottom = insets.getInsets(WindowInsets.Type.ime()).bottom.coerceAtLeast(0)
            if (imeBottom != lastImeBottomPx) {
                lastImeBottomPx = imeBottom
                BbeNativeBridge.studioSetImeInset(imeBottom)
            }
            if (imeWasVisible && !imeVisible) {
                BbeNativeBridge.studioClearTextFocus()
                lastWantsKeyboard = false
                lastWantsMultiline = false
                lastKbToggleMs = SystemClock.uptimeMillis()
            }
            imeWasVisible = imeVisible
            view.onApplyWindowInsets(insets)
        }
        applyDisplayCutoutSafeArea()
        val rootContainer = FrameLayout(this).apply {
            setBackgroundColor(Color.parseColor("#0A0B0F"))
            addView(
                surfaceView,
                FrameLayout.LayoutParams(
                    ViewGroup.LayoutParams.MATCH_PARENT,
                    ViewGroup.LayoutParams.MATCH_PARENT
                )
            )
        }
        val overlay: View = if (isStandaloneGame) {
            buildStandaloneSplashOverlay()
        } else {
            LayoutInflater.from(this).inflate(R.layout.startup_overlay, rootContainer, false).also { ov ->
                ov.findViewById<View>(R.id.startup_card)?.let { card ->
                    card.alpha = 0f
                    card.scaleX = 0.96f
                    card.scaleY = 0.96f
                    card.animate()
                        .alpha(1f)
                        .scaleX(1f)
                        .scaleY(1f)
                        .setDuration(220L)
                        .start()
                }
            }
        }
        startupOverlay = overlay
        startupOverlayShownAtMs = SystemClock.uptimeMillis()
        rootContainer.addView(overlay)
        setContentView(rootContainer)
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

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (::surfaceView.isInitialized &&
            event.action == KeyEvent.ACTION_DOWN &&
            event.keyCode == KeyEvent.KEYCODE_ESCAPE &&
            (pointerCaptureBridge?.isCaptured() == true || surfaceView.hasPointerCapture())
        ) {
            pointerCaptureBridge?.releaseCapture()
            lastWantsPointerCapture = false
        }
        if (::surfaceView.isInitialized &&
            (event.action == KeyEvent.ACTION_DOWN || event.action == KeyEvent.ACTION_UP) &&
            surfaceView.handleHardwareKeyEvent(event)
        ) {
            return true
        }
        return super.dispatchKeyEvent(event)
    }

    override fun dispatchGenericMotionEvent(ev: MotionEvent): Boolean {
        if (::surfaceView.isInitialized && pointerCaptureBridge != null) {
            surfaceView.getLocationInWindow(surfaceWindowLocation)
            val localEvent = MotionEvent.obtain(ev)
            try {
                localEvent.offsetLocation(
                    -surfaceWindowLocation[0].toFloat(),
                    -surfaceWindowLocation[1].toFloat()
                )
                if (pointerCaptureBridge?.handleGenericMotionEvent(localEvent) == true) {
                    return true
                }
            } finally {
                localEvent.recycle()
            }
        }
        return super.dispatchGenericMotionEvent(ev)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleApkInstallStatusIntent(intent)
    }

    override fun onResume() {
        super.onResume()
        isActivityResumed = true
        applyStorageRoot()
        enableImmersiveMode()
        val pendingApk = pendingInstallApkPath
        if (pendingApk != null) {
            val allowed = android.os.Build.VERSION.SDK_INT < android.os.Build.VERSION_CODES.O ||
                packageManager.canRequestPackageInstalls()
            if (allowed) {
                pendingInstallApkPath = null
                installExportedApk(pendingApk)
            }
        }
        renderHandler.post {
            renderResumed = true
            scheduleRenderFrameOnThread()
        }
    }

    override fun onTrimMemory(level: Int) {
        super.onTrimMemory(level)
        if (level >= TRIM_MEMORY_RUNNING_LOW) {
            renderHandler.post {
                BbeNativeBridge.studioOnTrimMemory(level)
            }
        }
    }

    override fun onLowMemory() {
        super.onLowMemory()
        renderHandler.post {
            BbeNativeBridge.studioOnTrimMemory(TRIM_MEMORY_COMPLETE)
        }
    }

    override fun onPause() {
        isActivityResumed = false
        runOnRenderThreadSync(250L) {
            renderResumed = false
            stopRenderFrameOnThread()
        }
        renderHandler.post {
            BbeNativeBridge.studioAutoSave()
        }
        pointerCaptureBridge?.releaseCapture()
        lastWantsPointerCapture = false
        toggleSoftKeyboard(false)
        lastWantsKeyboard = false
        lastWantsMultiline = false
        imeWasVisible = false
        if (lastImeBottomPx != 0) {
            lastImeBottomPx = 0
            BbeNativeBridge.studioSetImeInset(0)
        }
        lastKbToggleMs = SystemClock.uptimeMillis()
        BbeAudioPlayer.stopAll()
        super.onPause()
    }

    override fun onStop() {
        // Proactively release unused transient caches when backgrounded so Android LMK
        // is far less likely to reclaim the process while switched away.
        renderHandler.post {
            BbeNativeBridge.studioOnTrimMemory(TRIM_MEMORY_UI_HIDDEN)
        }
        super.onStop()
    }

    override fun onDestroy() {
        isActivityDestroyed = true
        pointerCaptureBridge?.detach()
        pointerCaptureBridge = null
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
        if (pointerCaptureBridge?.isCaptured() == true ||
            (::surfaceView.isInitialized && surfaceView.hasPointerCapture())
        ) {
            pointerCaptureBridge?.releaseCapture()
            lastWantsPointerCapture = false
        }
        if (imeWasVisible || lastWantsKeyboard) {
            BbeNativeBridge.studioClearTextFocus()
            lastWantsKeyboard = false
            lastWantsMultiline = false
            lastKbToggleMs = SystemClock.uptimeMillis()
            toggleSoftKeyboard(false)
            return
        }
        if (!BbeNativeBridge.studioOnBackPressed()) {
            finish()
        }
    }

    override fun onWindowFocusChanged(hasFocus: Boolean) {
        super.onWindowFocusChanged(hasFocus)
        pointerCaptureBridge?.onWindowFocusChanged(hasFocus)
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
        if (!BbeNativeBridge.studioWantsMultilineIme() && lastWantsKeyboard) {
            BbeNativeBridge.studioClearTextFocus()
            lastWantsKeyboard = false
            lastWantsMultiline = false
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
                imm.restartInput(surfaceView)
                imm.showSoftInput(surfaceView, InputMethodManager.SHOW_IMPLICIT)
            }
        } else {
            imm.hideSoftInputFromWindow(surfaceView.windowToken, 0)
        }
    }

    private fun restartSoftKeyboardInput() {
        val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager ?: return
        surfaceView.post {
            imm.restartInput(surfaceView)
        }
    }

    private fun applyStorageRoot(): File {
        if (isStandaloneGame) {
            val gameRoot = File(getExternalFilesDir(null) ?: filesDir, "GameData")
            gameRoot.mkdirs()
            BbeNativeBridge.studioSetStorageAccessGranted(true)
            BbeNativeBridge.studioSetStorageRoot(gameRoot.absolutePath)
            BbeNativeBridge.studioSetConfigDir(filesDir.absolutePath)
            CrashHandler.updateContext(this, gameRoot.absolutePath, "")
            return gameRoot
        }
        val hasAllFilesAccess = Environment.isExternalStorageManager()
        val preferred = if (hasAllFilesAccess) {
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
        BbeNativeBridge.studioSetStorageAccessGranted(hasAllFilesAccess)
        BbeNativeBridge.studioSetStorageRoot(root.absolutePath)
        BbeNativeBridge.studioSetConfigDir(filesDir.absolutePath)
        CrashHandler.updateContext(this, root.absolutePath, "")
        return root
    }

    private fun requestAllFilesAccessIfNeeded() {
        if (isStandaloneGame) {
            return
        }
        val prefs = getSharedPreferences("bbe_prefs", Context.MODE_PRIVATE)
        val alreadyRequested = prefs.getBoolean("requested_storage_once", false)
        if (!alreadyRequested && !Environment.isExternalStorageManager()) {
            prefs.edit().putBoolean("requested_storage_once", true).apply()
            requestStorageAccess()
        }
    }

    fun requestStorageAccess() {
        if (isActivityDestroyed || isFinishing) {
            return
        }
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

    @Suppress("DEPRECATION")
    private fun launchFileImportPicker() {
        if (isActivityDestroyed || isFinishing) {
            return
        }
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT).apply {
            addCategory(Intent.CATEGORY_OPENABLE)
            type = "*/*"
            putExtra(Intent.EXTRA_ALLOW_MULTIPLE, true)
        }
        runCatching {
            startActivityForResult(intent, REQUEST_CODE_IMPORT_FILE)
        }
    }

    @Suppress("DEPRECATION")
    override fun onActivityResult(requestCode: Int, resultCode: Int, data: Intent?) {
        super.onActivityResult(requestCode, resultCode, data)
        if (requestCode == REQUEST_CODE_IMPORT_FILE && resultCode == RESULT_OK && data != null) {
            val uris = mutableListOf<Uri>()
            val clip = data.clipData
            if (clip != null && clip.itemCount > 0) {
                for (i in 0 until clip.itemCount) {
                    clip.getItemAt(i)?.uri?.let { uris.add(it) }
                }
            } else {
                data.data?.let { uris.add(it) }
            }
            if (uris.isNotEmpty()) {
                importSelectedDocuments(uris)
            }
        } else if (requestCode == REQUEST_CODE_IMPORT_PROJECT_TREE && resultCode == RESULT_OK && data != null) {
            data.data?.let { treeUri ->
                importProjectTree(treeUri)
            }
        }
    }

    @Suppress("DEPRECATION")
    private fun launchProjectFolderPicker() {
        if (isActivityDestroyed || isFinishing) {
            return
        }
        val intent = Intent(Intent.ACTION_OPEN_DOCUMENT_TREE).apply {
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        runCatching {
            startActivityForResult(intent, REQUEST_CODE_IMPORT_PROJECT_TREE)
        }
    }

    private fun importProjectTree(treeUri: Uri) {
        ioExecutor.execute {
            val stagingDir = File(cacheDir, "bbe_project_import_${System.currentTimeMillis()}")
            try {
                stagingDir.mkdirs()
                val treeDocId = DocumentsContract.getTreeDocumentId(treeUri)
                val rootDocUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, treeDocId)
                val folderName = resolveTreeDisplayName(rootDocUri, treeDocId)
                val totalBytes = longArrayOf(0L)
                copyDocumentTreeRecursive(treeUri, treeDocId, stagingDir, 0, totalBytes)
                if (!isActivityDestroyed) {
                    renderHandler.post {
                        try {
                            if (!isActivityDestroyed) {
                                val err = BbeNativeBridge.studioImportProjectFromStaging(
                                    stagingDir.absolutePath,
                                    folderName
                                )
                                if (err.isNotEmpty()) {
                                    BbeNativeBridge.studioNotifyProjectImportError(err)
                                }
                            }
                        } finally {
                            stagingDir.deleteRecursively()
                        }
                    }
                } else {
                    stagingDir.deleteRecursively()
                }
            } catch (e: Exception) {
                stagingDir.deleteRecursively()
                val msg = e.message ?: "Failed to read selected folder"
                if (!isActivityDestroyed) {
                    renderHandler.post {
                        if (!isActivityDestroyed) {
                            BbeNativeBridge.studioNotifyProjectImportError(msg)
                        }
                    }
                }
            }
        }
    }

    private fun resolveTreeDisplayName(docUri: Uri, fallbackDocId: String): String {
        val queried = runCatching {
            contentResolver.query(
                docUri,
                arrayOf(DocumentsContract.Document.COLUMN_DISPLAY_NAME),
                null,
                null,
                null
            )?.use { c ->
                if (c.moveToFirst()) c.getString(0) else null
            }
        }.getOrNull()
        val raw = queried?.takeIf { it.isNotBlank() }
            ?: fallbackDocId.substringAfterLast('/').substringAfterLast(':')
        return raw.trim().ifEmpty { "ImportedProject" }
    }

    private fun copyDocumentTreeRecursive(
        treeUri: Uri,
        parentDocId: String,
        targetDir: File,
        depth: Int,
        totalBytes: LongArray
    ) {
        if (depth > 8 || isActivityDestroyed) {
            return
        }
        val childrenUri = DocumentsContract.buildChildDocumentsUriUsingTree(treeUri, parentDocId)
        val projection = arrayOf(
            DocumentsContract.Document.COLUMN_DOCUMENT_ID,
            DocumentsContract.Document.COLUMN_DISPLAY_NAME,
            DocumentsContract.Document.COLUMN_MIME_TYPE
        )
        contentResolver.query(childrenUri, projection, null, null, null)?.use { cursor ->
            while (cursor.moveToNext() && !isActivityDestroyed) {
                val childDocId = cursor.getString(0) ?: continue
                val rawName = cursor.getString(1) ?: continue
                val mime = cursor.getString(2) ?: ""
                val safeName = rawName.replace('/', '_').replace('\\', '_').trim()
                if (safeName.isEmpty() || safeName == "." || safeName == "..") {
                    continue
                }
                val dest = File(targetDir, safeName)
                if (mime == DocumentsContract.Document.MIME_TYPE_DIR) {
                    dest.mkdirs()
                    copyDocumentTreeRecursive(treeUri, childDocId, dest, depth + 1, totalBytes)
                } else {
                    val childUri = DocumentsContract.buildDocumentUriUsingTree(treeUri, childDocId)
                    contentResolver.openInputStream(childUri)?.use { input ->
                        dest.outputStream().use { output ->
                            val buf = ByteArray(16384)
                            while (true) {
                                val n = input.read(buf)
                                if (n <= 0) break
                                totalBytes[0] += n.toLong()
                                if (totalBytes[0] > MAX_PROJECT_IMPORT_BYTES) {
                                    throw IllegalStateException("Project folder exceeds 256 MB import limit")
                                }
                                output.write(buf, 0, n)
                            }
                        }
                    }
                }
            }
        }
    }

    private fun importSelectedDocuments(uris: List<Uri>) {
        ioExecutor.execute {
            val totalCount = uris.size
            for ((index, uri) in uris.withIndex()) {
                if (isActivityDestroyed) {
                    break
                }
                val displayName = resolveDisplayName(uri)
                val batchDetail = "${index + 1}/$totalCount"
                val expectedSize = resolveFileSize(uri)
                if (!isActivityDestroyed) {
                    BbeNativeBridge.studioReportImportProgress(
                        "Reading file",
                        displayName,
                        0.05f,
                        batchDetail
                    )
                }
                when (val result = readBoundedBytes(uri, MAX_IMPORT_BYTES, displayName, expectedSize, batchDetail)) {
                    is ImportReadResult.Success -> {
                        if (!isActivityDestroyed) {
                            BbeNativeBridge.studioReportImportProgress(
                                "Queued for import",
                                displayName,
                                0.48f,
                                batchDetail
                            )
                            renderHandler.post {
                                if (!isActivityDestroyed) {
                                    BbeNativeBridge.studioDeliverImportedFile(displayName, result.bytes)
                                }
                            }
                        }
                    }
                    is ImportReadResult.Error -> {
                        if (!isActivityDestroyed) {
                            renderHandler.post {
                                if (!isActivityDestroyed) {
                                    BbeNativeBridge.studioNotifyImportError(displayName, result.reason)
                                }
                            }
                        }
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

    private fun resolveFileSize(uri: Uri): Long? {
        return runCatching {
            contentResolver.query(
                uri,
                arrayOf(OpenableColumns.SIZE),
                null,
                null,
                null
            )?.use { cursor ->
                val sizeIdx = cursor.getColumnIndex(OpenableColumns.SIZE)
                if (sizeIdx >= 0 && cursor.moveToFirst() && !cursor.isNull(sizeIdx)) {
                    cursor.getLong(sizeIdx).takeIf { it > 0L }
                } else {
                    null
                }
            }
        }.getOrNull()
    }

    private fun formatByteSize(bytes: Long): String {
        return when {
            bytes >= 1024L * 1024L -> String.format(Locale.US, "%.1f MB", bytes / (1024.0 * 1024.0))
            bytes >= 1024L -> "${bytes / 1024L} KB"
            else -> "$bytes B"
        }
    }

    private fun formatReadDetail(readBytes: Int, expectedSize: Long?, batchDetail: String): String {
        val readText = formatByteSize(readBytes.toLong())
        val sizeText = if (expectedSize != null && expectedSize > 0L) {
            "$readText / ${formatByteSize(expectedSize)}"
        } else {
            readText
        }
        return "$batchDetail ($sizeText)"
    }

    private fun readBoundedBytes(
        uri: Uri,
        maxBytes: Int,
        displayName: String,
        expectedSize: Long?,
        batchDetail: String
    ): ImportReadResult {
        return try {
            val stream = contentResolver.openInputStream(uri)
                ?: return ImportReadResult.Error("Unable to open file stream")
            stream.use { input ->
                val out = ByteArrayOutputStream()
                val buffer = ByteArray(16 * 1024)
                var total = 0
                var lastReportedBytes = 0
                var lastReportedMs = SystemClock.uptimeMillis()
                while (total < maxBytes) {
                    if (isActivityDestroyed) {
                        return ImportReadResult.Error("Import cancelled")
                    }
                    val toRead = minOf(buffer.size, maxBytes - total)
                    val n = input.read(buffer, 0, toRead)
                    if (n <= 0) break
                    out.write(buffer, 0, n)
                    total += n
                    val nowMs = SystemClock.uptimeMillis()
                    if (total - lastReportedBytes >= IMPORT_PROGRESS_BYTES_STEP ||
                        nowMs - lastReportedMs >= IMPORT_PROGRESS_INTERVAL_MS
                    ) {
                        lastReportedBytes = total
                        lastReportedMs = nowMs
                        val ratio = if (expectedSize != null && expectedSize > 0L) {
                            (total.toFloat() / expectedSize.toFloat()).coerceIn(0f, 1f)
                        } else {
                            (total.toFloat() / (total.toFloat() + 1024f * 1024f)).coerceIn(0f, 0.95f)
                        }
                        val fraction = 0.05f + ratio * 0.40f
                        val detail = formatReadDetail(total, expectedSize, batchDetail)
                        if (!isActivityDestroyed) {
                            BbeNativeBridge.studioReportImportProgress(
                                "Reading file",
                                displayName,
                                fraction,
                                detail
                            )
                        }
                    }
                }
                if (total == maxBytes && input.read() != -1) {
                    ImportReadResult.Error("File exceeds ${maxBytes / (1024 * 1024)} MB import limit")
                } else {
                    ImportReadResult.Success(out.toByteArray())
                }
            }
        } catch (e: Exception) {
            ImportReadResult.Error(e.message ?: "Failed to read selected file")
        }
    }

    private fun applyDisplayCutoutSafeArea() {
        window.decorView.setBackgroundColor(Color.parseColor("#0A0B0F"))
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            window.attributes = window.attributes.apply {
                layoutInDisplayCutoutMode =
                    WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_NEVER
            }
        }
    }

    private fun buildStandaloneSplashOverlay(): View {
        val density = resources.displayMetrics.density
        val dp = { v: Float -> (v * density).toInt() }
        val interp = android.view.animation.DecelerateInterpolator(2.0f)

        val container = FrameLayout(this).apply {
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                ViewGroup.LayoutParams.MATCH_PARENT
            )
            setBackgroundColor(Color.parseColor("#07080C"))
            isClickable = true
            isFocusable = true
        }

        val stack = android.widget.LinearLayout(this).apply {
            orientation = android.widget.LinearLayout.VERTICAL
            gravity = android.view.Gravity.CENTER_HORIZONTAL
            layoutParams = FrameLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT,
                android.view.Gravity.CENTER
            )
        }

        val poweredBy = android.widget.TextView(this).apply {
            text = "POWERED BY"
            setTextColor(Color.parseColor("#8A93A6"))
            setTextSize(android.util.TypedValue.COMPLEX_UNIT_SP, 11f)
            letterSpacing = 0.28f
            typeface = android.graphics.Typeface.create("sans-serif-medium", android.graphics.Typeface.NORMAL)
            alpha = 0f
            translationY = 14f * density
        }

        val engineTitle = android.widget.TextView(this).apply {
            text = "BludosBittenEngine"
            setTextColor(Color.parseColor("#F4F6FA"))
            setTextSize(android.util.TypedValue.COMPLEX_UNIT_SP, 26f)
            letterSpacing = 0.03f
            typeface = android.graphics.Typeface.create("sans-serif-medium", android.graphics.Typeface.BOLD)
            alpha = 0f
            translationY = 22f * density
            layoutParams = android.widget.LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.WRAP_CONTENT,
                ViewGroup.LayoutParams.WRAP_CONTENT
            ).apply {
                topMargin = dp(6f)
            }
        }

        val accentBar = View(this).apply {
            setBackgroundColor(Color.parseColor("#E5E7EB"))
            alpha = 0f
            scaleX = 0f
            layoutParams = android.widget.LinearLayout.LayoutParams(dp(56f), dp(2f)).apply {
                topMargin = dp(14f)
            }
        }

        stack.addView(poweredBy)
        stack.addView(engineTitle)
        stack.addView(accentBar)
        container.addView(stack)

        poweredBy.animate()
            .alpha(1f)
            .translationY(0f)
            .setDuration(420L)
            .setInterpolator(interp)
            .start()
        engineTitle.animate()
            .alpha(1f)
            .translationY(0f)
            .setStartDelay(130L)
            .setDuration(520L)
            .setInterpolator(interp)
            .start()
        accentBar.animate()
            .alpha(0.75f)
            .scaleX(1f)
            .setStartDelay(250L)
            .setDuration(460L)
            .setInterpolator(interp)
            .start()

        return container
    }

    private fun dismissStartupOverlay() {
        val overlay = startupOverlay ?: return
        startupOverlay = null
        if (isActivityDestroyed) {
            overlay.visibility = View.GONE
            return
        }
        val runFadeOut = {
            if (isActivityDestroyed) {
                overlay.visibility = View.GONE
            } else {
                val fadeMs = if (isStandaloneGame) 360L else 200L
                overlay.animate()
                    .alpha(0f)
                    .scaleX(if (isStandaloneGame) 1.0f else 1.02f)
                    .scaleY(if (isStandaloneGame) 1.0f else 1.02f)
                    .setDuration(fadeMs)
                    .setInterpolator(android.view.animation.DecelerateInterpolator(1.6f))
                    .withEndAction {
                        overlay.visibility = View.GONE
                        (overlay.parent as? ViewGroup)?.removeView(overlay)
                    }
                    .start()
            }
        }
        if (isStandaloneGame) {
            val elapsed = SystemClock.uptimeMillis() - startupOverlayShownAtMs
            val minHoldMs = 950L
            if (elapsed < minHoldMs) {
                overlay.postDelayed(runFadeOut, minHoldMs - elapsed)
                return
            }
        }
        runFadeOut()
    }

    private fun enableImmersiveMode() {
        applyDisplayCutoutSafeArea()
        window.insetsController?.let { controller ->
            controller.hide(WindowInsets.Type.statusBars() or WindowInsets.Type.navigationBars())
            controller.systemBarsBehavior =
                WindowInsetsController.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        }
    }
    private fun installExportedApk(apkPath: String) {
        try {
            val apkFile = java.io.File(apkPath)
            if (!apkFile.isFile) {
                android.widget.Toast.makeText(this, "Exported APK not found: $apkPath", android.widget.Toast.LENGTH_LONG).show()
                return
            }
            if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.O &&
                !packageManager.canRequestPackageInstalls()
            ) {
                pendingInstallApkPath = apkPath
                val settingsIntent = android.content.Intent(
                    android.provider.Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                    android.net.Uri.parse("package:$packageName")
                )
                startActivity(settingsIntent)
                android.widget.Toast.makeText(
                    this,
                    "Allow installing apps from BludosBittenEngine — installation will start automatically when you return.",
                    android.widget.Toast.LENGTH_LONG
                ).show()
                return
            }
            val installer = packageManager.packageInstaller
            val params = android.content.pm.PackageInstaller.SessionParams(
                android.content.pm.PackageInstaller.SessionParams.MODE_FULL_INSTALL
            )
            params.setSize(apkFile.length())
            val sessionId = installer.createSession(params)
            installer.openSession(sessionId).use { session ->
                apkFile.inputStream().use { input ->
                    session.openWrite("bbe_game.apk", 0, apkFile.length()).use { output ->
                        input.copyTo(output)
                        session.fsync(output)
                    }
                }
                val callbackIntent = android.content.Intent(this, MainActivity::class.java).apply {
                    action = ACTION_APK_INSTALL_STATUS
                    addFlags(android.content.Intent.FLAG_ACTIVITY_SINGLE_TOP)
                }
                val flags = if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.S) {
                    android.app.PendingIntent.FLAG_UPDATE_CURRENT or android.app.PendingIntent.FLAG_MUTABLE
                } else {
                    android.app.PendingIntent.FLAG_UPDATE_CURRENT
                }
                val pending = android.app.PendingIntent.getActivity(this, sessionId, callbackIntent, flags)
                session.commit(pending.intentSender)
            }
        } catch (t: Throwable) {
            android.widget.Toast.makeText(
                this,
                "APK install failed: ${t.message ?: t.javaClass.simpleName}",
                android.widget.Toast.LENGTH_LONG
            ).show()
        }
    }

    @Suppress("DEPRECATION")
    private fun handleApkInstallStatusIntent(intent: Intent?) {
        if (intent?.action != ACTION_APK_INSTALL_STATUS) {
            return
        }
        val status = intent.getIntExtra(
            android.content.pm.PackageInstaller.EXTRA_STATUS,
            android.content.pm.PackageInstaller.STATUS_FAILURE
        )
        when (status) {
            android.content.pm.PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val confirmIntent = if (android.os.Build.VERSION.SDK_INT >= android.os.Build.VERSION_CODES.TIRAMISU) {
                    intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                } else {
                    intent.getParcelableExtra(Intent.EXTRA_INTENT)
                }
                if (confirmIntent != null) {
                    runCatching { startActivity(confirmIntent) }.onFailure { err ->
                        android.widget.Toast.makeText(
                            this,
                            "Could not launch APK installer: ${err.message ?: err.javaClass.simpleName}",
                            android.widget.Toast.LENGTH_LONG
                        ).show()
                    }
                }
            }
            android.content.pm.PackageInstaller.STATUS_SUCCESS -> {
                android.widget.Toast.makeText(
                    this,
                    "APK installed successfully!",
                    android.widget.Toast.LENGTH_SHORT
                ).show()
            }
            else -> {
                val msg = intent.getStringExtra(android.content.pm.PackageInstaller.EXTRA_STATUS_MESSAGE)
                    ?: "status=$status"
                android.widget.Toast.makeText(
                    this,
                    "APK install failed: $msg",
                    android.widget.Toast.LENGTH_LONG
                ).show()
            }
        }
    }

    private fun extractBundledExportTemplates(storageRoot: File) {
        val names = try {
            assets.list("templates") ?: emptyArray()
        } catch (_: Throwable) {
            emptyArray()
        }
        if (names.isEmpty()) {
            return
        }
        val destDir = File(storageRoot, "templates")
        destDir.mkdirs()
        val appStamp = try {
            val pi = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                packageManager.getPackageInfo(packageName, android.content.pm.PackageManager.PackageInfoFlags.of(0))
            } else {
                @Suppress("DEPRECATION")
                packageManager.getPackageInfo(packageName, 0)
            }
            val apkLen = try { File(applicationInfo.sourceDir).length() } catch (_: Throwable) { 0L }
            "${pi.lastUpdateTime}:$apkLen:${names.sorted().joinToString(",")}"
        } catch (_: Throwable) {
            ""
        }
        val stampFile = File(destDir, ".bbe_template_stamp")
        val existingStamp = try {
            if (stampFile.isFile) stampFile.readText().trim() else ""
        } catch (_: Throwable) {
            ""
        }
        val needsRefresh = appStamp.isEmpty() || existingStamp != appStamp
        for (name in names) {
            val outFile = File(destDir, name)
            if (!needsRefresh && outFile.isFile && outFile.length() > 0L) {
                continue
            }
            val tmpFile = File(destDir, "$name.tmp")
            assets.open("templates/$name").use { input ->
                tmpFile.outputStream().use { output -> input.copyTo(output) }
            }
            if (outFile.exists()) {
                outFile.delete()
            }
            if (!tmpFile.renameTo(outFile)) {
                tmpFile.copyTo(outFile, overwrite = true)
                tmpFile.delete()
            }
        }
        if (appStamp.isNotEmpty()) {
            try {
                stampFile.writeText(appStamp)
            } catch (_: Throwable) {
            }
        }
        val player = File(destDir, "bbe-android-template.apk")
        if (player.isFile) {
            BbeNativeBridge.setAndroidTemplateApkPath(player.absolutePath)
        }
    }

}
