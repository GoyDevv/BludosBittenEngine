package com.bludosdev.bbe

import android.os.Build
import android.view.InputDevice
import android.view.MotionEvent
import android.view.View

internal class PointerCaptureBridge(
    private val targetView: View,
    private val callbacks: Callbacks
) {
    interface Callbacks {
        fun onMouseRelative(dx: Float, dy: Float, buttonState: Int)
        fun onMouseScroll(hscroll: Float, vscroll: Float, xPx: Float, yPx: Float)
        fun onMouseHover(xPx: Float, yPx: Float, buttonState: Int)
        fun onMouseButton(xPx: Float, yPx: Float, button: Int, pressed: Boolean, buttonState: Int)
        fun onStylusEvent(action: Int, xPx: Float, yPx: Float, pressure: Float, tilt: Float, pointerId: Int)
    }

    private var captureDesired: Boolean = false
    private var hasWindowFocus: Boolean = false
    private var lastButtonState: Int = 0
    private var attached: Boolean = false

    fun attach() {
        targetView.isFocusable = true
        targetView.isFocusableInTouchMode = true
        if (attached) {
            return
        }
        attached = true
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            targetView.setOnCapturedPointerListener { _, event ->
                handleCapturedPointerEvent(event)
            }
        }
    }

    fun detach() {
        releaseCapture()
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            targetView.setOnCapturedPointerListener(null)
        }
        attached = false
    }

    fun setCaptureDesired(desired: Boolean) {
        captureDesired = desired
        updateCaptureState()
    }

    fun onWindowFocusChanged(hasFocus: Boolean) {
        hasWindowFocus = hasFocus
        updateCaptureState()
    }

    fun releaseCapture() {
        captureDesired = false
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && targetView.hasPointerCapture()) {
            targetView.releasePointerCapture()
        }
        releaseHeldButtons(Float.NaN, Float.NaN)
    }

    fun onPointerCaptureChanged(hasCapture: Boolean) {
        if (!hasCapture) {
            releaseHeldButtons(Float.NaN, Float.NaN)
        }
    }

    fun isCaptured(): Boolean {
        return Build.VERSION.SDK_INT >= Build.VERSION_CODES.O && targetView.hasPointerCapture()
    }

    fun handleGenericMotionEvent(event: MotionEvent): Boolean {
        if (isStylusEvent(event)) {
            return when (event.actionMasked) {
                MotionEvent.ACTION_HOVER_MOVE,
                MotionEvent.ACTION_HOVER_ENTER,
                MotionEvent.ACTION_HOVER_EXIT -> {
                    dispatchStylus(event)
                    true
                }
                MotionEvent.ACTION_BUTTON_PRESS -> {
                    val button = event.actionButton
                    if (button == MotionEvent.BUTTON_STYLUS_PRIMARY ||
                        button == MotionEvent.BUTTON_STYLUS_SECONDARY
                    ) {
                        callbacks.onMouseButton(
                            event.x,
                            event.y,
                            button,
                            true,
                            event.buttonState or button
                        )
                        true
                    } else {
                        false
                    }
                }
                MotionEvent.ACTION_BUTTON_RELEASE -> {
                    val button = event.actionButton
                    if (button == MotionEvent.BUTTON_STYLUS_PRIMARY ||
                        button == MotionEvent.BUTTON_STYLUS_SECONDARY
                    ) {
                        callbacks.onMouseButton(
                            event.x,
                            event.y,
                            button,
                            false,
                            event.buttonState and button.inv()
                        )
                        true
                    } else {
                        false
                    }
                }
                else -> false
            }
        }
        if (!isPointerDeviceEvent(event)) {
            return false
        }
        return when (event.actionMasked) {
            MotionEvent.ACTION_HOVER_MOVE,
            MotionEvent.ACTION_HOVER_ENTER -> {
                if (captureDesired && hasWindowFocus) {
                    updateCaptureState()
                }
                syncButtonTransitions(event.x, event.y, event.buttonState)
                callbacks.onMouseHover(event.x, event.y, event.buttonState)
                true
            }
            MotionEvent.ACTION_SCROLL -> {
                syncButtonTransitions(event.x, event.y, event.buttonState)
                callbacks.onMouseScroll(
                    event.getAxisValue(MotionEvent.AXIS_HSCROLL),
                    event.getAxisValue(MotionEvent.AXIS_VSCROLL),
                    event.x,
                    event.y
                )
                true
            }
            MotionEvent.ACTION_BUTTON_PRESS -> {
                handleButtonPress(event)
                true
            }
            MotionEvent.ACTION_BUTTON_RELEASE -> {
                handleButtonRelease(event)
                true
            }
            else -> false
        }
    }

    fun handleTouchEvent(event: MotionEvent): Boolean {
        if (event.pointerCount <= 0) {
            return false
        }
        val toolType = event.getToolType(0)
        if (toolType == MotionEvent.TOOL_TYPE_STYLUS || toolType == MotionEvent.TOOL_TYPE_ERASER) {
            dispatchStylus(event)
            return true
        }
        if (event.isFromSource(InputDevice.SOURCE_MOUSE) && toolType == MotionEvent.TOOL_TYPE_MOUSE) {
            when (event.actionMasked) {
                MotionEvent.ACTION_DOWN -> {
                    if (captureDesired && hasWindowFocus) {
                        updateCaptureState()
                    }
                    handleButtonPress(event)
                    callbacks.onMouseHover(event.x, event.y, event.buttonState)
                }
                MotionEvent.ACTION_MOVE -> {
                    syncButtonTransitions(event.x, event.y, event.buttonState)
                    callbacks.onMouseHover(event.x, event.y, event.buttonState)
                }
                MotionEvent.ACTION_UP -> {
                    handleButtonRelease(event)
                    callbacks.onMouseHover(event.x, event.y, event.buttonState)
                }
                MotionEvent.ACTION_CANCEL -> {
                    releaseHeldButtons(event.x, event.y)
                }
                MotionEvent.ACTION_BUTTON_PRESS -> {
                    handleButtonPress(event)
                }
                MotionEvent.ACTION_BUTTON_RELEASE -> {
                    handleButtonRelease(event)
                }
                MotionEvent.ACTION_SCROLL -> {
                    syncButtonTransitions(event.x, event.y, event.buttonState)
                    callbacks.onMouseScroll(
                        event.getAxisValue(MotionEvent.AXIS_HSCROLL),
                        event.getAxisValue(MotionEvent.AXIS_VSCROLL),
                        event.x,
                        event.y
                    )
                }
                else -> {
                    syncButtonTransitions(event.x, event.y, event.buttonState)
                }
            }
            return true
        }
        return false
    }

    private fun handleCapturedPointerEvent(event: MotionEvent): Boolean {
        return when (event.actionMasked) {
            MotionEvent.ACTION_MOVE,
            MotionEvent.ACTION_HOVER_MOVE -> {
                syncButtonTransitions(Float.NaN, Float.NaN, event.buttonState)
                var dx = event.x
                var dy = event.y
                for (i in 0 until event.historySize) {
                    dx += event.getHistoricalX(i)
                    dy += event.getHistoricalY(i)
                }
                callbacks.onMouseRelative(dx, dy, event.buttonState)
                true
            }
            MotionEvent.ACTION_SCROLL -> {
                syncButtonTransitions(Float.NaN, Float.NaN, event.buttonState)
                callbacks.onMouseScroll(
                    event.getAxisValue(MotionEvent.AXIS_HSCROLL),
                    event.getAxisValue(MotionEvent.AXIS_VSCROLL),
                    Float.NaN,
                    Float.NaN
                )
                true
            }
            MotionEvent.ACTION_BUTTON_PRESS,
            MotionEvent.ACTION_DOWN -> {
                handleButtonPress(event, Float.NaN, Float.NaN)
                true
            }
            MotionEvent.ACTION_BUTTON_RELEASE,
            MotionEvent.ACTION_UP -> {
                handleButtonRelease(event, Float.NaN, Float.NaN)
                true
            }
            MotionEvent.ACTION_CANCEL -> {
                releaseHeldButtons(Float.NaN, Float.NaN)
                true
            }
            else -> {
                syncButtonTransitions(Float.NaN, Float.NaN, event.buttonState)
                true
            }
        }
    }

    private fun updateCaptureState() {
        if (Build.VERSION.SDK_INT < Build.VERSION_CODES.O) {
            return
        }
        if (captureDesired && hasWindowFocus) {
            if (!targetView.hasPointerCapture()) {
                targetView.isFocusable = true
                targetView.isFocusableInTouchMode = true
                if (!targetView.hasFocus()) {
                    targetView.requestFocus()
                }
                targetView.requestPointerCapture()
            }
        } else {
            val hadCapture = targetView.hasPointerCapture()
            if (hadCapture) {
                targetView.releasePointerCapture()
            }
            if (hadCapture || !hasWindowFocus) {
                releaseHeldButtons(Float.NaN, Float.NaN)
            }
        }
    }

    private fun handleButtonPress(event: MotionEvent, xPx: Float = event.x, yPx: Float = event.y) {
        val button = resolveButton(event, pressed = true)
        val newState = event.buttonState or button
        if (button != 0 && (lastButtonState and button) == 0) {
            lastButtonState = lastButtonState or button
            callbacks.onMouseButton(xPx, yPx, button, true, newState)
        }
        syncButtonTransitions(xPx, yPx, newState)
    }

    private fun handleButtonRelease(event: MotionEvent, xPx: Float = event.x, yPx: Float = event.y) {
        val button = resolveButton(event, pressed = false)
        val newState = event.buttonState and button.inv()
        if (button != 0 && (lastButtonState and button) != 0) {
            lastButtonState = lastButtonState and button.inv()
            callbacks.onMouseButton(xPx, yPx, button, false, newState)
        }
        syncButtonTransitions(xPx, yPx, newState)
    }

    private fun syncButtonTransitions(xPx: Float, yPx: Float, currentButtonState: Int) {
        val changed = lastButtonState xor currentButtonState
        if (changed == 0) {
            return
        }
        lastButtonState = currentButtonState
        for (button in TRACKED_BUTTONS) {
            if ((changed and button) != 0) {
                val pressed = (currentButtonState and button) != 0
                callbacks.onMouseButton(xPx, yPx, button, pressed, currentButtonState)
            }
        }
    }

    private fun releaseHeldButtons(xPx: Float, yPx: Float) {
        if (lastButtonState == 0) {
            return
        }
        val held = lastButtonState
        lastButtonState = 0
        for (button in TRACKED_BUTTONS) {
            if ((held and button) != 0) {
                callbacks.onMouseButton(xPx, yPx, button, false, 0)
            }
        }
    }

    private fun resolveButton(event: MotionEvent, pressed: Boolean): Int {
        val actionButton = event.actionButton
        if (actionButton != 0) {
            return actionButton
        }
        val delta = if (pressed) {
            event.buttonState and lastButtonState.inv()
        } else {
            lastButtonState and event.buttonState.inv()
        }
        val fromDelta = firstTrackedButton(delta)
        if (fromDelta != 0) {
            return fromDelta
        }
        val fromState = firstTrackedButton(event.buttonState)
        if (fromState != 0) {
            return fromState
        }
        return if (pressed) MotionEvent.BUTTON_PRIMARY else firstTrackedButton(lastButtonState)
    }

    private fun firstTrackedButton(mask: Int): Int {
        for (button in TRACKED_BUTTONS) {
            if ((mask and button) != 0) {
                return button
            }
        }
        return 0
    }

    private fun isStylusEvent(event: MotionEvent): Boolean {
        if (event.pointerCount <= 0) {
            return false
        }
        val toolType = event.getToolType(0)
        return toolType == MotionEvent.TOOL_TYPE_STYLUS || toolType == MotionEvent.TOOL_TYPE_ERASER
    }

    private fun isPointerDeviceEvent(event: MotionEvent): Boolean {
        if (event.isFromSource(InputDevice.SOURCE_MOUSE)) {
            return true
        }
        if (event.pointerCount > 0 && event.getToolType(0) == MotionEvent.TOOL_TYPE_MOUSE) {
            return true
        }
        return (event.source and InputDevice.SOURCE_CLASS_POINTER) == InputDevice.SOURCE_CLASS_POINTER &&
            !event.isFromSource(InputDevice.SOURCE_TOUCHSCREEN)
    }

    private fun dispatchStylus(event: MotionEvent) {
        callbacks.onStylusEvent(
            event.actionMasked,
            event.x,
            event.y,
            event.pressure,
            event.getAxisValue(MotionEvent.AXIS_TILT),
            event.getPointerId(0)
        )
    }

    companion object {
        private val TRACKED_BUTTONS = intArrayOf(
            MotionEvent.BUTTON_PRIMARY,
            MotionEvent.BUTTON_SECONDARY,
            MotionEvent.BUTTON_TERTIARY,
            MotionEvent.BUTTON_BACK,
            MotionEvent.BUTTON_FORWARD
        )
    }
}
