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
    private var previewGeneration = 0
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
        previewGeneration &+= 1
        activeCardSound?.delegate = nil
        activeCardSound?.stop()
        activeCardSound = nil
    }

    func play(_ sound: UISound) {
        guard isEnabled, !ShieldSnapshot.isRendering else { return }
        if sound == .primaryTap || sound == .softTap {
            let now = CFAbsoluteTimeGetCurrent()
            if now - lastTapAt < 0.024 { return }
            lastTapAt = now
        }

        let key = "ui.\(sound.rawValue)"
        let data = cachedWAV(key: key) { ShieldSoundDSP.synthesizeUI(sound) }
        guard let ns = NSSound(data: data) else { return }
        ns.delegate = self
        ns.volume = Self.uiVolume(for: sound)
        if activeUISounds.count >= 4 {
            let oldest = activeUISounds.removeFirst()
            oldest.delegate = nil
            oldest.stop()
        }
        if ns.play() {
            activeUISounds.append(ns)
        } else {
            ns.delegate = nil
        }
    }

    /// Play the bespoke Song-Dynasty acoustic signature for Guardian Pass LV.1..LV.9.
    /// Interrupts any prior card preview cleanly so rapid gallery browsing never overlaps or clips.
    func playCardSignature(level: Int, unlocked: Bool) {
        guard isEnabled, !ShieldSnapshot.isRendering else { return }
        let clamped = max(1, min(9, level))
        stopCardSound()

        let generation = previewGeneration
        let key = "card.\(clamped).\(unlocked ? "u" : "l")"
        if let cached = wavCache[key] {
            playCardWAV(cached, unlocked: unlocked)
            return
        }
        Task.detached(priority: .userInitiated) {
            let data = ShieldCardSounds.synthesize(level: clamped, muted: !unlocked)
            await MainActor.run {
                guard self.previewGeneration == generation, self.isEnabled else { return }
                self.storeWAV(key: key, data: data)
                self.playCardWAV(data, unlocked: unlocked)
            }
        }
    }

    private func playCardWAV(_ data: Data, unlocked: Bool) {
        guard let ns = NSSound(data: data) else { return }
        ns.delegate = self
        ns.volume = unlocked ? 0.66 : 0.42
        if ns.play() {
            activeCardSound = ns
        } else {
            ns.delegate = nil
        }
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

    private func storeWAV(key: String, data: Data) {
        // Hard cap cache at 16 clips (< 650 KB worst case)
        if wavCache[key] == nil, wavCache.count >= 16, let firstKey = wavCache.keys.first {
            wavCache.removeValue(forKey: firstKey)
        }
        wavCache[key] = data
    }

    private func cachedWAV(key: String, builder: () -> Data) -> Data {
        if let hit = wavCache[key] { return hit }
        let built = builder()
        storeWAV(key: key, data: built)
        return built
    }

    private static func uiVolume(for sound: UISound) -> Float {
        switch sound {
        case .primaryTap: return 0.74
        case .softTap: return 0.50
        case .toggleOn: return 0.78
        case .toggleOff: return 0.66
        case .sheetOpen: return 0.62
        case .sheetClose: return 0.52
        case .equipChime: return 0.90
        case .successChime: return 0.84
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

    /// Struck crystal glass modal synthesis: fundamental + inharmonic eigenmodes (2.32x, 3.85x) + micro contact ping.
    static func addCrystalStrike(
        into buf: inout [Double],
        start: Double,
        duration: Double,
        freq: Double,
        amp: Double,
        decay: Double,
        shimmerHz: Double = 0,
        clickSeed: UInt64 = 0,
        clickAmp: Double = 0
    ) {
        addTone(into: &buf, start: start, duration: duration, freq: freq, amp: amp, attack: 0.0004, decay: decay)
        if shimmerHz > 0 {
            addTone(into: &buf, start: start, duration: duration, freq: freq + shimmerHz, amp: amp * 0.24, attack: 0.001, decay: decay * 1.12)
        }
        let mode2 = freq * 2.32
        if mode2 < 11_000 {
            addTone(into: &buf, start: start, duration: duration * 0.68, freq: mode2, amp: amp * 0.36, attack: 0.0003, decay: decay * 1.85)
        }
        let mode3 = freq * 3.85
        if mode3 < 12_500 {
            addTone(into: &buf, start: start, duration: duration * 0.42, freq: mode3, amp: amp * 0.14, attack: 0.00025, decay: decay * 3.1)
        }
        if clickAmp > 0 {
            var bp = Biquad.bandpass(freq: min(5600, max(2800, freq * 2.4)), q: 2.8)
            addFilteredNoise(into: &buf, start: start, duration: 0.0045, seed: clickSeed, amp: clickAmp, attack: 0.00025, release: 0.0035, filter: &bp)
        }
    }

    static func synthesizeUI(_ sound: ShieldSoundEngine.UISound) -> Data {
        switch sound {
        case .primaryTap:
            var buf = [Double](repeating: 0, count: Int(0.044 * sampleRate))
            addCrystalStrike(into: &buf, start: 0, duration: 0.038, freq: 1567.98, amp: 0.44, decay: 92, clickSeed: 301, clickAmp: 0.22)
            addTone(into: &buf, start: 0, duration: 0.020, freq: 783.99, endFreq: 720, amp: 0.16, attack: 0.0004, decay: 145)
            return encodeWAV(buf, targetPeak: 0.86)

        case .softTap:
            var buf = [Double](repeating: 0, count: Int(0.030 * sampleRate))
            addCrystalStrike(into: &buf, start: 0, duration: 0.025, freq: 2093.00, amp: 0.34, decay: 138, clickSeed: 302, clickAmp: 0.15)
            return encodeWAV(buf, targetPeak: 0.80)

        case .toggleOn:
            var buf = [Double](repeating: 0, count: Int(0.095 * sampleRate))
            addCrystalStrike(into: &buf, start: 0.0, duration: 0.036, freq: 1318.51, amp: 0.30, decay: 78, clickSeed: 303, clickAmp: 0.14)
            addDroplet(into: &buf, start: 0.008, startFreq: 1180, endFreq: 2380, duration: 0.026, amp: 0.14)
            addCrystalStrike(into: &buf, start: 0.016, duration: 0.072, freq: 1975.53, amp: 0.38, decay: 46, shimmerHz: 4.5, clickSeed: 304, clickAmp: 0.10)
            return encodeWAV(buf, targetPeak: 0.86)

        case .toggleOff:
            var buf = [Double](repeating: 0, count: Int(0.080 * sampleRate))
            addCrystalStrike(into: &buf, start: 0.0, duration: 0.032, freq: 1567.98, amp: 0.30, decay: 88, clickSeed: 305, clickAmp: 0.12)
            addCrystalStrike(into: &buf, start: 0.015, duration: 0.058, freq: 1046.50, amp: 0.32, decay: 58, clickSeed: 306, clickAmp: 0.08)
            return encodeWAV(buf, targetPeak: 0.82)

        case .sheetOpen:
            var buf = [Double](repeating: 0, count: Int(0.22 * sampleRate))
            var air = Biquad.bandpass(freq: 3400, q: 1.8)
            addFilteredNoise(into: &buf, start: 0.0, duration: 0.09, seed: 307, amp: 0.07, attack: 0.018, release: 0.065, filter: &air)
            addCrystalStrike(into: &buf, start: 0.005, duration: 0.17, freq: 1046.50, amp: 0.24, decay: 20, shimmerHz: 3.5)
            addCrystalStrike(into: &buf, start: 0.030, duration: 0.17, freq: 1567.98, amp: 0.28, decay: 18, shimmerHz: 5.0)
            addCrystalStrike(into: &buf, start: 0.056, duration: 0.15, freq: 2093.00, amp: 0.20, decay: 22)
            return encodeWAV(buf, targetPeak: 0.82)

        case .sheetClose:
            var buf = [Double](repeating: 0, count: Int(0.13 * sampleRate))
            addCrystalStrike(into: &buf, start: 0.0, duration: 0.08, freq: 1567.98, amp: 0.22, decay: 34)
            addCrystalStrike(into: &buf, start: 0.022, duration: 0.095, freq: 1046.50, amp: 0.26, decay: 28)
            return encodeWAV(buf, targetPeak: 0.78)

        case .equipChime:
            var buf = [Double](repeating: 0, count: Int(0.46 * sampleRate))
            addCrystalStrike(into: &buf, start: 0.0, duration: 0.34, freq: 1174.66, amp: 0.32, decay: 9.0, shimmerHz: 3.5, clickSeed: 308, clickAmp: 0.10)
            addCrystalStrike(into: &buf, start: 0.062, duration: 0.34, freq: 1760.00, amp: 0.34, decay: 8.5, shimmerHz: 4.5, clickSeed: 309, clickAmp: 0.09)
            addCrystalStrike(into: &buf, start: 0.124, duration: 0.30, freq: 2349.32, amp: 0.26, decay: 9.5, shimmerHz: 5.5)
            addCrystalStrike(into: &buf, start: 0.184, duration: 0.25, freq: 2637.02, amp: 0.18, decay: 11.0)
            return encodeWAV(buf, targetPeak: 0.88)

        case .successChime:
            var buf = [Double](repeating: 0, count: Int(0.38 * sampleRate))
            addCrystalStrike(into: &buf, start: 0.0, duration: 0.26, freq: 1567.98, amp: 0.32, decay: 11.5, shimmerHz: 4.0, clickSeed: 310, clickAmp: 0.10)
            addDroplet(into: &buf, start: 0.042, startFreq: 1420, endFreq: 2680, duration: 0.028, amp: 0.12)
            addCrystalStrike(into: &buf, start: 0.068, duration: 0.30, freq: 2349.32, amp: 0.34, decay: 9.5, shimmerHz: 5.2, clickSeed: 311, clickAmp: 0.08)
            return encodeWAV(buf, targetPeak: 0.86)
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
        // Short anti-click ramps: 0.6ms attack preserves crisp glass transient; 3ms tail prevents pop.
        let inRamp = min(processed.count / 8, Int(0.0006 * sampleRate))
        if inRamp > 1 {
            for i in 0..<inRamp {
                processed[i] *= Double(i) / Double(inRamp)
            }
        }
        let outRamp = min(processed.count / 4, Int(0.003 * sampleRate))
        if outRamp > 1 {
            for i in 0..<outRamp {
                processed[processed.count - 1 - i] *= Double(i) / Double(outRamp)
            }
        }

        let numSamples = processed.count
        let dataBytes = numSamples * 2
        var bytes = [UInt8](repeating: 0, count: 44 + dataBytes)
        var offset = 0

        @inline(__always) func writeASCII(_ s: StaticString) {
            s.withUTF8Buffer { ptr in
                for b in ptr { bytes[offset] = b; offset += 1 }
            }
        }
        @inline(__always) func writeU32(_ v: UInt32) {
            bytes[offset] = UInt8(truncatingIfNeeded: v)
            bytes[offset + 1] = UInt8(truncatingIfNeeded: v >> 8)
            bytes[offset + 2] = UInt8(truncatingIfNeeded: v >> 16)
            bytes[offset + 3] = UInt8(truncatingIfNeeded: v >> 24)
            offset += 4
        }
        @inline(__always) func writeU16(_ v: UInt16) {
            bytes[offset] = UInt8(truncatingIfNeeded: v)
            bytes[offset + 1] = UInt8(truncatingIfNeeded: v >> 8)
            offset += 2
        }

        writeASCII("RIFF")
        writeU32(UInt32(36 + dataBytes))
        writeASCII("WAVE")
        writeASCII("fmt ")
        writeU32(16)
        writeU16(1)
        writeU16(1)
        writeU32(UInt32(sampleRate))
        writeU32(UInt32(sampleRate) * 2)
        writeU16(2)
        writeU16(16)
        writeASCII("data")
        writeU32(UInt32(dataBytes))

        for s in processed {
            let limited = tanh(s * 1.10)
            let clamped = max(-1.0, min(1.0, limited))
            let pcm = UInt16(bitPattern: Int16(clamped * 32767.0))
            bytes[offset] = UInt8(truncatingIfNeeded: pcm)
            bytes[offset + 1] = UInt8(truncatingIfNeeded: pcm >> 8)
            offset += 2
        }
        return Data(bytes)
    }
}
