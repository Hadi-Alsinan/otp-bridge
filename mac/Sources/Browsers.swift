import AppKit

/// A browser on this Mac that the extension can be added to.
struct Browser: Identifiable, Equatable {
    let id: String      // its bundle identifier
    let name: String
    let app: URL
    /// What to know before choosing it.
    var note: String?
}

/// Finds the browsers on this Mac. Which of them can have the extension is
/// decided by `choices`, which looks at nothing but what it is given.
enum Browsers {
    /// An app that opens web pages, as macOS lists them.
    struct Found {
        let id: String
        let name: String
        let app: URL
        /// It is built on Chromium, as far as its files say.
        let chromium: Bool
    }

    static let firefox = "org.mozilla.firefox"
    /// Chromium browsers known by name. Others are recognised by their files, which not all of these can be.
    static let knownChromium = ["com.google.Chrome", "com.microsoft.edgemac", "com.brave.Browser", "com.vivaldi.Vivaldi",
                                "com.operasoftware.Opera", "org.chromium.Chromium", "company.thebrowser.Browser",
                                "company.thebrowser.dia"]
    /// Copies of Chrome that developers' tools keep for their own tests.
    static let forTests: Set<String> = ["com.google.chrome.for.testing"]

    /// The browsers to offer: the default one first, the others by name, and Firefox last.
    static func choices(from found: [Found], defaultID: String?) -> [Browser] {
        var seen = Set<String>()
        let usable = found.filter { app in
            guard !forTests.contains(app.id), app.chromium || isKnown(app.id) || app.id == firefox else { return false }
            return seen.insert(app.id).inserted   // macOS lists a second copy after the one it uses
        }
        func rank(_ id: String) -> Int { id == firefox ? 2 : id == defaultID ? 0 : 1 }
        return usable
            .sorted { a, b in
                rank(a.id) != rank(b.id) ? rank(a.id) < rank(b.id)
                    : a.name.localizedCaseInsensitiveCompare(b.name) == .orderedAscending
            }
            .map { app in
                Browser(id: app.id, name: app.name, app: app.app,
                        note: app.id == firefox ? "Keeps it only until it closes"
                            : app.id == defaultID ? "Your default browser" : nil)
            }
    }

    /// Beta and other editions add to the name: "com.google.Chrome.canary".
    private static func isKnown(_ id: String) -> Bool {
        knownChromium.contains { id == $0 || id.hasPrefix($0 + ".") }
    }

    static func onThisMac() -> [Browser] {
        let page = URL(string: "https://example.com")!
        let workspace = NSWorkspace.shared
        let found = workspace.urlsForApplications(toOpen: page).compactMap { app -> Found? in
            guard let id = Bundle(url: app)?.bundleIdentifier else { return nil }
            var name = FileManager.default.displayName(atPath: app.path)
            if name.hasSuffix(".app") { name = String(name.dropLast(4)) }
            return Found(id: id, name: name, app: app, chromium: isChromium(app))
        }
        let standard = workspace.urlForApplication(toOpen: page).flatMap { Bundle(url: $0)?.bundleIdentifier }
        return choices(from: found, defaultID: standard)
    }

    /// Every browser built on Chromium keeps its pictures in a file with this ending. So do apps made
    /// with Electron, which are not browsers.
    private static func isChromium(_ app: URL) -> Bool {
        let files = FileManager.default
        let frameworks = app.appendingPathComponent("Contents/Frameworks", isDirectory: true)
        let names = (try? files.contentsOfDirectory(atPath: frameworks.path)) ?? []
        return names.contains { name in
            guard name.hasSuffix(".framework"), name != "Electron Framework.framework" else { return false }
            let resources = frameworks.appendingPathComponent("\(name)/Resources", isDirectory: true)
            return ((try? files.contentsOfDirectory(atPath: resources.path)) ?? []).contains { $0.hasSuffix("_100_percent.pak") }
        }
    }
}
