import Cocoa
import Foundation

// MARK: - Zero-Asset Procedural Acoustic Engine (0% Idle CPU · 0 KB Idle RAM)
//
// Synthesizes crisp 44.1 kHz 16-bit mono WAV clips on demand (<1ms) and plays via native NSSound
// so CoreAudio sleeps immediately after each clip (no resident AVAudioEngine, no audio files in bundle).

@MainActor
final class ShieldSoundEngine: NSObject, ObservableObject, NSSoundDelegate {
    static let shared = ShieldSoundEngine()
    private static let enabledKey = "uiSoundEffectsEnabled"

    enum UISound: String {
        case primaryTap
        case softTap
        case toggleOn
        case toggleOff
        case sheetOpen
        case sheetClose
        case equipChime
        case successChime
    }

    @Published var isEnabled: Bool {
        didSet {
            UserDefaults.standard.set(isEnabled, forKey: Self.enabledKey)
            if !isEnabled {
                stopCardSound()
                purgeCache()
            }
        }
    }

    private var wavCache: [String: Data] = [:]
    private var activeUISounds: [NSSound] = []
    private var activeCardSound: NSSound?
    private var lastTapAt: CFAbsoluteTime = 0

    private override init() {
        if UserDefaults.standard.object(forKey: Self.enabledKey) == nil {
            self.isEnabled = true
        } else {
            self.isEnabled = UserDefaults.standard.bool(forKey: Self.enabledKey)
        }
        super.init()
    }

    func toggleEnabled() {
        let next = !isEnabled
        isEnabled = next
        if next {
            play(.successChime)
        }
    }

    /// Release all synthesized WAV buffers when Console/Popover hides so resident memory stays 0 KB.
    func purgeCache() {
        wavCache.removeAll(keepingCapacity: false)
    }

    func stopCardSound() {
        activeCardSound?.stop()
        activeCardSound = nil
    }

    func play(_ sound: UISound) {
        guard isEnabled, !ShieldSnapshot.isRendering else { return }
        let now = CFAbsoluteTimeGetCurrent()
        if (sound == .primaryTap || sound == .softTap), now - lastTapAt < 0.024 {
            return
        }
        lastTapAt = now

        let key = "ui.\(sound.rawValue)"
        let data = cachedWAV(key: key) { ShieldSoundDSP.synthesizeUI(sound) }
        guard let ns = NSSound(data: data) else { return }
        ns.delegate = self
        ns.volume = Self.uiVolume(for: sound)
        activeUISounds.append(ns)
        if activeUISounds.count > 4 {
            let oldest = activeUISounds.removeFirst()
            oldest.stop()
        }
        ns.play()
    }

    /// Play the bespoke Song-Dynasty acoustic signature for Guardian Pass LV.1..LV.9.
    /// Interrupts any prior card preview cleanly so rapid gallery browsing never overlaps or clips.
    func playCardSignature(level: Int, unlocked: Bool) {
        guard isEnabled, !ShieldSnapshot.isRendering else { return }
        let clamped = max(1, min(9, level))
        stopCardSound()

        let key = "card.\(clamped).\(unlocked ? "u" : "l")"
        let data = cachedWAV(key: key) {
            ShieldCardSounds.synthesize(level: clamped, muted: !unlocked)
        }
        guard let ns = NSSound(data: data) else { return }
        ns.delegate = self
        ns.volume = unlocked ? 1.0 : 0.68
        activeCardSound = ns
        ns.play()
    }

    func playHook(_ kind: ShieldUISoundKind) {
        switch kind {
        case .primaryTap: play(.primaryTap)
        case .softTap: play(.softTap)
        case .toggleOn: play(.toggleOn)
        case .toggleOff: play(.toggleOff)
        }
    }

    nonisolated func sound(_ sound: NSSound, didFinishPlaying flag: Bool) {
        Task { @MainActor [weak self] in
            guard let self else { return }
            self.activeUISounds.removeAll { $0 === sound }
            if self.activeCardSound === sound {
                self.activeCardSound = nil
            }
        }
    }

    private func cachedWAV(key: String, builder: () -> Data) -> Data {
        if let hit = wavCache[key] { return hit }
        // Hard cap cache at 16 clips (< 650 KB worst case)
        if wavCache.count >= 16, let firstKey = wavCache.keys.first {
            wavCache.removeValue(forKey: firstKey)
        }
        let built = builder()
        wavCache[key] = built
        return built
    }

    private static func uiVolume(for sound: UISound) -> Float {
        switch sound {
        case .primaryTap: return 0.78
        case .softTap: return 0.56
        case .toggleOn: return 0.84
        case .toggleOff: return 0.72
        case .sheetOpen: return 0.66
        case .sheetClose: return 0.56
        case .equipChime: return 0.96
        case .successChime: return 0.90
        }
    }
}

// MARK: - Lightweight Pure-Swift DSP Primitives & UI Micro-Sounds

enum ShieldSoundDSP {
    static let sampleRate: Double = 44_100.0

    struct NoiseRNG {
        private var state: UInt64
        init(seed: UInt64) { self.state = seed == 0 ? 0x9E3779B97F4A7C15 : seed }
        mutating func nextFloat() -> Float {
            state ^= state >> 12
            state ^= state << 25
            state ^= state >> 27
            let v = state &* 2685821657736338717
            let norm = Double(v >> 11) * (1.0 / Double(1 << 53))
            return Float(norm * 2.0 - 1.0)
        }
    }

    struct Biquad {
        private let b0, b1, b2, a1, a2: Double
        private var x1 = 0.0, x2 = 0.0, y1 = 0.0, y2 = 0.0

        static func bandpass(freq: Double, q: Double) -> Biquad {
            let w0 = 2.0 * .pi * freq / sampleRate
            let alpha = sin(w0) / (2.0 * max(0.2, q))
            let a0 = 1.0 + alpha
            return Biquad(
                b0: alpha / a0,
                b1: 0.0,
                b2: -alpha / a0,
                a1: (-2.0 * cos(w0)) / a0,
                a2: (1.0 - alpha) / a0
            )
        }

        static func lowpass(freq: Double, q: Double = 0.707) -> Biquad {
            let w0 = 2.0 * .pi * freq / sampleRate
            let cosw = cos(w0)
            let alpha = sin(w0) / (2.0 * max(0.2, q))
            let a0 = 1.0 + alpha
            return Biquad(
                b0: ((1.0 - cosw) * 0.5) / a0,
                b1: (1.0 - cosw) / a0,
                b2: ((1.0 - cosw) * 0.5) / a0,
                a1: (-2.0 * cosw) / a0,
                a2: (1.0 - alpha) / a0
            )
        }

        static func highpass(freq: Double, q: Double = 0.707) -> Biquad {
            let w0 = 2.0 * .pi * freq / sampleRate
            let cosw = cos(w0)
            let alpha = sin(w0) / (2.0 * max(0.2, q))
            let a0 = 1.0 + alpha
            return Biquad(
                b0: ((1.0 + cosw) * 0.5) / a0,
                b1: -(1.0 + cosw) / a0,
                b2: ((1.0 + cosw) * 0.5) / a0,
                a1: (-2.0 * cosw) / a0,
                a2: (1.0 - alpha) / a0
            )
        }

        mutating func process(_ x: Double) -> Double {
            let y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2
            x2 = x1; x1 = x
            y2 = y1; y1 = y
            return y
        }
    }

    static func addTone(
        into buf: inout [Double],
        start: Double,
        duration: Double,
        freq: Double,
        endFreq: Double? = nil,
        amp: Double,
        attack: Double = 0.003,
        decay: Double = 8.0,
        vibratoHz: Double = 0,
        vibratoDepth: Double = 0
    ) {
        let startIdx = max(0, Int(start * sampleRate))
        let count = Int(duration * sampleRate)
        let endIdx = min(buf.count, startIdx + count)
        guard endIdx > startIdx else { return }
        let fEnd = endFreq ?? freq
        var phase = 0.0
        for i in startIdx..<endIdx {
            let t = Double(i - startIdx) / sampleRate
            let u = t / max(0.001, duration)
            var f = freq + (fEnd - freq) * u
            if vibratoHz > 0 {
                f *= 1.0 + vibratoDepth * sin(2.0 * .pi * vibratoHz * t)
            }
            phase += 2.0 * .pi * f / sampleRate
            let envIn = attack > 0 ? min(1.0, t / attack) : 1.0
            let envOut = exp(-decay * t) * (1.0 - pow(u, 6.0))
            buf[i] += sin(phase) * amp * envIn * envOut
        }
    }

    /// Minnaert bubble physics water droplet: sharp resonant upward frequency chirp (hyper-realistic rain drop).
    static func addDroplet(
        into buf: inout [Double],
        start: Double,
        startFreq: Double,
        endFreq: Double,
        duration: Double = 0.042,
        amp: Double = 0.24
    ) {
        let startIdx = max(0, Int(start * sampleRate))
        let count = Int(duration * sampleRate)
        let endIdx = min(buf.count, startIdx + count)
        guard endIdx > startIdx else { return }
        var phase = 0.0
        for i in startIdx..<endIdx {
            let t = Double(i - startIdx) / sampleRate
            let u = t / max(0.001, duration)
            let f = startFreq * pow(endFreq / max(1.0, startFreq), pow(u, 0.72))
            phase += 2.0 * .pi * f / sampleRate
            let env = min(1.0, t / 0.0015) * exp(-t * 58.0)
            buf[i] += sin(phase) * amp * env
        }
    }

    static func addFilteredNoise(
        into buf: inout [Double],
        start: Double,
        duration: Double,
        seed: UInt64,
        amp: Double,
        attack: Double,
        release: Double,
        filter: inout Biquad
    ) {
        let startIdx = max(0, Int(start * sampleRate))
        let count = Int(duration * sampleRate)
        let endIdx = min(buf.count, startIdx + count)
        guard endIdx > startIdx else { return }
        var rng = NoiseRNG(seed: seed)
        for i in startIdx..<endIdx {
            let t = Double(i - startIdx) / sampleRate
            let rem = duration - t
            let envIn = attack > 0 ? min(1.0, t / attack) : 1.0
            let envOut = release > 0 ? min(1.0, max(0.0, rem / release)) : 1.0
            let s = filter.process(Double(rng.nextFloat()))
            buf[i] += s * amp * (envIn * envIn) * (envOut * envOut)
        }
    }

    static func synthesizeUI(_ sound: ShieldSoundEngine.UISound) -> Data {
        switch sound {
        case .primaryTap:
            var buf = [Double](repeating: 0, count: Int(0.032 * sampleRate))
            addTone(into: &buf, start: 0, duration: 0.024, freq: 940, endFreq: 520, amp: 0.42, attack: 0.001, decay: 135)
            addTone(into: &buf, start: 0, duration: 0.018, freq: 2180, endFreq: 1640, amp: 0.16, attack: 0.0005, decay: 210)
            var bp = Biquad.bandpass(freq: 1850, q: 1.4)
            addFilteredNoise(into: &buf, start: 0, duration: 0.009, seed: 101, amp: 0.28, attack: 0.0005, release: 0.007, filter: &bp)
            return encodeWAV(buf)

        case .softTap:
            var buf = [Double](repeating: 0, count: Int(0.022 * sampleRate))
            addTone(into: &buf, start: 0, duration: 0.016, freq: 1180, endFreq: 760, amp: 0.30, attack: 0.001, decay: 190)
            var bp = Biquad.bandpass(freq: 2200, q: 1.6)
            addFilteredNoise(into: &buf, start: 0, duration: 0.006, seed: 102, amp: 0.18, attack: 0.0005, release: 0.005, filter: &bp)
            return encodeWAV(buf)

        case .toggleOn:
            var buf = [Double](repeating: 0, count: Int(0.068 * sampleRate))
            addTone(into: &buf, start: 0.0, duration: 0.032, freq: 587.3, endFreq: 640, amp: 0.34, attack: 0.0015, decay: 75)
            addTone(into: &buf, start: 0.014, duration: 0.048, freq: 880.0, endFreq: 900, amp: 0.36, attack: 0.002, decay: 58)
            addTone(into: &buf, start: 0.014, duration: 0.038, freq: 1760.0, amp: 0.10, attack: 0.002, decay: 85)
            return encodeWAV(buf)

        case .toggleOff:
            var buf = [Double](repeating: 0, count: Int(0.056 * sampleRate))
            addTone(into: &buf, start: 0.0, duration: 0.028, freq: 659.2, endFreq: 520, amp: 0.30, attack: 0.0015, decay: 95)
            addTone(into: &buf, start: 0.012, duration: 0.038, freq: 440.0, endFreq: 380, amp: 0.30, attack: 0.002, decay: 82)
            return encodeWAV(buf)

        case .sheetOpen:
            var buf = [Double](repeating: 0, count: Int(0.18 * sampleRate))
            var lp = Biquad.bandpass(freq: 920, q: 0.9)
            addFilteredNoise(into: &buf, start: 0.0, duration: 0.13, seed: 203, amp: 0.16, attack: 0.035, release: 0.085, filter: &lp)
            addTone(into: &buf, start: 0.015, duration: 0.15, freq: 440, endFreq: 528, amp: 0.16, attack: 0.025, decay: 18)
            addTone(into: &buf, start: 0.030, duration: 0.14, freq: 1056, amp: 0.08, attack: 0.020, decay: 22)
            return encodeWAV(buf)

        case .sheetClose:
            var buf = [Double](repeating: 0, count: Int(0.11 * sampleRate))
            var lp = Biquad.bandpass(freq: 680, q: 1.0)
            addFilteredNoise(into: &buf, start: 0.0, duration: 0.09, seed: 204, amp: 0.14, attack: 0.012, release: 0.072, filter: &lp)
            addTone(into: &buf, start: 0.0, duration: 0.095, freq: 480, endFreq: 350, amp: 0.15, attack: 0.008, decay: 26)
            return encodeWAV(buf)

        case .equipChime:
            var buf = [Double](repeating: 0, count: Int(0.42 * sampleRate))
            addTone(into: &buf, start: 0.0, duration: 0.34, freq: 587.33, amp: 0.34, attack: 0.003, decay: 7.5)
            addTone(into: &buf, start: 0.0, duration: 0.24, freq: 1174.66, amp: 0.12, attack: 0.002, decay: 12.0)
            addTone(into: &buf, start: 0.065, duration: 0.34, freq: 880.0, amp: 0.36, attack: 0.003, decay: 6.8)
            addTone(into: &buf, start: 0.125, duration: 0.28, freq: 1318.51, amp: 0.20, attack: 0.003, decay: 8.5)
            return encodeWAV(buf)

        case .successChime:
            var buf = [Double](repeating: 0, count: Int(0.36 * sampleRate))
            addTone(into: &buf, start: 0.0, duration: 0.24, freq: 783.99, amp: 0.30, attack: 0.003, decay: 10.5)
            addTone(into: &buf, start: 0.075, duration: 0.28, freq: 1174.66, amp: 0.32, attack: 0.003, decay: 8.2)
            addTone(into: &buf, start: 0.075, duration: 0.20, freq: 2349.32, amp: 0.08, attack: 0.002, decay: 14.0)
            return encodeWAV(buf)
        }
    }

    static func encodeWAV(_ samples: [Double], applySoftLowpass: Bool = false, targetPeak: Double = 0.88) -> Data {
        var processed = samples
        if applySoftLowpass {
            var lp = Biquad.lowpass(freq: 1850, q: 0.707)
            for i in 0..<processed.count {
                processed[i] = lp.process(processed[i])
            }
        }
        // Peak-normalize so every clip uses full crisp 16-bit clarity without double attenuation
        var maxAmp = 0.0
        for s in processed {
            let a = abs(s)
            if a > maxAmp { maxAmp = a }
        }
        if maxAmp > 1e-5 {
            let gain = targetPeak / maxAmp
            for i in 0..<processed.count {
                processed[i] *= gain
            }
        }
        // Apply 3ms anti-click edge ramps & gentle soft saturation
        let ramp = min(processed.count / 4, Int(0.003 * sampleRate))
        if ramp > 1 {
            for i in 0..<ramp {
                let g = Double(i) / Double(ramp)
                processed[i] *= g
                processed[processed.count - 1 - i] *= g
            }
        }

        let numSamples = processed.count
        let dataBytes = numSamples * 2
        var wav = Data(capacity: 44 + dataBytes)

        func appendU32(_ v: UInt32) {
            var le = v.littleEndian
            wav.append(Data(bytes: &le, count: 4))
        }
        func appendU16(_ v: UInt16) {
            var le = v.littleEndian
            wav.append(Data(bytes: &le, count: 2))
        }

        wav.append(contentsOf: "RIFF".utf8)
        appendU32(UInt32(36 + dataBytes))
        wav.append(contentsOf: "WAVE".utf8)
        wav.append(contentsOf: "fmt ".utf8)
        appendU32(16)
        appendU16(1) // PCM
        appendU16(1) // Mono
        appendU32(UInt32(sampleRate))
        appendU32(UInt32(sampleRate) * 2)
        appendU16(2)
        appendU16(16)
        wav.append(contentsOf: "data".utf8)
        appendU32(UInt32(dataBytes))

        for s in processed {
            let limited = tanh(s * 1.15)
            let clamped = max(-1.0, min(1.0, limited))
            var pcm = Int16(clamped * 32767.0).littleEndian
            wav.append(Data(bytes: &pcm, count: 2))
        }
        return wav
    }
}
