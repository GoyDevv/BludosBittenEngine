package com.bludosdev.bbe

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioManager
import android.os.Build

object BbeAudioPlayer {
    private const val DUCK_VOLUME_SCALE = 0.25f

    private val lock = Any()

    @Volatile
    private var audioManager: AudioManager? = null

    @Volatile
    private var hasAudioFocus = false

    @Volatile
    private var ducked = false

    @Volatile
    private var paused = false

    @Volatile
    private var nativeReady = false

    private val audioAttributes: AudioAttributes = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_GAME)
        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
        .build()

    private val audioFocusChangeListener = AudioManager.OnAudioFocusChangeListener { focusChange ->
        when (focusChange) {
            AudioManager.AUDIOFOCUS_LOSS -> {
                hasAudioFocus = false
                ducked = false
                stopAll()
            }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT -> {
                hasAudioFocus = false
                pauseAll()
            }
            AudioManager.AUDIOFOCUS_LOSS_TRANSIENT_CAN_DUCK -> {
                ducked = true
                BbeNativeBridge.audioSetMasterVolume(DUCK_VOLUME_SCALE)
            }
            AudioManager.AUDIOFOCUS_GAIN -> {
                hasAudioFocus = true
                ducked = false
                BbeNativeBridge.audioSetMasterVolume(1.0f)
                resumeAll()
            }
        }
    }

    private val audioFocusRequest: AudioFocusRequest? by lazy {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            AudioFocusRequest.Builder(AudioManager.AUDIOFOCUS_GAIN_TRANSIENT_MAY_DUCK)
                .setAudioAttributes(audioAttributes)
                .setAcceptsDelayedFocusGain(false)
                .setOnAudioFocusChangeListener(audioFocusChangeListener)
                .build()
        } else {
            null
        }
    }

    fun init(context: Context) {
        val appContext = context.applicationContext ?: context
        val am = appContext.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        audioManager = am
        val nativeSampleRate = am
            ?.getProperty(AudioManager.PROPERTY_OUTPUT_SAMPLE_RATE)
            ?.toIntOrNull()
            ?.takeIf { it > 0 }
            ?: 0
        synchronized(lock) {
            nativeReady = BbeNativeBridge.audioInit(nativeSampleRate)
        }
    }

    fun isNativeActive(): Boolean = nativeReady && BbeNativeBridge.audioIsNativeActive()

    fun loadClipBytes(soundId: Int, bytes: ByteArray): Boolean {
        if (bytes.isEmpty()) return false
        return BbeNativeBridge.audioLoadClipBytes(soundId, bytes)
    }

    fun playCue(soundId: Int, volume: Float, pitch: Float, looping: Boolean) {
        if (!volume.isFinite() || volume <= 0.001f) return
        if (!ensureAudioFocus()) return
        val safePitch = if (pitch.isFinite()) pitch.coerceIn(0.125f, 8.0f) else 1.0f
        if (!nativeReady) {
            synchronized(lock) {
                if (!nativeReady) {
                    nativeReady = BbeNativeBridge.audioInit(0)
                }
            }
        }
        BbeNativeBridge.audioPlayCue(soundId, volume.coerceIn(0f, 4f), safePitch, looping)
    }

    fun pauseAll() {
        synchronized(lock) {
            paused = true
            BbeNativeBridge.audioPause()
        }
    }

    fun resumeAll() {
        synchronized(lock) {
            paused = false
            val scale = if (ducked) DUCK_VOLUME_SCALE else 1.0f
            BbeNativeBridge.audioSetMasterVolume(scale)
            BbeNativeBridge.audioResume()
        }
    }

    fun stopAll() {
        synchronized(lock) {
            paused = false
            ducked = false
            BbeNativeBridge.audioStopAll()
        }
        abandonAudioFocus()
    }

    fun shutdown() {
        synchronized(lock) {
            paused = false
            ducked = false
            nativeReady = false
            BbeNativeBridge.audioShutdown()
        }
        abandonAudioFocus()
    }

    private fun ensureAudioFocus(): Boolean {
        val am = audioManager ?: return true
        if (hasAudioFocus) return true
        val req = audioFocusRequest ?: return true
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            val result = try {
                am.requestAudioFocus(req)
            } catch (_: Throwable) {
                AudioManager.AUDIOFOCUS_REQUEST_FAILED
            }
            if (result == AudioManager.AUDIOFOCUS_REQUEST_GRANTED) {
                hasAudioFocus = true
                return true
            }
            return false
        }
        return true
    }

    private fun abandonAudioFocus() {
        val am = audioManager ?: return
        val req = audioFocusRequest ?: return
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O) {
            try {
                am.abandonAudioFocusRequest(req)
            } catch (_: Throwable) {
            }
        }
        hasAudioFocus = false
    }
}
