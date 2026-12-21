import AppKit

// `OTP Bridge --install` installs without opening a window, the way the tests
// run it. Anything else opens the window.
if CommandLine.arguments.dropFirst().contains("--install") {
    let installer = Installer.forThisApp()
    do {
        try installer.install { print($0.doing + "…") }
        print("OTP Bridge \(installer.bundledVersion) is installed and running.")
        exit(0)
    } catch {
        FileHandle.standardError.write(Data((error.localizedDescription + "\n").utf8))
        exit(1)
    }
}

let app = NSApplication.shared
let delegate = AppDelegate()
app.delegate = delegate
app.run()
