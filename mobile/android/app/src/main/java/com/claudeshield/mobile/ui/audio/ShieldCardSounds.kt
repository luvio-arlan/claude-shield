package com.claudeshield.mobile.ui.audio

/**
 * 宋韵九品卡册 · 专属微声景合成器 (Pure Math 16-bit PCM · 0 Audio Assets).
 * 1:1 port of macOS `ShieldCardSounds.swift`:
 *   LV.1 定窑月白 · 温润瓷叩 + 暖烛微声       LV.2 米家烟雨 · 江南细雨 + 檐下滴水珠
 *   LV.3 孤山疏影 · 寒风拂枝 + 古琴清泛音     LV.4 汝窑天青 · 冰裂开片 + 天青玉磬
 *   LV.5 建窑曜变 · 星穹深鸣 + 琉璃星辉       LV.6 溪山行旅 · 远谷沉鼓 + 飞瀑水雾
 *   LV.7 赤壁夜游 · 大江轻浪 + 孤舟古韵       LV.8 千里青绿 · 宋韵编钟双音和鸣
 *   LV.9 瑞鹤晴空 · 晴空金磬三音清朗和鸣
 */
object ShieldCardSounds {

    private const val SR = ShieldSoundDsp.SAMPLE_RATE

    fun synthesize(level: Int, muted: Boolean): ShortArray {
        val raw = when (level) {
            1 -> lv1DingPorcelainCandle()
            2 -> lv2MiFamilySpringRain()
            3 -> lv3PlumFrostGuqin()
            4 -> lv4RuCeladonCrackle()
            5 -> lv5YohenStarlight()
            6 -> lv6MountainWaterfallDrum()
            7 -> lv7RedCliffRiver()
            8 -> lv8BronzeBianzhong()
            else -> lv9AuspiciousCraneChime()
        }
        return ShieldSoundDsp.finalizePcm16(raw, applySoftLowpass = muted)
    }

    // LV.1 秉烛巡夜 · 定窑月白: warm porcelain rim tap + gentle hearth air
    private fun lv1DingPorcelainCandle(): DoubleArray {
        val buf = DoubleArray((0.86 * SR).toInt())
        val warmth = ShieldSoundDsp.Biquad.bandpass(freq = 560.0, q = 0.85)
        ShieldSoundDsp.addFilteredNoise(buf, start = 0.0, duration = 0.72, seed = 1101uL, amp = 0.20, attack = 0.08, release = 0.36, filter = warmth)
        ShieldSoundDsp.addTone(buf, start = 0.02, duration = 0.78, freq = 740.0, amp = 0.44, attack = 0.0025, decay = 4.5)
        ShieldSoundDsp.addTone(buf, start = 0.02, duration = 0.50, freq = 1496.0, amp = 0.18, attack = 0.002, decay = 7.5)
        ShieldSoundDsp.addTone(buf, start = 0.02, duration = 0.30, freq = 2260.0, amp = 0.08, attack = 0.0015, decay = 12.0)
        val crack = ShieldSoundDsp.Biquad.bandpass(freq = 2900.0, q = 2.0)
        ShieldSoundDsp.addFilteredNoise(buf, start = 0.24, duration = 0.015, seed = 1102uL, amp = 0.26, attack = 0.001, release = 0.011, filter = crack)
        ShieldSoundDsp.addFilteredNoise(buf, start = 0.44, duration = 0.012, seed = 1103uL, amp = 0.18, attack = 0.001, release = 0.009, filter = crack)
        return buf
    }

    // LV.2 听雨司更 · 米家烟雨: lush misty Jiangnan spring rain + 4 vivid roof-eave raindrops
    private fun lv2MiFamilySpringRain(): DoubleArray {
        val buf = DoubleArray((1.15 * SR).toInt())
        val rainHi = ShieldSoundDsp.Biquad.bandpass(freq = 2700.0, q = 0.62)
        val rainMid = ShieldSoundDsp.Biquad.bandpass(freq = 1180.0, q = 0.72)
        ShieldSoundDsp.addFilteredNoise(buf, start = 0.0, duration = 1.12, seed = 2201uL, amp = 0.56, attack = 0.14, release = 0.44, filter = rainHi)
        ShieldSoundDsp.addFilteredNoise(buf, start = 0.02, duration = 1.06, seed = 2202uL, amp = 0.34, attack = 0.16, release = 0.42, filter = rainMid)
        ShieldSoundDsp.addDroplet(buf, start = 0.10, startFreq = 740.0, endFreq = 1580.0, duration = 0.050, amp = 0.52)
        ShieldSoundDsp.addDroplet(buf, start = 0.31, startFreq = 1060.0, endFreq = 1980.0, duration = 0.042, amp = 0.44)
        ShieldSoundDsp.addDroplet(buf, start = 0.55, startFreq = 620.0, endFreq = 1340.0, duration = 0.054, amp = 0.48)
        ShieldSoundDsp.addDroplet(buf, start = 0.79, startFreq = 880.0, endFreq = 1740.0, duration = 0.044, amp = 0.36)
        ShieldSoundDsp.addTone(buf, start = 0.12, duration = 0.76, freq = 587.33, amp = 0.14, attack = 0.018, decay = 4.2)
        ShieldSoundDsp.addTone(buf, start = 0.34, duration = 0.68, freq = 880.0, amp = 0.11, attack = 0.018, decay = 4.8)
        return buf
    }

    // LV.3 寒梅守岁 · 孤山疏影: crisp winter silk breeze + crystalline guqin harmonic
    private fun lv3PlumFrostGuqin(): DoubleArray {
        val buf = DoubleArray((0.96 * SR).toInt())
        val breeze = ShieldSoundDsp.Biquad.bandpass(freq = 1800.0, q = 1.4)
        ShieldSoundDsp.addFilteredNoise(buf, start = 0.0, duration = 0.84, seed = 3301uL, amp = 0.24, attack = 0.14, release = 0.42, filter = breeze)
        ShieldSoundDsp.addTone(buf, start = 0.03, duration = 0.78, freq = 880.0, amp = 0.36, attack = 0.002, decay = 4.4)
        ShieldSoundDsp.addTone(buf, start = 0.03, duration = 0.48, freq = 1760.0, amp = 0.14, attack = 0.0015, decay = 8.0)
        ShieldSoundDsp.addTone(buf, start = 0.19, duration = 0.70, freq = 1318.51, amp = 0.32, attack = 0.002, decay = 4.8)
        ShieldSoundDsp.addTone(buf, start = 0.19, duration = 0.40, freq = 2637.02, amp = 0.10, attack = 0.0015, decay = 10.0)
        return buf
    }

    // LV.4 天青执盾 · 汝窑天青: delicate glaze ice-crackle + luminous celadon fifth
    private fun lv4RuCeladonCrackle(): DoubleArray {
        val buf = DoubleArray((0.92 * SR).toInt())
        ShieldSoundDsp.addTone(buf, start = 0.015, duration = 0.032, freq = 3240.0, endFreq = 3060.0, amp = 0.28, attack = 0.0005, decay = 105.0)
        ShieldSoundDsp.addTone(buf, start = 0.075, duration = 0.028, freq = 4180.0, endFreq = 3940.0, amp = 0.24, attack = 0.0005, decay = 120.0)
        ShieldSoundDsp.addTone(buf, start = 0.135, duration = 0.024, freq = 3680.0, endFreq = 3480.0, amp = 0.18, attack = 0.0005, decay = 130.0)
        ShieldSoundDsp.addTone(buf, start = 0.04, duration = 0.82, freq = 659.25, amp = 0.38, attack = 0.003, decay = 4.2)
        ShieldSoundDsp.addTone(buf, start = 0.04, duration = 0.52, freq = 1318.51, amp = 0.15, attack = 0.002, decay = 7.2)
        ShieldSoundDsp.addTone(buf, start = 0.14, duration = 0.72, freq = 987.77, amp = 0.34, attack = 0.003, decay = 4.5)
        ShieldSoundDsp.addTone(buf, start = 0.14, duration = 0.42, freq = 1975.53, amp = 0.11, attack = 0.002, decay = 8.5)
        return buf
    }

    // LV.5 曜变观星 · 建窑曜变: deep velvet obsidian bowl drone + cascading glass starlight glints
    private fun lv5YohenStarlight(): DoubleArray {
        val buf = DoubleArray((1.04 * SR).toInt())
        ShieldSoundDsp.addTone(buf, start = 0.0, duration = 0.98, freq = 196.0, amp = 0.34, attack = 0.05, decay = 3.0)
        ShieldSoundDsp.addTone(buf, start = 0.02, duration = 0.92, freq = 293.66, amp = 0.24, attack = 0.05, decay = 3.4)
        val stars = listOf(
            Triple(0.06, 1567.98, 0.20),
            Triple(0.16, 1760.00, 0.22),
            Triple(0.26, 2093.00, 0.20),
            Triple(0.37, 2349.32, 0.18),
            Triple(0.49, 2637.02, 0.15),
            Triple(0.62, 3135.96, 0.11),
        )
        for ((t, f, a) in stars) {
            ShieldSoundDsp.addTone(buf, start = t, duration = 0.36, freq = f, amp = a, attack = 0.004, decay = 8.5)
        }
        return buf
    }

    // LV.6 千仞镇岳 · 溪山行旅: dignified valley drum pulse + distant waterfall mist + bronze bedrock
    private fun lv6MountainWaterfallDrum(): DoubleArray {
        val buf = DoubleArray((1.02 * SR).toInt())
        val falls = ShieldSoundDsp.Biquad.bandpass(freq = 820.0, q = 0.62)
        ShieldSoundDsp.addFilteredNoise(buf, start = 0.0, duration = 0.96, seed = 6601uL, amp = 0.34, attack = 0.14, release = 0.42, filter = falls)
        ShieldSoundDsp.addTone(buf, start = 0.01, duration = 0.56, freq = 112.0, endFreq = 60.0, amp = 0.54, attack = 0.004, decay = 6.2)
        ShieldSoundDsp.addTone(buf, start = 0.04, duration = 0.88, freq = 220.0, amp = 0.30, attack = 0.008, decay = 3.8)
        ShieldSoundDsp.addTone(buf, start = 0.04, duration = 0.76, freq = 329.63, amp = 0.22, attack = 0.010, decay = 4.5)
        return buf
    }

    // LV.7 赤壁横江 · 赤壁夜游: gentle night river wave swell + soulful ancient xiao/guqin sigh
    private fun lv7RedCliffRiver(): DoubleArray {
        val buf = DoubleArray((1.10 * SR).toInt())
        val wave = ShieldSoundDsp.Biquad.lowpass(freq = 580.0, q = 0.80)
        ShieldSoundDsp.addFilteredNoise(buf, start = 0.0, duration = 1.06, seed = 7701uL, amp = 0.46, attack = 0.22, release = 0.46, filter = wave)
        ShieldSoundDsp.addTone(
            buf,
            start = 0.08,
            duration = 0.48,
            freq = 440.0,
            endFreq = 432.0,
            amp = 0.30,
            attack = 0.04,
            decay = 4.0,
            vibratoHz = 5.2,
            vibratoDepth = 0.008,
        )
        ShieldSoundDsp.addTone(
            buf,
            start = 0.30,
            duration = 0.72,
            freq = 392.0,
            endFreq = 388.0,
            amp = 0.34,
            attack = 0.035,
            decay = 3.4,
            vibratoHz = 4.8,
            vibratoDepth = 0.009,
        )
        ShieldSoundDsp.addTone(buf, start = 0.30, duration = 0.50, freq = 784.0, amp = 0.11, attack = 0.030, decay = 5.8)
        return buf
    }

    // LV.8 坐镇江山 · 千里青绿: regal Song bianzhong bronze bells (1 : 2.0 : 2.98 bronze partials)
    private fun lv8BronzeBianzhong(): DoubleArray {
        val buf = DoubleArray((1.06 * SR).toInt())
        ShieldSoundDsp.addTone(buf, start = 0.01, duration = 0.96, freq = 261.63, amp = 0.38, attack = 0.003, decay = 3.4)
        ShieldSoundDsp.addTone(buf, start = 0.01, duration = 0.66, freq = 523.25, amp = 0.18, attack = 0.002, decay = 5.4)
        ShieldSoundDsp.addTone(buf, start = 0.01, duration = 0.44, freq = 779.6, amp = 0.10, attack = 0.002, decay = 8.0)
        ShieldSoundDsp.addTone(buf, start = 0.16, duration = 0.84, freq = 392.0, amp = 0.36, attack = 0.003, decay = 3.6)
        ShieldSoundDsp.addTone(buf, start = 0.16, duration = 0.56, freq = 784.0, amp = 0.16, attack = 0.002, decay = 5.8)
        ShieldSoundDsp.addTone(buf, start = 0.32, duration = 0.68, freq = 523.25, amp = 0.24, attack = 0.003, decay = 4.2)
        return buf
    }

    // LV.9 海晏河清 · 瑞鹤晴空: luminous golden temple chime rising triad + serene sky shimmer
    private fun lv9AuspiciousCraneChime(): DoubleArray {
        val buf = DoubleArray((1.10 * SR).toInt())
        val sky = ShieldSoundDsp.Biquad.bandpass(freq = 2250.0, q = 1.1)
        ShieldSoundDsp.addFilteredNoise(buf, start = 0.0, duration = 0.84, seed = 9901uL, amp = 0.18, attack = 0.16, release = 0.44, filter = sky)
        ShieldSoundDsp.addTone(buf, start = 0.01, duration = 0.98, freq = 587.33, amp = 0.34, attack = 0.003, decay = 3.4)
        ShieldSoundDsp.addTone(buf, start = 0.12, duration = 0.90, freq = 880.0, amp = 0.36, attack = 0.003, decay = 3.5)
        ShieldSoundDsp.addTone(buf, start = 0.24, duration = 0.82, freq = 1174.66, amp = 0.34, attack = 0.003, decay = 3.6)
        ShieldSoundDsp.addTone(buf, start = 0.36, duration = 0.68, freq = 1318.51, amp = 0.22, attack = 0.004, decay = 4.2)
        ShieldSoundDsp.addTone(buf, start = 0.24, duration = 0.52, freq = 2349.32, amp = 0.11, attack = 0.002, decay = 6.5)
        return buf
    }
}
