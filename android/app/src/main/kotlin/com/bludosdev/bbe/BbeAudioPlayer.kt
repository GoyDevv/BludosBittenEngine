package com.bludosdev.bbe

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import java.util.ArrayDeque
import java.util.concurrent.ArrayBlockingQueue
import java.util.concurrent.RejectedExecutionException
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.ScheduledThreadPoolExecutor
import java.util.concurrent.ThreadFactory
import java.util.concurrent.ThreadPoolExecutor
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicLong
import kotlin.math.PI
import kotlin.math.exp
import kotlin.math.sin

object BbeAudioPlayer {
    private const val SAMPLE_RATE = 22050
    private const val MAX_ACTIVE_TRACKS = 8
    private const val VARIANT_COUNT = 5
    private const val MIN_PITCH = 0.5f
    private const val MAX_PITCH = 2.0f
    private const val MIN_VOLUME_THRESHOLD = 0.001f

    private val lock = Any()
    private val generation = AtomicLong(0L)
    private val threadIndex = AtomicInteger(1)
    private val activeTracks = ArrayDeque<AudioTrack>(MAX_ACTIVE_TRACKS)
    private val pendingCleanups = ArrayList<ScheduledFuture<*>>(MAX_ACTIVE_TRACKS)
    private val cueCache = arrayOfNulls<ShortArray>(VARIANT_COUNT)

    private val audioAttributes: AudioAttributes = AudioAttributes.Builder()
        .setUsage(AudioAttributes.USAGE_GAME)
        .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
        .build()

    private val audioFormat: AudioFormat = AudioFormat.Builder()
        .setSampleRate(SAMPLE_RATE)
        .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
        .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
        .build()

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

    fun stopAll() {
        generation.incrementAndGet()
        val tracksToRelease: ArrayList<AudioTrack>
        val futuresToCancel: ArrayList<ScheduledFuture<*>>
        synchronized(lock) {
            tracksToRelease = ArrayList(activeTracks)
            activeTracks.clear()
            futuresToCancel = ArrayList(pendingCleanups)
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
    }

    private fun startTrack(
        soundId: Int,
        volume: Float,
        pitch: Float,
        looping: Boolean,
        playGen: Long
    ) {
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
            if (written < 0) {
                false
            } else {
                track.setVolume(volume)
                track.setPlaybackRate(targetRate)
                if (looping) {
                    track.setLoopPoints(0, pcm.size, -1)
                }
                true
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
        val registered = synchronized(lock) {
            if (generation.get() != playGen) {
                false
            } else {
                while (activeTracks.size >= MAX_ACTIVE_TRACKS) {
                    activeTracks.pollFirst()?.let { evicted.add(it) }
                }
                activeTracks.addLast(track)
                true
            }
        }

        for (oldTrack in evicted) {
            releaseTrackSafely(oldTrack)
        }

        if (!registered) {
            releaseTrackSafely(track)
            return
        }

        val started = try {
            track.play()
            true
        } catch (_: IllegalStateException) {
            false
        } catch (_: SecurityException) {
            false
        } catch (_: Throwable) {
            false
        }

        if (!started) {
            val removed = synchronized(lock) { activeTracks.remove(track) }
            if (removed) {
                releaseTrackSafely(track)
            }
            return
        }

        if (!looping) {
            val durationMs = ((pcm.size.toLong() * 1000L) / targetRate) + 60L
            scheduleTrackCleanup(track, durationMs)
        }
    }

    private fun scheduleTrackCleanup(track: AudioTrack, delayMs: Long) {
        var scheduledRef: ScheduledFuture<*>? = null
        val cleanupTask = Runnable {
            val removed = synchronized(lock) {
                scheduledRef?.let { pendingCleanups.remove(it) }
                activeTracks.remove(track)
            }
            if (removed) {
                releaseTrackSafely(track)
            }
        }
        try {
            val future = cleanupScheduler.schedule(cleanupTask, delayMs, TimeUnit.MILLISECONDS)
            scheduledRef = future
            synchronized(lock) {
                if (activeTracks.contains(track)) {
                    pendingCleanups.add(future)
                } else {
                    future.cancel(false)
                }
            }
        } catch (_: RejectedExecutionException) {
            val removed = synchronized(lock) { activeTracks.remove(track) }
            if (removed) {
                releaseTrackSafely(track)
            }
        } catch (_: Throwable) {
        }
    }

    private fun releaseTrackSafely(track: AudioTrack) {
        try {
            if (track.state == AudioTrack.STATE_INITIALIZED &&
                track.playState == AudioTrack.PLAYSTATE_PLAYING
            ) {
                track.pause()
                track.flush()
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
        cueCache[variant]?.let { return it }
        synchronized(cueCache) {
            cueCache[variant]?.let { return it }
            val synthesized = synthesizeBaseCue(variant)
            cueCache[variant] = synthesized
            return synthesized
        }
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
