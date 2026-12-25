import Foundation

/// What the app does to install OTP Bridge, without any window. The window
/// runs these steps, and so does `OTP Bridge --install`, which the tests use.
///
/// It does what "Start OTP Bridge when I log in" does for someone who runs the
/// companion from a download, with the Node.js that comes with this app:
///   1. stop the copy that is running, if there is one;
///   2. put this app's Node.js into the settings folder, so it stays when the
///      app is moved or deleted;
///   3. run `autostart on` with it, which copies the companion and the
///      extension into the settings folder and registers the login item;
///   4. wait until that copy answers.
/// Settings, the phone's address and the browser's link stay as they were.
struct Installer {
    /// The companion and the extension inside this app.
    let bundledApp: URL
    /// The Node.js inside this app.
    let bundledNode: URL
    /// The settings folder, worked out the way the companion does it.
    let settings: URL
    let home: URL

    static func forThisApp() -> Installer {
        let environment = ProcessInfo.processInfo.environment
        let home = URL(fileURLWithPath: environment["HOME"] ?? NSHomeDirectory(), isDirectory: true)
        let settings: URL
        if let custom = environment["OTP_BRIDGE_HOME"], !custom.isEmpty {
            settings = URL(fileURLWithPath: custom, isDirectory: true).standardizedFileURL
        } else {
            settings = home.appendingPathComponent("Library/Application Support/otp-bridge", isDirectory: true)
        }
        return Installer(
            bundledApp: Bundle.main.resourceURL!.appendingPathComponent("otp-bridge", isDirectory: true),
            bundledNode: Bundle.main.bundleURL.appendingPathComponent("Contents/Helpers/node"),
            settings: settings,
            home: home)
    }

    /// Named after the app, so that Activity Monitor and macOS's notices say "OTP Bridge".
    var runtimeNode: URL { settings.appendingPathComponent("runtime/OTP Bridge") }
    var installedApp: URL { settings.appendingPathComponent("app", isDirectory: true) }
    var loginItem: URL { home.appendingPathComponent("Library/LaunchAgents/com.otpbridge.companion.plist") }
    var log: URL { settings.appendingPathComponent("companion.log") }
    private var bundledCLI: String { bundledApp.appendingPathComponent("companion/cli.js").path }
    private var installedCLI: String { installedApp.appendingPathComponent("companion/cli.js").path }

    var bundledVersion: String { Installer.version(in: bundledApp) ?? "?" }

    struct Status {
        /// The version that starts at login, or nil when start at login is not set up.
        var installedVersion: String?
        var running: Bool
    }

    func status() -> Status {
        let installed = FileManager.default.fileExists(atPath: loginItem.path) ? Installer.version(in: installedApp) : nil
        let running = (try? run(bundledNode, [bundledCLI, "status"]))?.code == 0
        return Status(installedVersion: installed, running: running)
    }

    /// The steps of an install, in order. The window ticks them off one by one.
    enum Step: Int, CaseIterable {
        case stop, copy, register, start

        var doing: String {
            switch self {
            case .stop: return "Stopping the copy that is running"
            case .copy: return "Copying OTP Bridge to this Mac"
            case .register: return "Switching on start at login"
            case .start: return "Starting OTP Bridge"
            }
        }
    }

    /// Runs the steps in order. `step` is told as each one begins.
    func install(step: (Step) -> Void) throws {
        step(.stop)
        try check(run(bundledNode, [bundledCLI, "stop"]), "OTP Bridge could not be stopped")
        step(.copy)
        try copyRuntime()
        step(.register)
        try check(run(runtimeNode, [bundledCLI, "autostart", "on"]), "Start at login could not be switched on")
        step(.start)
        try waitUntilRunning()
    }

    /// Opens the dashboard in `browser`, or in the default one.
    func openDashboard(in browser: Browser? = nil) throws {
        let chosen = browser.map { ["--browser", $0.app.path] } ?? []
        try check(run(bundledNode, [bundledCLI, "open"] + chosen), "The dashboard could not be opened")
    }

    // MARK: - Steps

    private func copyRuntime() throws {
        let files = FileManager.default
        let folder = runtimeNode.deletingLastPathComponent()
        try files.createDirectory(at: folder, withIntermediateDirectories: true)
        let incoming = folder.appendingPathComponent(".incoming")
        try? files.removeItem(at: incoming)
        try files.copyItem(at: bundledNode, to: incoming)
        // macOS checked this app when it was opened. The copy keeps the app's
        // signature, but not the "downloaded" mark, which would have it checked
        // again, on its own, at every login.
        removexattr(incoming.path, "com.apple.quarantine", 0)
        // A rename replaces the old copy in one go, even while it is still in use.
        guard rename(incoming.path, runtimeNode.path) == 0 else {
            throw InstallError("Node.js could not be copied to \(folder.path): \(String(cString: strerror(errno)))")
        }
        let licence = bundledApp.deletingLastPathComponent().appendingPathComponent("Node.js licence.txt")
        let licenceCopy = folder.appendingPathComponent("Node.js licence.txt")
        try? files.removeItem(at: licenceCopy)
        try? files.copyItem(at: licence, to: licenceCopy)
    }

    private func waitUntilRunning(seconds: TimeInterval = 20) throws {
        let deadline = Date().addingTimeInterval(seconds)
        repeat {
            if (try? run(runtimeNode, [installedCLI, "status"]))?.code == 0 { return }
            Thread.sleep(forTimeInterval: 0.5)
        } while Date() < deadline
        var message = "OTP Bridge was set up but did not start."
        if let text = try? String(contentsOf: log, encoding: .utf8) {
            let last = text.split(whereSeparator: \.isNewline).suffix(3).joined(separator: "\n")
            if !last.isEmpty { message += " The last lines of its log say:\n" + last }
        }
        throw InstallError(message)
    }

    // MARK: - Running the companion's commands

    struct Result {
        let code: Int32
        let output: String
        let errors: String

        /// The line that says what went wrong, without a stack trace after it.
        var reason: String {
            let lines = (errors + "\n" + output).split(whereSeparator: \.isNewline)
                .map { $0.trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty }
            guard let first = lines.first else { return "it stopped with code \(code)" }
            return first.hasPrefix("Error: ") ? String(first.dropFirst(7)) : first
        }
    }

    func run(_ executable: URL, _ arguments: [String]) throws -> Result {
        let process = Process()
        process.executableURL = executable
        process.arguments = arguments
        process.currentDirectoryURL = home
        process.standardInput = FileHandle.nullDevice
        let output = Pipe(), errors = Pipe()
        process.standardOutput = output
        process.standardError = errors
        try process.run()
        // Read both at once, so a full pipe can never hold the command up.
        var errorData = Data()
        let reading = DispatchGroup()
        reading.enter()
        DispatchQueue.global().async {
            errorData = errors.fileHandleForReading.readDataToEndOfFile()
            reading.leave()
        }
        let outputData = output.fileHandleForReading.readDataToEndOfFile()
        reading.wait()
        process.waitUntilExit()
        return Result(code: process.terminationStatus,
                      output: String(decoding: outputData, as: UTF8.self),
                      errors: String(decoding: errorData, as: UTF8.self))
    }

    private func check(_ result: Result, _ what: String) throws {
        if result.code != 0 { throw InstallError("\(what): \(result.reason)") }
    }

    // MARK: - Versions

    static func version(in folder: URL) -> String? {
        guard let data = try? Data(contentsOf: folder.appendingPathComponent("package.json")),
              let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else { return nil }
        return json["version"] as? String
    }

    /// Whether version `a` is newer than version `b`, comparing 1.10.0 above 1.9.0.
    static func isNewer(_ a: String, than b: String) -> Bool {
        let left = a.split(separator: ".").map { Int($0) ?? 0 }
        let right = b.split(separator: ".").map { Int($0) ?? 0 }
        for i in 0..<max(left.count, right.count) {
            let x = i < left.count ? left[i] : 0, y = i < right.count ? right[i] : 0
            if x != y { return x > y }
        }
        return false
    }
}

struct InstallError: LocalizedError {
    let message: String
    init(_ message: String) { self.message = message }
    var errorDescription: String? { message }
}
