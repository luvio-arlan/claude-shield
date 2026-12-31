import Foundation
import JavaScriptCore

// Run the actual inline script in JavaScriptCore without network, camera or DOM permissions.
let page = try String(contentsOfFile: CommandLine.arguments[1], encoding: .utf8)
let code = page.components(separatedBy: "<script>")[1].components(separatedBy: "</script>")[0]
let fixtures = #"""
const events = [], calls = [], nodes = {};
const window = globalThis;
const location = { pathname: "/c/one-use" };
const history = { replaceState: (_, __, path) => { location.pathname = path; } };
const crypto = { getRandomValues: (a) => a.fill(8) };
const setTimeout = () => 1, clearTimeout = () => {};
class AbortController {
  constructor() { this.signal = { aborted: false }; }
  abort() { this.signal.aborted = true; }
}
class Element {
  constructor() { this.style = {}; this.children = []; }
  append(...kids) { this.children.push(...kids); }
  replaceChildren(...kids) { this.children = kids; }
  setAttribute() {}
  addEventListener(name, callback, options) { events[name] = { callback, once: options?.once }; }
}
window.addEventListener = Element.prototype.addEventListener;
const document = {
  getElementById: (id) => nodes[id] ??= new Element(),
  createElement: () => new Element(),
  createElementNS: () => new Element()
};
let rtcCount = 0, rtcClosed = false;
window.RTCPeerConnection = class {
  constructor() { rtcCount++; }
  createDataChannel() {}
  async createOffer() { return {}; }
  async setLocalDescription() { this.onicecandidate({}); }
  close() { rtcClosed = true; }
};
async function fetch(url, options) {
  calls.push({ url, options });
  const local = url === "/c/one-use";
  return {
    ok: !expired,
    text: async () => "page",
    json: async () => local ? { score: 76, items: [{ title: "DNS", status: "unknown", detail: "未测" }] }
                            : { ip: "192.0.2.1" }
  };
}
"""#

for expired in [true, false] {
    guard let js = JSContext() else { fatalError("JavaScriptCore unavailable") }
    js.exceptionHandler = { _, exception in fatalError(exception?.toString() ?? "JavaScript failure") }
    js.evaluateScript("const expired = \(expired);\n" + fixtures + "\n" + code)
    func check(_ expression: String) {
        precondition(js.evaluateScript(expression).toBool(), "Phone page invariant failed: " + expression)
    }
    check("calls.length === 0 && rtcCount === 0 && events.click.once && location.pathname === '/'")
    js.evaluateScript("events.click.callback()")
    check("calls[0].url === '/c/one-use' && calls.every(c => c.options.credentials === 'omit' && c.options.redirect === 'error' && c.options.referrerPolicy === 'no-referrer')")
    if expired {
        check("calls.length === 1 && rtcCount === 0 && JSON.stringify(nodes.groups).includes('链接可能已过期')")
    } else {
        check("calls.length === 6 && rtcCount === 1 && rtcClosed")
        check("calls.slice(1, -1).every(c => c.url.startsWith('https://') && !c.url.includes('one-use'))")
        check("calls.at(-1).url === '/c/one-use' && calls.at(-1).options.method === 'POST'")
        check("!calls.at(-1).options.body.includes('timezone') && !calls.at(-1).options.body.includes('languages')")
        check("JSON.stringify(nodes.groups).includes('未能检测') && !JSON.stringify(nodes.groups).includes('没有需要处理')")
    }
    check("active.size === 0")
}
print("Phone check page passed (consent, expired link, one submission, minimal payload and incomplete measurements).")
