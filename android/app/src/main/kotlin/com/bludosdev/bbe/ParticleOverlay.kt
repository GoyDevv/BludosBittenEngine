package com.bludosdev.bbe

import androidx.compose.foundation.Canvas
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.onSizeChanged
import kotlin.math.PI
import kotlin.math.cos
import kotlin.math.floor
import kotlin.math.sin
import kotlin.random.Random

private const val MaxActiveParticles = 320

private class ActiveParticle(
    var x: Float,
    var y: Float,
    var vx: Float,
    var vy: Float,
    var gravity: Float,
    var age: Float,
    var lifetime: Float,
    var startSize: Float,
    var startColor: Color,
    var endColor: Color
)

@Composable
fun ParticleSimulationOverlay(
    state: EditorStateHolder,
    is2DMode: Boolean,
    modifier: Modifier = Modifier
) {
    val particles = remember { ArrayList<ActiveParticle>(MaxActiveParticles) }
    val accumulators = remember { HashMap<Int, Float>() }
    var canvasSize by remember { mutableStateOf(Size.Zero) }
    var frameTick by remember { mutableLongStateOf(0L) }

    fun emitterScreenOrigin(node: SceneNode?, w: Float, h: Float): Offset {
        if (w <= 1f || h <= 1f) return Offset.Zero
        val cx = w * 0.5f
        val cy = h * 0.5f
        if (node == null) return Offset(cx, cy)
        val pt = node.particles
        if (pt != null) {
            return if (is2DMode) {
                val activeCam = if (state.isPlaying) {
                    state.nodes.firstOrNull { it.kind == NodeKind.Camera2D && state.effectiveNodeVisible(it) }?.node2d
                } else null
                val camZoom = (activeCam?.zoom ?: 1.0f).coerceIn(0.25f, 4.0f)
                val camX = activeCam?.posX ?: 0f
                val camY = activeCam?.posY ?: 0f
                Offset(cx + (pt.posX - camX) * camZoom, cy + (pt.posY - camY) * camZoom)
            } else {
                Offset(
                    (cx + pt.posX * 36f).coerceIn(24f, w - 24f),
                    (cy - pt.posY * 36f).coerceIn(24f, h - 24f)
                )
            }
        }
        val n2 = node.node2d
        if (is2DMode && n2 != null) {
            val live = state.live2DTransforms[node.id]
            val px = live?.first ?: n2.posX
            val py = live?.second ?: n2.posY
            val activeCam = if (state.isPlaying) {
                state.nodes.firstOrNull { it.kind == NodeKind.Camera2D && state.effectiveNodeVisible(it) }?.node2d
            } else null
            val camZoom = (activeCam?.zoom ?: 1.0f).coerceIn(0.25f, 4.0f)
            val camX = activeCam?.posX ?: 0f
            val camY = activeCam?.posY ?: 0f
            return Offset(cx + (px - camX) * camZoom, cy + (py - camY) * camZoom)
        }
        return Offset(cx, cy)
    }

    fun spawnParticles(origin: Offset, props: ParticleEmitterProps, count: Int, forceSpace: Boolean) {
        val toSpawn = count.coerceIn(0, MaxActiveParticles)
        if (toSpawn <= 0) return
        val startCol = Color(props.startColorHex)
        val endCol = Color(props.endColorHex)
        val spreadRad = (props.spreadDeg.coerceIn(1f, 360f) * PI / 180.0)
        val baseAngle = -PI * 0.5
        val life = props.lifetime.coerceIn(0.15f, 6.0f)
        val baseSpeed = props.speed.coerceIn(5f, 600f)
        val baseSize = props.size.coerceIn(2f, 32f)

        for (i in 0 until toSpawn) {
            if (particles.size >= MaxActiveParticles) {
                if (forceSpace) {
                    particles.removeAt(0)
                } else {
                    break
                }
            }
            val angle = baseAngle + (Random.nextDouble() - 0.5) * spreadRad
            val speedScale = 0.65f + Random.nextFloat() * 0.7f
            val spd = baseSpeed * speedScale
            val vx = (cos(angle) * spd).toFloat()
            val vy = (sin(angle) * spd).toFloat()
            val pLife = life * (0.75f + Random.nextFloat() * 0.5f)
            val pSize = baseSize * (0.75f + Random.nextFloat() * 0.45f)
            particles.add(
                ActiveParticle(
                    x = origin.x,
                    y = origin.y,
                    vx = vx,
                    vy = vy,
                    gravity = props.gravity,
                    age = 0f,
                    lifetime = pLife,
                    startSize = pSize,
                    startColor = startCol,
                    endColor = endCol
                )
            )
        }
    }

    LaunchedEffect(is2DMode) {
        var lastFrameNanos = 0L
        while (true) {
            withFrameNanos { now ->
                val dt = if (lastFrameNanos == 0L) {
                    1f / 60f
                } else {
                    ((now - lastFrameNanos) / 1_000_000_000f).coerceIn(0f, 0.05f)
                }
                lastFrameNanos = now

                val w = canvasSize.width
                val h = canvasSize.height
                val paused = state.isPlaying && state.isPaused

                if (!paused && w > 1f && h > 1f) {
                    val bursts = state.consumeParticleBursts()
                    if (bursts.isNotEmpty()) {
                        for ((nodeId, count) in bursts) {
                            val targetNode = if (nodeId > 0) {
                                state.nodes.firstOrNull { it.id == nodeId }
                            } else {
                                state.nodes.firstOrNull { it.kind == NodeKind.ParticleEmitter && state.effectiveNodeVisible(it) }
                            }
                            val props = targetNode?.particles ?: ParticleEmitterProps()
                            val origin = emitterScreenOrigin(targetNode, w, h)
                            spawnParticles(origin, props, count.coerceIn(1, 120), forceSpace = true)
                        }
                    }

                    val emitters = state.nodes.filter { it.kind == NodeKind.ParticleEmitter && state.effectiveNodeVisible(it) }
                    for (emitter in emitters) {
                        val props = emitter.particles ?: ParticleEmitterProps()
                        if (!props.emitting || props.rate <= 0.01f) continue
                        val acc = (accumulators[emitter.id] ?: 0f) + dt * props.rate.coerceIn(0f, 120f)
                        val whole = floor(acc).toInt()
                        accumulators[emitter.id] = acc - whole
                        if (whole > 0) {
                            val origin = emitterScreenOrigin(emitter, w, h)
                            spawnParticles(origin, props, whole, forceSpace = false)
                        }
                    }

                    var i = particles.size - 1
                    while (i >= 0) {
                        val p = particles[i]
                        p.age += dt
                        if (p.age >= p.lifetime) {
                            particles.removeAt(i)
                        } else {
                            p.vy += p.gravity * dt
                            p.x += p.vx * dt
                            p.y += p.vy * dt
                        }
                        i--
                    }
                }

                if (particles.isNotEmpty()) {
                    frameTick = now
                } else if (frameTick != 0L) {
                    frameTick = 0L
                }
            }
        }
    }

    Canvas(
        modifier = modifier.onSizeChanged { sz ->
            canvasSize = Size(sz.width.toFloat(), sz.height.toFloat())
        }
    ) {
        val tick = frameTick
        if (tick == 0L && particles.isEmpty()) return@Canvas

        for (i in 0 until particles.size) {
            val p = particles[i]
            val t = (p.age / p.lifetime).coerceIn(0f, 1f)
            val alpha = (1f - t).coerceIn(0f, 1f)
            val radius = (p.startSize * (1f - 0.72f * t)).coerceAtLeast(1.2f)
            val col = lerp(p.startColor, p.endColor, t)
            val center = Offset(p.x, p.y)

            drawCircle(
                color = col.copy(alpha = alpha * 0.28f),
                radius = radius * 1.65f,
                center = center
            )
            drawCircle(
                color = col.copy(alpha = alpha),
                radius = radius,
                center = center
            )
        }
    }
}
