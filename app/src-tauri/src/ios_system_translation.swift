import Darwin
import Foundation
import Translation

private final class TranslationReply: @unchecked Sendable {
    var payload: [String: Any] = ["ok": false, "error": "Translation did not finish."]
}

@available(iOS 26.0, *)
private func translateWithInstalledLanguages(
    _ text: String,
    source: String,
    target: String
) async throws -> String {
    let session = TranslationSession(
        installedSource: Locale.Language(identifier: source),
        target: Locale.Language(identifier: target)
    )
    return try await session.translate(text).targetText
}

@_cdecl("hy_ios_translate_json")
public func hy_ios_translate_json(
    _ textPointer: UnsafePointer<CChar>?,
    _ sourcePointer: UnsafePointer<CChar>?,
    _ targetPointer: UnsafePointer<CChar>?
) -> UnsafeMutablePointer<CChar>? {
    guard let textPointer, let sourcePointer, let targetPointer else { return nil }
    let text = String(cString: textPointer)
    let source = String(cString: sourcePointer)
    let target = String(cString: targetPointer)
    let reply = TranslationReply()

    if #available(iOS 26.0, *) {
        let finished = DispatchSemaphore(value: 0)
        let task = Task.detached(priority: .userInitiated) {
            do {
                reply.payload = [
                    "ok": true,
                    "text": try await translateWithInstalledLanguages(text, source: source, target: target),
                ]
            } catch {
                reply.payload = ["ok": false, "error": error.localizedDescription]
            }
            finished.signal()
        }
        if finished.wait(timeout: .now() + 30) == .timedOut {
            task.cancel()
            return strdup("{\"ok\":false,\"error\":\"Offline translation timed out.\"}")
        }
    } else {
        reply.payload = ["ok": false, "error": "iOS 26 or later is required for in-app offline translation."]
    }

    guard let data = try? JSONSerialization.data(withJSONObject: reply.payload),
          let json = String(data: data, encoding: .utf8) else { return nil }
    return strdup(json)
}

@_cdecl("hy_ios_translate_free")
public func hy_ios_translate_free(_ pointer: UnsafeMutablePointer<CChar>?) {
    free(pointer)
}
