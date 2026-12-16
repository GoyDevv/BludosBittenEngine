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
import java.util.Locale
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
    external fun studioOnKeyWithMeta(keyCode: Int, isDown: Boolean, metaState: Int)
    external fun studioRenderFrame(): Boolean
    external fun drainPlaytestAudioCues(): FloatArray
    external fun studioIsPlaytestRunning(): Boolean
    external fun studioShouldStopAudio(): Boolean
    external fun studioAutoSave()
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
}

private sealed class ImportReadResult {
    class Success(val bytes: ByteArray) : ImportReadResult()
    class Error(val reason: String) : ImportReadResult()
}

private class StudioSurfaceView(
    context: Context,
    private val onImeActionDone: () -> Unit = {}
) : SurfaceView(context) {
    private var multiTouchActive = false
    private var dualThumbActive = false
    private var primaryStartedInThumbstick = false
    private var hasLastCentroid = false
    private var lastCx = 0f
    private var lastCy = 0f
    private var primaryPointerId = MotionEvent.INVALID_POINTER_ID
    private var primaryDownX = 0f
    private var primaryDownY = 0f
    private var pinchId0 = MotionEvent.INVALID_POINTER_ID
    private var pinchId1 = MotionEvent.INVALID_POINTER_ID
    private var composingLength = 0

    private val scaleDetector = ScaleGestureDetector(
        context,
        object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
            override fun onScale(detector: ScaleGestureDetector): Boolean {
                if (!multiTouchActive || dualThumbActive) {
                    return false
                }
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

    private fun isInThumbstickRegion(x: Float, y: Float): Boolean {
        val w = width.toFloat()
        val h = height.toFloat()
        if (w <= 0f || h <= 0f) {
            return false
        }
        return x >= 0f && x <= w * 0.36f && y >= h * 0.58f && y <= h
    }

    private fun resetGestureState() {
        multiTouchActive = false
        dualThumbActive = false
        primaryStartedInThumbstick = false
        hasLastCentroid = false
        primaryPointerId = MotionEvent.INVALID_POINTER_ID
        primaryDownX = 0f
        primaryDownY = 0f
        pinchId0 = MotionEvent.INVALID_POINTER_ID
        pinchId1 = MotionEvent.INVALID_POINTER_ID
    }

    override fun onTouchEvent(event: MotionEvent): Boolean {
        val masked = event.actionMasked
        if (masked == MotionEvent.ACTION_DOWN) {
            composingLength = 0
        }
        val playtestActive = BbeNativeBridge.studioIsPlaytestRunning()
        if (playtestActive) {
            multiTouchActive = false
            dualThumbActive = false
            primaryStartedInThumbstick = false
            hasLastCentroid = false
            pinchId0 = MotionEvent.INVALID_POINTER_ID
            pinchId1 = MotionEvent.INVALID_POINTER_ID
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
            if (dualThumbActive) {
                for (i in 0 until event.pointerCount) {
                    BbeNativeBridge.studioOnMultiTouch(
                        event.getPointerId(i),
                        3,
                        event.getX(i),
                        event.getY(i)
                    )
                }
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
            resetGestureState()
            return true
        }

        if (masked == MotionEvent.ACTION_DOWN) {
            resetGestureState()
            val idx = event.actionIndex
            val pid = event.getPointerId(idx)
            val px = event.getX(idx)
            val py = event.getY(idx)
            primaryPointerId = pid
            primaryStartedInThumbstick = isInThumbstickRegion(px, py)
            primaryDownX = px
            primaryDownY = py
            scaleDetector.onTouchEvent(event)
            BbeNativeBridge.studioOnPointerEvent(0, px, py, pid)
            return true
        }

        if (dualThumbActive) {
            when (masked) {
                MotionEvent.ACTION_POINTER_DOWN -> {
                    val idx = event.actionIndex
                    BbeNativeBridge.studioOnMultiTouch(
                        event.getPointerId(idx),
                        0,
                        event.getX(idx),
                        event.getY(idx)
                    )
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
                MotionEvent.ACTION_POINTER_UP -> {
                    val upIdx = event.actionIndex
                    val upPid = event.getPointerId(upIdx)
                    val upX = event.getX(upIdx)
                    val upY = event.getY(upIdx)
                    BbeNativeBridge.studioOnMultiTouch(upPid, 1, upX, upY)
                    val liftedPrimary = upPid == primaryPointerId
                    if (liftedPrimary) {
                        primaryPointerId = MotionEvent.INVALID_POINTER_ID
                        primaryStartedInThumbstick = false
                        BbeNativeBridge.studioOnPointerEvent(1, upX, upY, upPid)
                    }
                    if (event.pointerCount <= 2) {
                        dualThumbActive = false
                        if (event.pointerCount == 2) {
                            val remIdx = if (upIdx == 0) 1 else 0
                            val remPid = event.getPointerId(remIdx)
                            val remX = event.getX(remIdx)
                            val remY = event.getY(remIdx)
                            BbeNativeBridge.studioOnMultiTouch(remPid, 1, remX, remY)
                            if (liftedPrimary) {
                                primaryPointerId = remPid
                                primaryStartedInThumbstick = isInThumbstickRegion(remX, remY)
                                primaryDownX = remX
                                primaryDownY = remY
                                BbeNativeBridge.studioOnPointerEvent(4, remX, remY, remPid)
                            }
                        }
                    }
                }
                MotionEvent.ACTION_UP -> {
                    val idx = event.actionIndex
                    val pid = event.getPointerId(idx)
                    val px = event.getX(idx)
                    val py = event.getY(idx)
                    BbeNativeBridge.studioOnMultiTouch(pid, 1, px, py)
                    if (pid == primaryPointerId) {
                        BbeNativeBridge.studioOnPointerEvent(1, px, py, pid)
                    }
                    resetGestureState()
                }
            }
            return true
        }

        if (!multiTouchActive && masked == MotionEvent.ACTION_POINTER_DOWN && event.pointerCount >= 2) {
            val newIdx = event.actionIndex
            val newPid = event.getPointerId(newIdx)
            val newX = event.getX(newIdx)
            val newY = event.getY(newIdx)
            if (primaryStartedInThumbstick && !isInThumbstickRegion(newX, newY)) {
                dualThumbActive = true
                if (primaryPointerId != MotionEvent.INVALID_POINTER_ID) {
                    val primIdx = event.findPointerIndex(primaryPointerId)
                    if (primIdx >= 0) {
                        BbeNativeBridge.studioOnMultiTouch(
                            primaryPointerId,
                            0,
                            primaryDownX,
                            primaryDownY
                        )
                        BbeNativeBridge.studioOnMultiTouch(
                            primaryPointerId,
                            2,
                            event.getX(primIdx),
                            event.getY(primIdx)
                        )
                    }
                }
                BbeNativeBridge.studioOnMultiTouch(newPid, 0, newX, newY)
                return true
            }
            multiTouchActive = true
            hasLastCentroid = false
            pinchId0 = event.getPointerId(0)
            pinchId1 = event.getPointerId(1)
            val cancelPid = if (primaryPointerId != MotionEvent.INVALID_POINTER_ID) {
                primaryPointerId
            } else {
                event.getPointerId(0)
            }
            val cancelIdx = event.findPointerIndex(cancelPid).let { if (it >= 0) it else 0 }
            primaryPointerId = MotionEvent.INVALID_POINTER_ID
            primaryStartedInThumbstick = false
            BbeNativeBridge.studioOnPointerEvent(
                3,
                event.getX(cancelIdx),
                event.getY(cancelIdx),
                cancelPid
            )
            scaleDetector.onTouchEvent(event)
            return true
        }

        if (multiTouchActive) {
            when (masked) {
                MotionEvent.ACTION_POINTER_DOWN -> {
                    hasLastCentroid = false
                    if (event.findPointerIndex(pinchId0) < 0 || event.findPointerIndex(pinchId1) < 0) {
                        if (event.pointerCount >= 2) {
                            pinchId0 = event.getPointerId(0)
                            pinchId1 = event.getPointerId(1)
                        }
                    }
                    scaleDetector.onTouchEvent(event)
                }
                MotionEvent.ACTION_POINTER_UP -> {
                    val upIdx = event.actionIndex
                    val upPid = event.getPointerId(upIdx)
                    val remainingCount = event.pointerCount - 1
                    hasLastCentroid = false
                    if (remainingCount >= 2) {
                        if (upPid == pinchId0 || upPid == pinchId1) {
                            var firstId = MotionEvent.INVALID_POINTER_ID
                            var secondId = MotionEvent.INVALID_POINTER_ID
                            for (i in 0 until event.pointerCount) {
                                if (i == upIdx) continue
                                val pid = event.getPointerId(i)
                                if (firstId == MotionEvent.INVALID_POINTER_ID) {
                                    firstId = pid
                                } else if (secondId == MotionEvent.INVALID_POINTER_ID) {
                                    secondId = pid
                                    break
                                }
                            }
                            pinchId0 = firstId
                            pinchId1 = secondId
                        }
                    } else {
                        multiTouchActive = false
                        pinchId0 = MotionEvent.INVALID_POINTER_ID
                        pinchId1 = MotionEvent.INVALID_POINTER_ID
                        if (remainingCount == 1 && event.pointerCount == 2) {
                            val remIdx = if (upIdx == 0) 1 else 0
                            val remPid = event.getPointerId(remIdx)
                            val remX = event.getX(remIdx)
                            val remY = event.getY(remIdx)
                            primaryPointerId = remPid
                            primaryStartedInThumbstick = isInThumbstickRegion(remX, remY)
                            primaryDownX = remX
                            primaryDownY = remY
                            BbeNativeBridge.studioOnPointerEvent(4, remX, remY, remPid)
                        } else {
                            primaryPointerId = MotionEvent.INVALID_POINTER_ID
                            primaryStartedInThumbstick = false
                        }
                    }
                }
                MotionEvent.ACTION_MOVE -> {
                    if (event.pointerCount >= 2) {
                        scaleDetector.onTouchEvent(event)
                        val idx0 = event.findPointerIndex(pinchId0)
                        val idx1 = event.findPointerIndex(pinchId1)
                        if (idx0 >= 0 && idx1 >= 0) {
                            val cx = (event.getX(idx0) + event.getX(idx1)) * 0.5f
                            val cy = (event.getY(idx0) + event.getY(idx1)) * 0.5f
                            if (hasLastCentroid) {
                                val dx = cx - lastCx
                                val dy = cy - lastCy
                                if (dx != 0f || dy != 0f) {
                                    BbeNativeBridge.studioOnPinchZoom(1.0f, dx, dy, cx, cy)
                                }
                            }
                            lastCx = cx
                            lastCy = cy
                            hasLastCentroid = true
                        } else {
                            pinchId0 = event.getPointerId(0)
                            pinchId1 = event.getPointerId(1)
                            hasLastCentroid = false
                        }
                    }
                }
                MotionEvent.ACTION_UP -> {
                    resetGestureState()
                }
            }
            return true
        }

        when (masked) {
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
                resetGestureState()
                if (idx >= 0) {
                    BbeNativeBridge.studioOnPointerEvent(1, event.getX(idx), event.getY(idx), pid)
                }
            }
            MotionEvent.ACTION_POINTER_UP -> {
                val idx = event.actionIndex
                val pid = event.getPointerId(idx)
                if (pid == primaryPointerId) {
                    primaryPointerId = MotionEvent.INVALID_POINTER_ID
                    primaryStartedInThumbstick = false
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
        private const val MAX_IMPORT_BYTES = 64 * 1024 * 1024
        private const val IMPORT_PROGRESS_BYTES_STEP = 256 * 1024
        private const val IMPORT_PROGRESS_INTERVAL_MS = 60L
    }

    private lateinit var surfaceView: StudioSurfaceView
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
    private val ioExecutor = Executors.newSingleThreadExecutor { runnable ->
        Thread(runnable, "BbeImportIoThread").apply { isDaemon = true }
    }

    private val renderFrameCallback = Choreographer.FrameCallback {
        renderFrameScheduled = false
        if (!renderResumed || !renderSurfaceReady) {
            return@FrameCallback
        }
        val wantsKb = BbeNativeBridge.studioRenderFrame()
        val wantsMultiline = if (wantsKb) BbeNativeBridge.studioWantsMultilineIme() else false
        val nowMs = SystemClock.uptimeMillis()
        if (wantsKb != lastWantsKeyboard && nowMs - lastKbToggleMs >= 180L) {
            lastWantsKeyboard = wantsKb
            lastWantsMultiline = wantsMultiline
            lastKbToggleMs = nowMs
            runOnUiThread {
                toggleSoftKeyboard(wantsKb)
            }
        } else if (wantsKb && wantsMultiline != lastWantsMultiline) {
            lastWantsMultiline = wantsMultiline
            runOnUiThread {
                restartSoftKeyboardInput()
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
        if (BbeNativeBridge.studioPollStorageAccessRequest()) {
            runOnUiThread {
                requestStorageAccess()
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
            val imeBottom = insets.getInsets(WindowInsets.Type.ime()).bottom.coerceAtLeast(0)
            if (imeBottom != lastImeBottomPx) {
                lastImeBottomPx = imeBottom
                BbeNativeBridge.studioSetImeInset(imeBottom)
            }
            if (imeWasVisible && !imeVisible) {
                lastWantsKeyboard = false
                lastWantsMultiline = false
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

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (::surfaceView.isInitialized &&
            (event.action == KeyEvent.ACTION_DOWN || event.action == KeyEvent.ACTION_UP) &&
            surfaceView.handleHardwareKeyEvent(event)
        ) {
            return true
        }
        return super.dispatchKeyEvent(event)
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
        if (!BbeNativeBridge.studioWantsMultilineIme() && lastWantsKeyboard) {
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

    private fun applyStorageRoot() {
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
    }

    private fun requestAllFilesAccessIfNeeded() {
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
