import Foundation

enum ShieldCardSounds {
    private static let sr = ShieldSoundDSP.sampleRate

    private static let motifs: [[Double]] = [
        [369.99, 554.37, 739.99], [293.66, 440, 329.63], [440, 659.25, 493.88],
        [329.63, 493.88, 659.25], [196, 293.66, 392, 587.33], [110, 164.81, 220],
        [196, 146.83, 98], [261.63, 392, 523.25, 783.99], [146.83, 220, 293.66, 440, 587.33]
    ]

    static func synthesize(level: Int, muted: Bool) -> Data {
        let raw: [Double]
        switch level {
        case 1: raw = lv1Lantern()
        case 2: raw = lv2MiFamilySpringRain()
        case 3: raw = lv3PlumFrostGuqin()
        case 4: raw = lv4CraneBells()
        case 5: raw = lv5Starlight()
        case 6: raw = lv6MountainWaterfallDrum()
        case 7: raw = lv7MoonWind()
        case 8: raw = lv8BronzeBianzhong()
        default: raw = lv9CloudChime()
        }
        let index = min(8, max(0, level - 1))
        let notes = motifs[index]
        var mix = raw.map { $0 * 0.55 }
        mix += Array(repeating: 0, count: Int(sr * 0.64))
        for (i, hz) in notes.enumerated() {
            let start = 0.04 + Double(i) * (level == 7 ? 0.24 : 0.155)
            ShieldSoundDSP.addTone(into: &mix, start: start, duration: 0.98, freq: hz,
                                   amp: 0.28, attack: level >= 7 ? 0.055 : 0.009, decay: 3.8)
            ShieldSoundDSP.addTone(into: &mix, start: start + 0.02, duration: 0.65, freq: hz * 2.004,
                                   amp: 0.07, attack: 0.012, decay: 6)
        }
        let delay = Int(sr * 0.129)
        for i in delay..<mix.count { mix[i] += mix[i - delay] * 0.18 }
        return ShieldSoundDSP.encodeWAV(mix, applySoftLowpass: muted, targetPeak: 0.76)
    }

    private static func lv1Lantern() -> [Double] {
        var buf = [Double](repeating: 0, count: Int(0.86 * sr))
        var warmth = ShieldSoundDSP.Biquad.bandpass(freq: 560, q: 0.85)
        ShieldSoundDSP.addFilteredNoise(into: &buf, start: 0.0, duration: 0.72, seed: 1101, amp: 0.20, attack: 0.08, release: 0.36, filter: &warmth)
        ShieldSoundDSP.addTone(into: &buf, start: 0.02, duration: 0.78, freq: 740.0, amp: 0.44, attack: 0.0025, decay: 4.5)
        ShieldSoundDSP.addTone(into: &buf, start: 0.02, duration: 0.50, freq: 1496.0, amp: 0.18, attack: 0.002, decay: 7.5)
        ShieldSoundDSP.addTone(into: &buf, start: 0.02, duration: 0.30, freq: 2260.0, amp: 0.08, attack: 0.0015, decay: 12.0)
        var crack = ShieldSoundDSP.Biquad.bandpass(freq: 2900, q: 2.0)
        ShieldSoundDSP.addFilteredNoise(into: &buf, start: 0.24, duration: 0.015, seed: 1102, amp: 0.26, attack: 0.001, release: 0.011, filter: &crack)
        ShieldSoundDSP.addFilteredNoise(into: &buf, start: 0.44, duration: 0.012, seed: 1103, amp: 0.18, attack: 0.001, release: 0.009, filter: &crack)
        return buf
    }

    private static func lv2MiFamilySpringRain() -> [Double] {
        var buf = [Double](repeating: 0, count: Int(1.15 * sr))
        var rainHi = ShieldSoundDSP.Biquad.bandpass(freq: 2700, q: 0.62)
        var rainMid = ShieldSoundDSP.Biquad.bandpass(freq: 1180, q: 0.72)
        ShieldSoundDSP.addFilteredNoise(into: &buf, start: 0.0, duration: 1.12, seed: 2201, amp: 0.56, attack: 0.14, release: 0.44, filter: &rainHi)
        ShieldSoundDSP.addFilteredNoise(into: &buf, start: 0.02, duration: 1.06, seed: 2202, amp: 0.34, attack: 0.16, release: 0.42, filter: &rainMid)
        ShieldSoundDSP.addDroplet(into: &buf, start: 0.10, startFreq: 740, endFreq: 1580, duration: 0.050, amp: 0.52)
        ShieldSoundDSP.addDroplet(into: &buf, start: 0.31, startFreq: 1060, endFreq: 1980, duration: 0.042, amp: 0.44)
        ShieldSoundDSP.addDroplet(into: &buf, start: 0.55, startFreq: 620, endFreq: 1340, duration: 0.054, amp: 0.48)
        ShieldSoundDSP.addDroplet(into: &buf, start: 0.79, startFreq: 880, endFreq: 1740, duration: 0.044, amp: 0.36)
        ShieldSoundDSP.addTone(into: &buf, start: 0.12, duration: 0.76, freq: 587.33, amp: 0.14, attack: 0.018, decay: 4.2)
        ShieldSoundDSP.addTone(into: &buf, start: 0.34, duration: 0.68, freq: 880.0, amp: 0.11, attack: 0.018, decay: 4.8)
        return buf
    }

    private static func lv3PlumFrostGuqin() -> [Double] {
        var buf = [Double](repeating: 0, count: Int(0.96 * sr))
        var breeze = ShieldSoundDSP.Biquad.bandpass(freq: 1800, q: 1.4)
        ShieldSoundDSP.addFilteredNoise(into: &buf, start: 0.0, duration: 0.84, seed: 3301, amp: 0.24, attack: 0.14, release: 0.42, filter: &breeze)
        ShieldSoundDSP.addTone(into: &buf, start: 0.03, duration: 0.78, freq: 880.0, amp: 0.36, attack: 0.002, decay: 4.4)
        ShieldSoundDSP.addTone(into: &buf, start: 0.03, duration: 0.48, freq: 1760.0, amp: 0.14, attack: 0.0015, decay: 8.0)
        ShieldSoundDSP.addTone(into: &buf, start: 0.19, duration: 0.70, freq: 1318.51, amp: 0.32, attack: 0.002, decay: 4.8)
        ShieldSoundDSP.addTone(into: &buf, start: 0.19, duration: 0.40, freq: 2637.02, amp: 0.10, attack: 0.0015, decay: 10.0)
        return buf
    }

    private static func lv4CraneBells() -> [Double] {
        var buf = [Double](repeating: 0, count: Int(0.92 * sr))
        var breeze = ShieldSoundDSP.Biquad.bandpass(freq: 1450, q: 0.82)
        ShieldSoundDSP.addFilteredNoise(into: &buf, start: 0, duration: 0.82, seed: 4401, amp: 0.22, attack: 0.15, release: 0.36, filter: &breeze)
        ShieldSoundDSP.addTone(into: &buf, start: 0.04, duration: 0.82, freq: 659.25, amp: 0.38, attack: 0.003, decay: 4.2)
        ShieldSoundDSP.addTone(into: &buf, start: 0.04, duration: 0.52, freq: 1318.51, amp: 0.15, attack: 0.002, decay: 7.2)
        ShieldSoundDSP.addTone(into: &buf, start: 0.14, duration: 0.72, freq: 987.77, amp: 0.34, attack: 0.003, decay: 4.5)
        ShieldSoundDSP.addTone(into: &buf, start: 0.14, duration: 0.42, freq: 1975.53, amp: 0.11, attack: 0.002, decay: 8.5)
        return buf
    }

    private static func lv5Starlight() -> [Double] {
        var buf = [Double](repeating: 0, count: Int(1.04 * sr))
        ShieldSoundDSP.addTone(into: &buf, start: 0.0, duration: 0.98, freq: 196.0, amp: 0.34, attack: 0.05, decay: 3.0)
        ShieldSoundDSP.addTone(into: &buf, start: 0.02, duration: 0.92, freq: 293.66, amp: 0.24, attack: 0.05, decay: 3.4)
        let stars: [(Double, Double, Double)] = [
            (0.06, 1567.98, 0.20),
            (0.16, 1760.00, 0.22),
            (0.26, 2093.00, 0.20),
            (0.37, 2349.32, 0.18),
            (0.49, 2637.02, 0.15),
            (0.62, 3135.96, 0.11),
        ]
        for (t, f, a) in stars {
            ShieldSoundDSP.addTone(into: &buf, start: t, duration: 0.36, freq: f, amp: a, attack: 0.004, decay: 8.5)
        }
        return buf
    }

    private static func lv6MountainWaterfallDrum() -> [Double] {
        var buf = [Double](repeating: 0, count: Int(1.02 * sr))
        var falls = ShieldSoundDSP.Biquad.bandpass(freq: 820, q: 0.62)
        ShieldSoundDSP.addFilteredNoise(into: &buf, start: 0.0, duration: 0.96, seed: 6601, amp: 0.34, attack: 0.14, release: 0.42, filter: &falls)
        ShieldSoundDSP.addTone(into: &buf, start: 0.01, duration: 0.56, freq: 112, endFreq: 60, amp: 0.54, attack: 0.004, decay: 6.2)
        ShieldSoundDSP.addTone(into: &buf, start: 0.04, duration: 0.88, freq: 220.0, amp: 0.30, attack: 0.008, decay: 3.8)
        ShieldSoundDSP.addTone(into: &buf, start: 0.04, duration: 0.76, freq: 329.63, amp: 0.22, attack: 0.010, decay: 4.5)
        return buf
    }

    private static func lv7MoonWind() -> [Double] {
        var buf = [Double](repeating: 0, count: Int(1.10 * sr))
        var wave = ShieldSoundDSP.Biquad.lowpass(freq: 580, q: 0.80)
        ShieldSoundDSP.addFilteredNoise(into: &buf, start: 0.0, duration: 1.06, seed: 7701, amp: 0.46, attack: 0.22, release: 0.46, filter: &wave)
        ShieldSoundDSP.addTone(
            into: &buf, start: 0.08, duration: 0.48, freq: 440.0, endFreq: 432.0,
            amp: 0.30, attack: 0.04, decay: 4.0, vibratoHz: 5.2, vibratoDepth: 0.008
        )
        ShieldSoundDSP.addTone(
            into: &buf, start: 0.30, duration: 0.72, freq: 392.0, endFreq: 388.0,
            amp: 0.34, attack: 0.035, decay: 3.4, vibratoHz: 4.8, vibratoDepth: 0.009
        )
        ShieldSoundDSP.addTone(into: &buf, start: 0.30, duration: 0.50, freq: 784.0, amp: 0.11, attack: 0.030, decay: 5.8)
        return buf
    }

    private static func lv8BronzeBianzhong() -> [Double] {
        var buf = [Double](repeating: 0, count: Int(1.06 * sr))
        ShieldSoundDSP.addTone(into: &buf, start: 0.01, duration: 0.96, freq: 261.63, amp: 0.38, attack: 0.003, decay: 3.4)
        ShieldSoundDSP.addTone(into: &buf, start: 0.01, duration: 0.66, freq: 523.25, amp: 0.18, attack: 0.002, decay: 5.4)
        ShieldSoundDSP.addTone(into: &buf, start: 0.01, duration: 0.44, freq: 779.6, amp: 0.10, attack: 0.002, decay: 8.0)
        ShieldSoundDSP.addTone(into: &buf, start: 0.16, duration: 0.84, freq: 392.0, amp: 0.36, attack: 0.003, decay: 3.6)
        ShieldSoundDSP.addTone(into: &buf, start: 0.16, duration: 0.56, freq: 784.0, amp: 0.16, attack: 0.002, decay: 5.8)
        ShieldSoundDSP.addTone(into: &buf, start: 0.32, duration: 0.68, freq: 523.25, amp: 0.24, attack: 0.003, decay: 4.2)
        return buf
    }

    private static func lv9CloudChime() -> [Double] {
        var buf = [Double](repeating: 0, count: Int(1.10 * sr))
        var sky = ShieldSoundDSP.Biquad.bandpass(freq: 2250, q: 1.1)
        ShieldSoundDSP.addFilteredNoise(into: &buf, start: 0.0, duration: 0.84, seed: 9901, amp: 0.18, attack: 0.16, release: 0.44, filter: &sky)
        ShieldSoundDSP.addTone(into: &buf, start: 0.01, duration: 0.98, freq: 587.33, amp: 0.34, attack: 0.003, decay: 3.4)
        ShieldSoundDSP.addTone(into: &buf, start: 0.12, duration: 0.90, freq: 880.0, amp: 0.36, attack: 0.003, decay: 3.5)
        ShieldSoundDSP.addTone(into: &buf, start: 0.24, duration: 0.82, freq: 1174.66, amp: 0.34, attack: 0.003, decay: 3.6)
        ShieldSoundDSP.addTone(into: &buf, start: 0.36, duration: 0.68, freq: 1318.51, amp: 0.22, attack: 0.004, decay: 4.2)
        ShieldSoundDSP.addTone(into: &buf, start: 0.24, duration: 0.52, freq: 2349.32, amp: 0.11, attack: 0.002, decay: 6.5)
        return buf
    }
}
