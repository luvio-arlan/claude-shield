package com.claudeshield.mobile.ui.audio

import android.content.Context
import android.content.SharedPreferences
import android.media.AudioAttributes
import android.media.AudioFormat
import android.media.AudioManager
import android.media.AudioTrack
import android.os.SystemClock
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import java.util.concurrent.Executors
import java.util.concurrent.ScheduledExecutorService
import java.util.concurrent.ScheduledFuture
import java.util.concurrent.TimeUnit
import kotlin.math.PI
import kotlin.math.abs
import kotlin.math.cos
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.roundToInt
import kotlin.math.sin
import kotlin.math.tanh

/**
 * Zero-asset procedural acoustic engine (44.1 kHz 16-bit mono PCM, 0% idle CPU, LRU <= 16 clips).
 * 1:1 port of macOS `ShieldSoundEngine.swift` adapted to Android `AudioTrack` (`MODE_STATIC`).
 *
 * Safe to invoke even before [init] (e.g., Compose previews or pure JVM unit tests): calls no-op cleanly.
 */
object ShieldSoundEngine {

    private const val PREFS_NAME = "claude_shield_ui_prefs"
    private const val KEY_SOUND_ENABLED = "ui_sound_effects_enabled"
    private const val MAX_CACHE_ENTRIES = 16
    private const val TAP_DEBOUNCE_MS = 24L

    enum class UiSound(val key: String, val volume: Float) {
        PRIMARY_TAP("primary_tap", 0.78f),
        SOFT_TAP("soft_tap", 0.56f),
        TOGGLE_ON("toggle_on", 0.84f),
        TOGGLE_OFF("toggle_off", 0.72f),
        SHEET_OPEN("sheet_open", 0.66f),
        SHEET_CLOSE("sheet_close", 0.56f),
        EQUIP_CHIME("equip_chime", 0.96f),
        SUCCESS_CHIME("success_chime", 0.90f),
    }

    private val _enabled = MutableStateFlow(true)
    val enabled: StateFlow<Boolean> = _enabled.asStateFlow()

    @Volatile
    private var appContext: Context? = null

    @Volatile
    private var prefs: SharedPreferences? = null

    @Volatile
    private var lastTapMs: Long = 0L

    private val cacheLock = Any()
    private val pcmCache = object : LinkedHashMap<String, ShortArray>(24, 0.75f, true) {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, ShortArray>?): Boolean {
            return size > MAX_CACHE_ENTRIES
        }
    }

    private val executor: ScheduledExecutorService = Executors.newSingleThreadScheduledExecutor { runnable ->
        Thread(runnable, "ShieldSoundEngine").apply { isDaemon = true }
    }

    private var activeCardTrack: AudioTrack? = null
    private var activeCardReleaseTask: ScheduledFuture<*>? = null
    private val activeUiTracks = ArrayDeque<Pair<AudioTrack, ScheduledFuture<*>>>()

    fun init(context: Context) {
        val app = context.applicationContext ?: context
        appContext = app
        val sp = runCatching { app.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE) }.getOrNull()
        prefs = sp
        if (sp != null) {
            _enabled.value = sp.getBoolean(KEY_SOUND_ENABLED, true)
        }
    }

    fun setEnabled(value: Boolean) {
        _enabled.value = value
        runCatching {
            prefs?.edit()?.putBoolean(KEY_SOUND_ENABLED, value)?.apply()
        }
        if (!value) {
            stopCardSound()
            purgeCache()
        }
    }

    fun toggleEnabled(): Boolean {
        val next = !_enabled.value
        setEnabled(next)
        if (next) {
            play(UiSound.SUCCESS_CHIME)
        }
        return next
    }

    fun purgeCache() {
        synchronized(cacheLock) {
            pcmCache.clear()
        }
    }

    fun stopCardSound() {
        runCatching {
            executor.execute {
                stopCardTrackLocked()
            }
        }
    }

    fun play(sound: UiSound) {
        if (!_enabled.value) return
        val ctx = appContext ?: return
        if (!isRingerNormal(ctx)) return

        val now = runCatching { SystemClock.elapsedRealtime() }.getOrElse { System.currentTimeMillis() }
        if ((sound == UiSound.PRIMARY_TAP || sound == UiSound.SOFT_TAP) && now - lastTapMs < TAP_DEBOUNCE_MS) {
            return
        }
        lastTapMs = now

        runCatching {
            executor.execute {
                val pcm = cachedPcm("ui.${sound.key}") {
                    ShieldSoundDsp.synthesizeUi(sound)
                }
                playUiTrackLocked(pcm, sound.volume)
            }
        }
    }

    /**
     * Play the bespoke Song Dynasty acoustic signature for Guardian Pass LV.1..LV.9.
     * Cleanly interrupts any previous card preview so rapid swiping never overlaps.
     */
    fun playCardSignature(level: Int, unlocked: Boolean) {
        if (!_enabled.value) return
        val ctx = appContext ?: return
        if (!isRingerNormal(ctx)) return

        val clamped = level.coerceIn(1, 9)
        val key = "card.$clamped.${if (unlocked) "u" else "l"}"
        val volume = if (unlocked) 1.0f else 0.68f

        runCatching {
            executor.execute {
                stopCardTrackLocked()
                val pcm = cachedPcm(key) {
                    ShieldCardSounds.synthesize(level = clamped, muted = !unlocked)
                }
                playCardTrackLocked(pcm, volume)
            }
        }
    }

    private fun isRingerNormal(context: Context): Boolean = runCatching {
        val am = context.getSystemService(Context.AUDIO_SERVICE) as? AudioManager
        am == null || am.ringerMode == AudioManager.RINGER_MODE_NORMAL
    }.getOrDefault(true)

    private fun cachedPcm(key: String, builder: () -> ShortArray): ShortArray {
        synchronized(cacheLock) {
            pcmCache[key]?.let { return it }
        }
        val built = builder()
        synchronized(cacheLock) {
            pcmCache[key] = built
        }
        return built
    }

    private fun buildStaticTrack(pcm: ShortArray, volume: Float): AudioTrack? {
        if (pcm.isEmpty()) return null
        val byteCount = pcm.size * 2
        return runCatching {
            val attrs = AudioAttributes.Builder()
                .setUsage(AudioAttributes.USAGE_ASSISTANCE_SONIFICATION)
                .setContentType(AudioAttributes.CONTENT_TYPE_SONIFICATION)
                .build()
            val format = AudioFormat.Builder()
                .setEncoding(AudioFormat.ENCODING_PCM_16BIT)
                .setSampleRate(ShieldSoundDsp.SAMPLE_RATE_INT)
                .setChannelMask(AudioFormat.CHANNEL_OUT_MONO)
                .build()
            AudioTrack.Builder()
                .setAudioAttributes(attrs)
                .setAudioFormat(format)
                .setBufferSizeInBytes(byteCount)
                .setTransferMode(AudioTrack.MODE_STATIC)
                .build()
                .apply {
                    val written = write(pcm, 0, pcm.size)
                    if (written <= 0) {
                        release()
                        return null
                    }
                    setVolume(volume.coerceIn(0f, 1f))
                }
        }.getOrNull()
    }

    private fun playUiTrackLocked(pcm: ShortArray, volume: Float) {
        val track = buildStaticTrack(pcm, volume) ?: return
        while (activeUiTracks.size >= 4) {
            val (oldest, task) = activeUiTracks.removeFirst()
            task.cancel(false)
            releaseTrackSafely(oldest)
        }
        val started = runCatching {
            track.play()
            true
        }.getOrDefault(false)
        if (!started) {
            releaseTrackSafely(track)
            return
        }
        val durationMs = ((pcm.size * 1000L) / ShieldSoundDsp.SAMPLE_RATE_INT) + 80L
        val releaseTask = executor.schedule(
            {
                activeUiTracks.removeAll { it.first === track }
                releaseTrackSafely(track)
            },
            durationMs,
            TimeUnit.MILLISECONDS,
        )
        activeUiTracks.addLast(track to releaseTask)
    }

    private fun playCardTrackLocked(pcm: ShortArray, volume: Float) {
        val track = buildStaticTrack(pcm, volume) ?: return
        val started = runCatching {
            track.play()
            true
        }.getOrDefault(false)
        if (!started) {
            releaseTrackSafely(track)
            return
        }
        activeCardTrack = track
        val durationMs = ((pcm.size * 1000L) / ShieldSoundDsp.SAMPLE_RATE_INT) + 120L
        activeCardReleaseTask = executor.schedule(
            {
                if (activeCardTrack === track) {
                    activeCardTrack = null
                    activeCardReleaseTask = null
                }
                releaseTrackSafely(track)
            },
            durationMs,
            TimeUnit.MILLISECONDS,
        )
    }

    private fun stopCardTrackLocked() {
        activeCardReleaseTask?.cancel(false)
        activeCardReleaseTask = null
        activeCardTrack?.let { releaseTrackSafely(it) }
        activeCardTrack = null
    }

    private fun releaseTrackSafely(track: AudioTrack) {
        runCatching {
            if (track.playState == AudioTrack.PLAYSTATE_PLAYING) {
                track.stop()
            }
        }
        runCatching { track.release() }
    }
}

/**
 * Pure-Kotlin DSP primitives & UI micro-sound synthesizer (100% JVM unit-testable without Android).
 */
object ShieldSoundDsp {
    const val SAMPLE_RATE_INT: Int = 44_100
    const val SAMPLE_RATE: Double = 44_100.0

    class NoiseRng(seed: ULong) {
        private var state: ULong = if (seed == 0uL) 0x9E37_79B9_7F4A_7C15uL else seed

        fun nextFloat(): Float {
            state = state xor (state shr 12)
            state = state xor (state shl 25)
            state = state xor (state shr 27)
            val v = state * 2_685_821_657_736_338_717uL
            val norm = (v shr 11).toDouble() * (1.0 / (1L shl 53).toDouble())
            return (norm * 2.0 - 1.0).toFloat()
        }
    }

    class Biquad private constructor(
        private val b0: Double,
        private val b1: Double,
        private val b2: Double,
        private val a1: Double,
        private val a2: Double,
    ) {
        private var x1 = 0.0
        private var x2 = 0.0
        private var y1 = 0.0
        private var y2 = 0.0

        fun process(x: Double): Double {
            val y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2
            x2 = x1
            x1 = x
            y2 = y1
            y1 = y
            return y
        }

        companion object {
            fun bandpass(freq: Double, q: Double): Biquad {
                val w0 = 2.0 * PI * freq / SAMPLE_RATE
                val alpha = sin(w0) / (2.0 * max(0.2, q))
                val a0 = 1.0 + alpha
                return Biquad(
                    b0 = alpha / a0,
                    b1 = 0.0,
                    b2 = -alpha / a0,
                    a1 = (-2.0 * cos(w0)) / a0,
                    a2 = (1.0 - alpha) / a0,
                )
            }

            fun lowpass(freq: Double, q: Double = 0.707): Biquad {
                val w0 = 2.0 * PI * freq / SAMPLE_RATE
                val cosw = cos(w0)
                val alpha = sin(w0) / (2.0 * max(0.2, q))
                val a0 = 1.0 + alpha
                return Biquad(
                    b0 = ((1.0 - cosw) * 0.5) / a0,
                    b1 = (1.0 - cosw) / a0,
                    b2 = ((1.0 - cosw) * 0.5) / a0,
                    a1 = (-2.0 * cosw) / a0,
                    a2 = (1.0 - alpha) / a0,
                )
            }

            fun highpass(freq: Double, q: Double = 0.707): Biquad {
                val w0 = 2.0 * PI * freq / SAMPLE_RATE
                val cosw = cos(w0)
                val alpha = sin(w0) / (2.0 * max(0.2, q))
                val a0 = 1.0 + alpha
                return Biquad(
                    b0 = ((1.0 + cosw) * 0.5) / a0,
                    b1 = -(1.0 + cosw) / a0,
                    b2 = ((1.0 + cosw) * 0.5) / a0,
                    a1 = (-2.0 * cosw) / a0,
                    a2 = (1.0 - alpha) / a0,
                )
            }
        }
    }

    fun addTone(
        buf: DoubleArray,
        start: Double,
        duration: Double,
        freq: Double,
        endFreq: Double? = null,
        amp: Double,
        attack: Double = 0.003,
        decay: Double = 8.0,
        vibratoHz: Double = 0.0,
        vibratoDepth: Double = 0.0,
    ) {
        val startIdx = max(0, (start * SAMPLE_RATE).toInt())
        val count = (duration * SAMPLE_RATE).toInt()
        val endIdx = min(buf.size, startIdx + count)
        if (endIdx <= startIdx) return
        val fEnd = endFreq ?: freq
        var phase = 0.0
        val safeDur = max(0.001, duration)
        for (i in startIdx until endIdx) {
            val t = (i - startIdx).toDouble() / SAMPLE_RATE
            val u = t / safeDur
            var f = freq + (fEnd - freq) * u
            if (vibratoHz > 0.0) {
                f *= 1.0 + vibratoDepth * sin(2.0 * PI * vibratoHz * t)
            }
            phase += 2.0 * PI * f / SAMPLE_RATE
            val envIn = if (attack > 0.0) min(1.0, t / attack) else 1.0
            val envOut = exp(-decay * t) * (1.0 - u.pow(6.0))
            buf[i] += sin(phase) * amp * envIn * envOut
        }
    }

    /**
     * Minnaert bubble physics water droplet: sharp resonant upward frequency chirp.
     */
    fun addDroplet(
        buf: DoubleArray,
        start: Double,
        startFreq: Double,
        endFreq: Double,
        duration: Double = 0.042,
        amp: Double = 0.24,
    ) {
        val startIdx = max(0, (start * SAMPLE_RATE).toInt())
        val count = (duration * SAMPLE_RATE).toInt()
        val endIdx = min(buf.size, startIdx + count)
        if (endIdx <= startIdx) return
        var phase = 0.0
        val safeDur = max(0.001, duration)
        val ratio = endFreq / max(1.0, startFreq)
        for (i in startIdx until endIdx) {
            val t = (i - startIdx).toDouble() / SAMPLE_RATE
            val u = t / safeDur
            val f = startFreq * ratio.pow(u.pow(0.72))
            phase += 2.0 * PI * f / SAMPLE_RATE
            val env = min(1.0, t / 0.0015) * exp(-t * 58.0)
            buf[i] += sin(phase) * amp * env
        }
    }

    fun addFilteredNoise(
        buf: DoubleArray,
        start: Double,
        duration: Double,
        seed: ULong,
        amp: Double,
        attack: Double,
        release: Double,
        filter: Biquad,
    ) {
        val startIdx = max(0, (start * SAMPLE_RATE).toInt())
        val count = (duration * SAMPLE_RATE).toInt()
        val endIdx = min(buf.size, startIdx + count)
        if (endIdx <= startIdx) return
        val rng = NoiseRng(seed)
        for (i in startIdx until endIdx) {
            val t = (i - startIdx).toDouble() / SAMPLE_RATE
            val rem = duration - t
            val envIn = if (attack > 0.0) min(1.0, t / attack) else 1.0
            val envOut = if (release > 0.0) min(1.0, max(0.0, rem / release)) else 1.0
            val s = filter.process(rng.nextFloat().toDouble())
            buf[i] += s * amp * (envIn * envIn) * (envOut * envOut)
        }
    }

    fun synthesizeUi(sound: ShieldSoundEngine.UiSound): ShortArray = when (sound) {
        ShieldSoundEngine.UiSound.PRIMARY_TAP -> {
            val buf = DoubleArray((0.032 * SAMPLE_RATE).toInt())
            addTone(buf, start = 0.0, duration = 0.024, freq = 940.0, endFreq = 520.0, amp = 0.42, attack = 0.001, decay = 135.0)
            addTone(buf, start = 0.0, duration = 0.018, freq = 2180.0, endFreq = 1640.0, amp = 0.16, attack = 0.0005, decay = 210.0)
            val bp = Biquad.bandpass(freq = 1850.0, q = 1.4)
            addFilteredNoise(buf, start = 0.0, duration = 0.009, seed = 101uL, amp = 0.28, attack = 0.0005, release = 0.007, filter = bp)
            finalizePcm16(buf)
        }

        ShieldSoundEngine.UiSound.SOFT_TAP -> {
            val buf = DoubleArray((0.022 * SAMPLE_RATE).toInt())
            addTone(buf, start = 0.0, duration = 0.016, freq = 1180.0, endFreq = 760.0, amp = 0.30, attack = 0.001, decay = 190.0)
            val bp = Biquad.bandpass(freq = 2200.0, q = 1.6)
            addFilteredNoise(buf, start = 0.0, duration = 0.006, seed = 102uL, amp = 0.18, attack = 0.0005, release = 0.005, filter = bp)
            finalizePcm16(buf)
        }

        ShieldSoundEngine.UiSound.TOGGLE_ON -> {
            val buf = DoubleArray((0.068 * SAMPLE_RATE).toInt())
            addTone(buf, start = 0.0, duration = 0.032, freq = 587.3, endFreq = 640.0, amp = 0.34, attack = 0.0015, decay = 75.0)
            addTone(buf, start = 0.014, duration = 0.048, freq = 880.0, endFreq = 900.0, amp = 0.36, attack = 0.002, decay = 58.0)
            addTone(buf, start = 0.014, duration = 0.038, freq = 1760.0, amp = 0.10, attack = 0.002, decay = 85.0)
            finalizePcm16(buf)
        }

        ShieldSoundEngine.UiSound.TOGGLE_OFF -> {
            val buf = DoubleArray((0.056 * SAMPLE_RATE).toInt())
            addTone(buf, start = 0.0, duration = 0.028, freq = 659.2, endFreq = 520.0, amp = 0.30, attack = 0.0015, decay = 95.0)
            addTone(buf, start = 0.012, duration = 0.038, freq = 440.0, endFreq = 380.0, amp = 0.30, attack = 0.002, decay = 82.0)
            finalizePcm16(buf)
        }

        ShieldSoundEngine.UiSound.SHEET_OPEN -> {
            val buf = DoubleArray((0.18 * SAMPLE_RATE).toInt())
            val lp = Biquad.bandpass(freq = 920.0, q = 0.9)
            addFilteredNoise(buf, start = 0.0, duration = 0.13, seed = 203uL, amp = 0.16, attack = 0.035, release = 0.085, filter = lp)
            addTone(buf, start = 0.015, duration = 0.15, freq = 440.0, endFreq = 528.0, amp = 0.16, attack = 0.025, decay = 18.0)
            addTone(buf, start = 0.030, duration = 0.14, freq = 1056.0, amp = 0.08, attack = 0.020, decay = 22.0)
            finalizePcm16(buf)
        }

        ShieldSoundEngine.UiSound.SHEET_CLOSE -> {
            val buf = DoubleArray((0.11 * SAMPLE_RATE).toInt())
            val lp = Biquad.bandpass(freq = 680.0, q = 1.0)
            addFilteredNoise(buf, start = 0.0, duration = 0.09, seed = 204uL, amp = 0.14, attack = 0.012, release = 0.072, filter = lp)
            addTone(buf, start = 0.0, duration = 0.095, freq = 480.0, endFreq = 350.0, amp = 0.15, attack = 0.008, decay = 26.0)
            finalizePcm16(buf)
        }

        ShieldSoundEngine.UiSound.EQUIP_CHIME -> {
            val buf = DoubleArray((0.42 * SAMPLE_RATE).toInt())
            addTone(buf, start = 0.0, duration = 0.34, freq = 587.33, amp = 0.34, attack = 0.003, decay = 7.5)
            addTone(buf, start = 0.0, duration = 0.24, freq = 1174.66, amp = 0.12, attack = 0.002, decay = 12.0)
            addTone(buf, start = 0.065, duration = 0.34, freq = 880.0, amp = 0.36, attack = 0.003, decay = 6.8)
            addTone(buf, start = 0.125, duration = 0.28, freq = 1318.51, amp = 0.20, attack = 0.003, decay = 8.5)
            finalizePcm16(buf)
        }

        ShieldSoundEngine.UiSound.SUCCESS_CHIME -> {
            val buf = DoubleArray((0.36 * SAMPLE_RATE).toInt())
            addTone(buf, start = 0.0, duration = 0.24, freq = 783.99, amp = 0.30, attack = 0.003, decay = 10.5)
            addTone(buf, start = 0.075, duration = 0.28, freq = 1174.66, amp = 0.32, attack = 0.003, decay = 8.2)
            addTone(buf, start = 0.075, duration = 0.20, freq = 2349.32, amp = 0.08, attack = 0.002, decay = 14.0)
            finalizePcm16(buf)
        }
    }

    /**
     * Peak normalize, apply 3ms anti-click edge ramps, and `tanh` soft clip to signed 16-bit PCM.
     */
    fun finalizePcm16(
        samples: DoubleArray,
        applySoftLowpass: Boolean = false,
        targetPeak: Double = 0.88,
    ): ShortArray {
        val processed = samples.copyOf()
        if (applySoftLowpass) {
            val lp = Biquad.lowpass(freq = 1850.0, q = 0.707)
            for (i in processed.indices) {
                processed[i] = lp.process(processed[i])
            }
        }

        var maxAmp = 0.0
        for (s in processed) {
            val a = if (s.isFinite()) abs(s) else 0.0
            if (a > maxAmp) maxAmp = a
        }
        if (maxAmp > 1e-5) {
            val gain = targetPeak / maxAmp
            for (i in processed.indices) {
                val safe = if (processed[i].isFinite()) processed[i] else 0.0
                processed[i] = safe * gain
            }
        }

        val ramp = min(processed.size / 4, (0.003 * SAMPLE_RATE).toInt())
        if (ramp > 1) {
            for (i in 0 until ramp) {
                val g = i.toDouble() / ramp.toDouble()
                processed[i] *= g
                processed[processed.size - 1 - i] *= g
            }
        }

        val out = ShortArray(processed.size)
        for (i in processed.indices) {
            val limited = tanh(processed[i] * 1.15)
            val clamped = max(-1.0, min(1.0, if (limited.isFinite()) limited else 0.0))
            out[i] = (clamped * 32767.0).roundToInt().coerceIn(Short.MIN_VALUE.toInt(), Short.MAX_VALUE.toInt()).toShort()
        }
        return out
    }
}
