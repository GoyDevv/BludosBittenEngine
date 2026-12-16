package com.bludosdev.bbe

import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioTrack
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.Executors
import kotlin.math.PI
import kotlin.math.exp
import kotlin.math.sin

object BbeAudioPlayer {
    private const val SAMPLE_RATE = 22050
    private const val MAX_ACTIVE_TRACKS = 8
    private val executor = Executors.newFixedThreadPool(MAX_ACTIVE_TRACKS)
    private val activeTracks = CopyOnWriteArrayList<AudioTrack>()

    fun playCue(soundId: Int, volume: Float, pitch: Float, looping: Boolean) {
        val clampedVol = volume.coerceIn(0f, 1f)
        val clampedPitch = pitch.coerceIn(0.25f, 3.0f)
        if (clampedVol <= 0.001f) return
        executor.execute {
            runCatching {
                val pcm = synthesizeCue(soundId, clampedVol, clampedPitch)
                val minBuf = AudioTrack.getMinBufferSize(
                    SAMPLE_RATE,
                    AudioFormat.CHANNEL_OUT_MONO,
                    AudioFormat.ENCODING_PCM_16BIT
                ).coerceAtLeast(pcm.size * 2)
                val attrs = AudioAttributes.Builder()
                    .setUsage(AudioAttributes.USAGE_GAME)
                    .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                    .build()
                val format = AudioFormat.Builder()
                    .setSampleRate(SAMPLE_RATE)
                    .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                    .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                    .build()
                val track = AudioTrack.Builder()
                    .setAudioAttributes(attrs)
                    .setAudioFormat(format)
                    .setBufferSizeInBytes(minBuf.coerceAtLeast(pcm.size * 2))
                    .setTransferMode(AudioTrack.MODE_STATIC)
                    .build()
                track.write(pcm, 0, pcm.size)
                if (looping) {
                    track.setLoopPoints(0, pcm.size, -1)
                }
                synchronized(activeTracks) {
                    while (activeTracks.size >= MAX_ACTIVE_TRACKS) {
                        val oldest = activeTracks.removeAt(0)
                        runCatching {
                            oldest.stop()
                            oldest.release()
                        }
                    }
                    activeTracks.add(track)
                }
                track.play()
                if (!looping) {
                    val durationMs = ((pcm.size.toLong() * 1000L) / SAMPLE_RATE) + 60L
                    Thread.sleep(durationMs)
                    val removed = synchronized(activeTracks) {
                        activeTracks.remove(track)
                    }
                    if (removed) {
                        runCatching {
                            track.stop()
                            track.release()
                        }
                    }
                }
            }
        }
    }

    fun stopAll() {
        val snapshot = synchronized(activeTracks) {
            val copy = activeTracks.toList()
            activeTracks.clear()
            copy
        }
        for (track in snapshot) {
            runCatching {
                track.stop()
                track.release()
            }
        }
    }

    private fun synthesizeCue(soundId: Int, volume: Float, pitch: Float): ShortArray {
        val variant = ((soundId % 5) + 5) % 5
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
                0 -> (523.25 * pitch) * (1.0 + 0.5 * if (progress > 0.45) 1.0 else 0.0)
                1 -> (660.0 * pitch) * (1.0 + 0.35 * progress)
                2 -> (320.0 * pitch) * (1.0 - 0.55 * progress)
                3 -> (180.0 * pitch) * (1.0 - 0.4 * progress)
                else -> 440.0 * pitch
            }
            val env = exp(-5.5 * progress) * (1.0 - exp(-90.0 * t))
            phase += 2.0 * PI * freq / SAMPLE_RATE
            val wave = when (variant) {
                1 -> (sin(phase) + 0.35 * sin(phase * 2.0)) * 0.72
                3 -> (sin(phase) + 0.4 * sin(phase * 0.5)) * 0.7
                else -> sin(phase)
            }
            val sample = (wave * env * volume * 0.65 * Short.MAX_VALUE).toInt()
                .coerceIn(Short.MIN_VALUE.toInt(), Short.MAX_VALUE.toInt())
            out[i] = sample.toShort()
        }
        return out
    }
}
