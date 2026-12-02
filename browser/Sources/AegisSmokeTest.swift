import Cocoa
import WebKit

// MARK: - `Aegis --smoke-test <url>`: end-to-end proof for developers and agents
//
// Loads <url> through the real protection path (gate + exit verification + pinned engine),
// then prints ONE JSON line with what the page itself observes, and quits. Never touches the
// user's saved session or URL inbox.

@MainActor
enum AegisSmokeTest {
    static var targetURL: URL? {
        let args = CommandLine.arguments
        guard let idx = args.firstIndex(of: "--smoke-test"), idx + 1 < args.count else { return nil }
        return URL(string: args[idx + 1])
    }

    static var isActive: Bool { targetURL != nil }
    static var isPrivate: Bool { CommandLine.arguments.contains("--private") }

    /// `--smoke-settle <seconds>`: keep waiting while an interstitial (e.g. Cloudflare) clears.
    static var settleSeconds: Double {
        let args = CommandLine.arguments
        guard let idx = args.firstIndex(of: "--smoke-settle"), idx + 1 < args.count,
              let v = Double(args[idx + 1]) else { return 0 }
        return min(max(v, 0), 40)
    }

    private static let probeJS = """
    return await new Promise(resolve => {
      const src = "postMessage({tz: Intl.DateTimeFormat().resolvedOptions().timeZone, locale: Intl.DateTimeFormat().resolvedOptions().locale, lang: navigator.language})";
      let worker = null;
      let finished = false;
      try {
        const w = new Worker(URL.createObjectURL(new Blob([src], {type: 'text/javascript'})));
        w.onmessage = e => { worker = e.data; done(); };
        w.onerror = () => done();
      } catch (e) { done(); }
      setTimeout(done, 1500);
      function done() {
        if (finished) return; finished = true;
        resolve(JSON.stringify({
          url: location.href,
          is_private: Boolean(isPrivate),
          tz: Intl.DateTimeFormat().resolvedOptions().timeZone,
          locale: Intl.DateTimeFormat().resolvedOptions().locale,
          lang: navigator.language,
          langs: navigator.languages,
          date: new Date(2026, 0, 1).toString(),
          webrtc: typeof RTCPeerConnection !== 'undefined',
          ua: navigator.userAgent,
          worker,
          text: (document.body ? document.body.innerText : '').slice(0, 400)
        }));
      }
    })
    """

    static func run(model: AegisWindowModel, guardian: AegisGuard) {
        guard let url = targetURL else { return }
        var reported = false
        func report(_ json: String) {
            guard !reported else { return }
            reported = true
            print(json)
            fflush(stdout)
            NSApp.terminate(nil)
        }
        func encodeJSON(_ obj: [String: Any]) -> String {
            guard let data = try? JSONSerialization.data(withJSONObject: obj, options: []),
                  let text = String(data: data, encoding: .utf8) else {
                return "{\"ok\":false,\"error\":\"encode\"}"
            }
            return text
        }
        // The settle window must fit inside the hard timeout, or a slow interstitial reads as "timeout".
        DispatchQueue.main.asyncAfter(deadline: .now() + 45 + settleSeconds) {
            report(encodeJSON([
                "ok": false,
                "error": "timeout",
                "phase": guardian.statusTitle,
                "detail": guardian.statusDetail
            ]))
        }
        var pausedSince: Date?
        func poll() {
            guard !reported else { return }
            if case .paused(let why) = guardian.phase {
                let since = pausedSince ?? Date()
                pausedSince = since
                if Date().timeIntervalSince(since) > 8 {
                    report(encodeJSON(["ok": false, "blocked": true, "reason": why]))
                    return
                }
            } else {
                pausedSince = nil
            }
            guard guardian.isReady else {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { poll() }
                return
            }
            guard let tab = model.selected else {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { poll() }
                return
            }
            if tab.isStartPage || tab.url == nil { tab.load(url) }
            if let failure = tab.failure {
                report(encodeJSON(["ok": false, "error": failure.detail]))
                return
            }
            guard let web = tab.webView, !web.isLoading,
                  let loadedURL = web.url, loadedURL.absoluteString != "about:blank",
                  loadedURL.host != nil else {
                DispatchQueue.main.asyncAfter(deadline: .now() + 0.25) { poll() }
                return
            }
            let storeIsPrivate = !web.configuration.websiteDataStore.isPersistent
            web.callAsyncJavaScript(probeJS, arguments: ["isPrivate": storeIsPrivate], in: nil, in: .page) { result in
                switch result {
                case .success(let value):
                    let text = (value as? String) ?? "{\"ok\":false,\"error\":\"no-result\"}"
                    let interstitial = text.contains("Performing security verification") || text.contains("Just a moment")
                    if interstitial && Date() < settleDeadline {
                        DispatchQueue.main.asyncAfter(deadline: .now() + 1.0) { poll() }
                    } else {
                        report(text)
                    }
                case .failure(let err):
                    report(encodeJSON(["ok": false, "error": err.localizedDescription]))
                }
            }
        }
        let settleDeadline = Date().addingTimeInterval(settleSeconds + 8)
        poll()
    }
}
