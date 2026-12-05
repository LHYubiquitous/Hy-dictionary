import UIKit
import UniformTypeIdentifiers

/// Minimal iOS Share Extension controller that forwards selected text from any iOS app
/// into the main Hy-dictionary app via the `hydict://lookup?q=...` URL scheme.
///
/// Attach this file to an iOS Share Extension target in Xcode (`gen/apple`) alongside
/// `ShareExtension/Info.plist` with App Group or URL scheme open support.
final class ShareViewController: UIViewController {
    override func viewDidAppear(_ animated: Bool) {
        super.viewDidAppear(animated)
        extractSharedText { [weak self] text in
            guard let self else { return }
            if let text = text?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty {
                var comps = URLComponents()
                comps.scheme = "hydict"
                comps.host = "lookup"
                comps.queryItems = [URLQueryItem(name: "q", value: text)]
                if let url = comps.url {
                    self.openContainerURL(url)
                }
            }
            self.extensionContext?.completeRequest(returningItems: nil, completionHandler: nil)
        }
    }

    private func extractSharedText(completion: @escaping (String?) -> Void) {
        guard let items = extensionContext?.inputItems as? [NSExtensionItem] else {
            completion(nil)
            return
        }
        let plainType = UTType.plainText.identifier
        for item in items {
            for provider in item.attachments ?? [] where provider.hasItemConformingToTypeIdentifier(plainType) {
                provider.loadItem(forTypeIdentifier: plainType, options: nil) { data, _ in
                    DispatchQueue.main.async {
                        if let str = data as? String {
                            completion(str)
                        } else if let url = data as? URL, let str = try? String(contentsOf: url) {
                            completion(str)
                        } else {
                            completion(nil)
                        }
                    }
                }
                return
            }
        }
        completion(nil)
    }

    private func openContainerURL(_ url: URL) {
        var responder: UIResponder? = self
        while let current = responder {
            if let app = current as? UIApplication {
                app.open(url, options: [:], completionHandler: nil)
                return
            }
            responder = current.next
        }
    }
}
