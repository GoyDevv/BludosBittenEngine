package com.bludosdev.bbe

import android.content.Context
import android.media.AudioAttributes
import android.media.AudioFocusRequest
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioTrack
import android.os.Build
import java.util.ArrayDeque
import java.util.IdentityHashMap
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.ScheduledThreadPoolExecutor
import java.util.concurrent.ThreadFactory
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReferenceArray
import kotlin.math.PI
import kotlin.math.exp
import kotlin.math.sin

object BbeAudioPlayer {
    const val IS_STUB_SYNTH_BACKEND = true
    private const val SAMPLE_RATE = 22050
    private const val MAX_ACTIVE_TRACKS = 8
    private const val VARIANT_COUNT = 5
    private const val MIN_PITCH = 0.5f
    private const val MAX_PITCH = 2.0f
    private const val MIN_VOLUME_THRESHOLD = 0.001f
    private const val DUCK_VOLUME_SCALE = 0.25f

    private val lock = Any()
    private val generation = AtomicLong(0L)
    private val threadIndex = AtomicInteger(1)
    private val activeTracks = ArrayDeque<AudioTrack>(MAX_ACTIVE_TRACKS)
    private val trackVolumes = IdentityHashMap<AudioTrack, Float>(MAX_ACTIVE_TRACKS)
    private val pendingCleanups = IdentityHashMap<AudioTrack, ScheduledFuture<*>>(MAX_ACTIVE_TRACKS)
    private val cueCache = AtomicReferenceArray<ShortArray?>(VARIANT_COUNT)

    @Volatile
    private var audioManager: AudioManager? = null

    @Volatile
    private var hasAudioFocus = false

    @Volatile
    private var ducked = false

    @Volatile
    private var paused = false

    private val audioAttributes: AudioAttributes = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_GAME)
        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
        .build()

    private val audioFormat: AudioFormat = AudioFormat.Builder()
        .setSampleRate(SAMPLE_RATE)
        .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
        .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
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
                applyVolumeScale(DUCK_VOLUME_SCALE)
            }
            AudioManager.AUDIOFOCUS_GAIN -> {
                hasAudioFocus = true
                ducked = false
                applyVolumeScale(1.0f)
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

    private val minBufferBytes: Int by lazy {
        val computed = try {
            AudioTrack.getMinBufferSize(
                SAMPLE_RATE,
                AudioFormat.CHANNEL_OUT_MONO,
                AudioFormat.ENCODING_PCM_16BIT
            )
        } catch (_: Throwable) {
            2048
        }
        if (computed > 0) computed else 2048
    }

    private val daemonFactory = ThreadFactory { runnable ->
        Thread(runnable, "bbe-audio-${threadIndex.getAndIncrement()}").apply {
            isDaemon = true
        }
    }

    private val playExecutor = ThreadPoolExecutor(
        1,
        2,
        15L,
        TimeUnit.SECONDS,
        ArrayBlockingQueue(MAX_ACTIVE_TRACKS * 2),
        daemonFactory,
        ThreadPoolExecutor.DiscardOldestPolicy()
    ).apply {
        allowCoreThreadTimeOut(true)
    }

    private val cleanupScheduler = ScheduledThreadPoolExecutor(1, daemonFactory).apply {
        removeOnCancelPolicy = true
        setKeepAliveTime(15L, TimeUnit.SECONDS)
        allowCoreThreadTimeOut(true)
    }

    fun init(context: Context) {
        val appContext = context.applicationContext ?: context
        audioManager = appContext.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
    }

    fun playCue(soundId: Int, volume: Float, pitch: Float, looping: Boolean) {
        if (!volume.isFinite()) return
        val clampedVol = volume.coerceIn(0f, 1f)
        if (clampedVol <= MIN_VOLUME_THRESHOLD) return
        val clampedPitch = if (pitch.isFinite()) pitch.coerceIn(MIN_PITCH, MAX_PITCH) else 1.0f
        val playGen = generation.get()

        try {
            playExecutor.execute {
                if (generation.get() != playGen) return@execute
                startTrack(soundId, clampedVol, clampedPitch, looping, playGen)
            }
        } catch (_: RejectedExecutionException) {
        } catch (_: Throwable) {
        }
    }

    fun pauseAll() {
        synchronized(lock) {
            paused = true
            for (track in activeTracks) {
                try {
                    if (track.state == AudioTrack.STATE_INITIALIZED &&
                        track.playState == AudioTrack.PLAYSTATE_PLAYING
                    ) {
                        track.pause()
                    }
                } catch (_: IllegalStateException) {
                } catch (_: SecurityException) {
                } catch (_: Throwable) {
                }
            }
        }
    }

    fun resumeAll() {
        synchronized(lock) {
            paused = false
            val scale = if (ducked) DUCK_VOLUME_SCALE else 1.0f
            for (track in activeTracks) {
                try {
                    if (track.state == AudioTrack.STATE_INITIALIZED) {
                        trackVolumes[track]?.let { baseVol ->
                            track.setVolume((baseVol * scale).coerceIn(0f, 1f))
                        }
                        if (track.playState == AudioTrack.PLAYSTATE_PAUSED) {
                            track.play()
                        }
                    }
                } catch (_: IllegalStateException) {
                } catch (_: SecurityException) {
                } catch (_: Throwable) {
                }
            }
        }
    }

    fun stopAll() {
        generation.incrementAndGet()
        val tracksToRelease: ArrayList<AudioTrack>
        val futuresToCancel: ArrayList<ScheduledFuture<*>>
        synchronized(lock) {
            paused = false
            ducked = false
            tracksToRelease = ArrayList(activeTracks)
            activeTracks.clear()
            trackVolumes.clear()
            futuresToCancel = ArrayList(pendingCleanups.values)
            pendingCleanups.clear()
        }
        for (future in futuresToCancel) {
            try {
                future.cancel(false)
            } catch (_: Throwable) {
            }
        }
        for (track in tracksToRelease) {
            releaseTrackSafely(track)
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

    private fun applyVolumeScale(scale: Float) {
        synchronized(lock) {
            for (track in activeTracks) {
                val baseVol = trackVolumes[track] ?: continue
                try {
                    if (track.state == AudioTrack.STATE_INITIALIZED) {
                        track.setVolume((baseVol * scale).coerceIn(0f, 1f))
                    }
                } catch (_: IllegalStateException) {
                } catch (_: SecurityException) {
                } catch (_: Throwable) {
                }
            }
        }
    }

    private fun startTrack(
        soundId: Int,
        volume: Float,
        pitch: Float,
        looping: Boolean,
        playGen: Long
    ) {
        if (!ensureAudioFocus()) return

        val variant = ((soundId % VARIANT_COUNT) + VARIANT_COUNT) % VARIANT_COUNT
        val pcm = getCachedCue(variant)
        val bufferSize = maxOf(minBufferBytes, pcm.size * 2)
        val targetRate = (SAMPLE_RATE * pitch).toInt().coerceIn(4000, SAMPLE_RATE * 2)

        val track = try {
            AudioTrack.Builder()
                .setAudioAttributes(audioAttributes)
                .setAudioFormat(audioFormat)
                .setBufferSizeInBytes(bufferSize)
                .setTransferMode(AudioTrack.MODE_STATIC)
                .build()
        } catch (_: IllegalStateException) {
            return
        } catch (_: SecurityException) {
            return
        } catch (_: IllegalArgumentException) {
            return
        } catch (_: UnsupportedOperationException) {
            return
        } catch (_: Throwable) {
            return
        }

        if (track.state != AudioTrack.STATE_INITIALIZED) {
            releaseTrackSafely(track)
            return
        }

        val configured = try {
            val written = track.write(pcm, 0, pcm.size)
            if (written != pcm.size) {
                false
            } else {
                val scale = if (ducked) DUCK_VOLUME_SCALE else 1.0f
                track.setVolume((volume * scale).coerceIn(0f, 1f))
                track.setPlaybackRate(targetRate)
                if (looping) {
                    track.setLoopPoints(0, pcm.size, -1) == AudioTrack.SUCCESS
                } else {
                    true
                }
            }
        } catch (_: IllegalStateException) {
            false
        } catch (_: SecurityException) {
            false
        } catch (_: Throwable) {
            false
        }

        if (!configured) {
            releaseTrackSafely(track)
            return
        }

        val evicted = ArrayList<AudioTrack>(2)
        val cancelledFutures = ArrayList<ScheduledFuture<*>>(2)
        val started = synchronized(lock) {
            if (generation.get() != playGen || paused) {
                false
            } else {
                while (activeTracks.size >= MAX_ACTIVE_TRACKS) {
                    val oldTrack = activeTracks.pollFirst() ?: break
                    trackVolumes.remove(oldTrack)
                    pendingCleanups.remove(oldTrack)?.let { cancelledFutures.add(it) }
                    evicted.add(oldTrack)
                }
                val playOk = try {
                    track.play()
                    true
                } catch (_: IllegalStateException) {
                    false
                } catch (_: SecurityException) {
                    false
                } catch (_: Throwable) {
                    false
                }
                if (playOk) {
                    activeTracks.addLast(track)
                    trackVolumes[track] = volume
                }
                playOk
            }
        }

        for (future in cancelledFutures) {
            try {
                future.cancel(false)
            } catch (_: Throwable) {
            }
        }

        for (oldTrack in evicted) {
            releaseTrackSafely(oldTrack)
        }

        if (!started) {
            releaseTrackSafely(track)
            return
        }

        if (!looping) {
            val durationMs = ((pcm.size.toLong() * 1000L) / targetRate) + 60L
            scheduleTrackCleanup(track, durationMs)
        }
    }

    private fun scheduleTrackCleanup(track: AudioTrack, delayMs: Long) {
        val cleanupTask = Runnable {
            val removed = synchronized(lock) {
                pendingCleanups.remove(track)
                trackVolumes.remove(track)
                activeTracks.remove(track)
            }
            if (removed) {
                releaseTrackSafely(track)
            }
        }
        try {
            val future = cleanupScheduler.schedule(cleanupTask, delayMs, TimeUnit.MILLISECONDS)
            var cancelNew = false
            var previousFuture: ScheduledFuture<*>? = null
            synchronized(lock) {
                if (activeTracks.contains(track)) {
                    previousFuture = pendingCleanups.put(track, future)
                } else {
                    cancelNew = true
                }
            }
            previousFuture?.let {
                try {
                    it.cancel(false)
                } catch (_: Throwable) {
                }
            }
            if (cancelNew) {
                try {
                    future.cancel(false)
                } catch (_: Throwable) {
                }
            }
        } catch (_: RejectedExecutionException) {
            val removed = synchronized(lock) {
                pendingCleanups.remove(track)
                trackVolumes.remove(track)
                activeTracks.remove(track)
            }
            if (removed) {
                releaseTrackSafely(track)
            }
        } catch (_: Throwable) {
        }
    }

    private fun releaseTrackSafely(track: AudioTrack) {
        try {
            if (track.state == AudioTrack.STATE_INITIALIZED &&
                track.playState != AudioTrack.PLAYSTATE_STOPPED
            ) {
                track.stop()
            }
        } catch (_: IllegalStateException) {
        } catch (_: SecurityException) {
        } catch (_: Throwable) {
        }
        try {
            track.release()
        } catch (_: IllegalStateException) {
        } catch (_: SecurityException) {
        } catch (_: Throwable) {
        }
    }

    private fun getCachedCue(variant: Int): ShortArray {
        cueCache.get(variant)?.let { return it }
        val synthesized = synthesizeBaseCue(variant)
        if (cueCache.compareAndSet(variant, null, synthesized)) {
            return synthesized
        }
        return cueCache.get(variant) ?: synthesized
    }

    private fun synthesizeBaseCue(variant: Int): ShortArray {
        val durationSec = when (variant) {
            0 -> 0.28
            1 -> 0.22
            2 -> 0.16
            3 -> 0.35
            else -> 0.24
        }
        val count = (SAMPLE_RATE * durationSec).toInt().coerceAtLeast(512)
        val out = ShortArray(count)
        var phase = 0.0
        for (i in 0 until count) {
            val t = i.toDouble() / SAMPLE_RATE
            val progress = i.toDouble() / count
            val freq = when (variant) {
                0 -> 523.25 * (1.0 + 0.5 * if (progress > 0.45) 1.0 else 0.0)
                1 -> 660.0 * (1.0 + 0.35 * progress)
                2 -> 320.0 * (1.0 - 0.55 * progress)
                3 -> 180.0 * (1.0 - 0.4 * progress)
                else -> 440.0
            }
            val env = exp(-5.5 * progress) * (1.0 - exp(-90.0 * t))
            phase += 2.0 * PI * freq / SAMPLE_RATE
            val wave = when (variant) {
                1 -> (sin(phase) + 0.35 * sin(phase * 2.0)) * 0.72
                3 -> (sin(phase) + 0.4 * sin(phase * 0.5)) * 0.7
                else -> sin(phase)
            }
            val sample = (wave * env * 0.65 * Short.MAX_VALUE).toInt()
                .coerceIn(Short.MIN_VALUE.toInt(), Short.MAX_VALUE.toInt())
            out[i] = sample.toShort()
        }
        return out
    }
}
