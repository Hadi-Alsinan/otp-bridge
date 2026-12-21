import AppKit
import SwiftUI

// The window is set up like Shelf's welcome guide (Shelf's Guide.swift, MIT, © 2026 Turki Faisal;
// see mac/THIRD-PARTY-NOTICES.md): always dark, with the design running under a transparent title
// bar, and moved by dragging anywhere on it.

final class AppDelegate: NSObject, NSApplicationDelegate, NSWindowDelegate {
    private var window: NSWindow?
    private var model: GuideModel?

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApp.mainMenu = makeMenu()

        let model = GuideModel(installer: .forThisApp())
        let window = NSWindow(contentRect: NSRect(origin: .zero, size: GuideStyle.size),
                              styleMask: [.titled, .closable, .miniaturizable, .fullSizeContentView],
                              backing: .buffered, defer: false)
        window.title = "OTP Bridge"
        window.titleVisibility = .hidden
        window.titlebarAppearsTransparent = true
        window.isMovableByWindowBackground = true
        window.appearance = NSAppearance(named: .darkAqua)
        window.backgroundColor = NSColor(srgbRed: 0x18 / 255, green: 0x19 / 255, blue: 0x1D / 255, alpha: 1)
        window.delegate = self
        let hosting = NSHostingView(rootView: GuideRoot(model: model))
        hosting.sizingOptions = []
        window.contentView = hosting
        window.setContentSize(GuideStyle.size)
        window.center()
        model.onFinish = { [weak window] in window?.close() }

        self.model = model
        self.window = window
        window.makeKeyAndOrderFront(nil)
        NSApp.activate(ignoringOtherApps: true)
        model.check()
    }

    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }

    /// Not in the middle of an install: it could leave OTP Bridge stopped.
    func windowShouldClose(_ sender: NSWindow) -> Bool { model?.isWorking != true }

    func applicationShouldTerminate(_ sender: NSApplication) -> NSApplication.TerminateReply {
        model?.isWorking == true ? .terminateCancel : .terminateNow
    }

    private func makeMenu() -> NSMenu {
        let main = NSMenu()

        let app = NSMenu()
        app.addItem(withTitle: "About OTP Bridge", action: #selector(NSApplication.orderFrontStandardAboutPanel(_:)), keyEquivalent: "")
        app.addItem(.separator())
        app.addItem(withTitle: "Hide OTP Bridge", action: #selector(NSApplication.hide(_:)), keyEquivalent: "h")
        app.addItem(withTitle: "Quit OTP Bridge", action: #selector(NSApplication.terminate(_:)), keyEquivalent: "q")
        main.addItem(withTitle: "OTP Bridge", action: nil, keyEquivalent: "").submenu = app

        let edit = NSMenu(title: "Edit")
        edit.addItem(withTitle: "Copy", action: #selector(NSText.copy(_:)), keyEquivalent: "c")
        edit.addItem(withTitle: "Select All", action: #selector(NSText.selectAll(_:)), keyEquivalent: "a")
        main.addItem(withTitle: "Edit", action: nil, keyEquivalent: "").submenu = edit

        let windows = NSMenu(title: "Window")
        windows.addItem(withTitle: "Minimize", action: #selector(NSWindow.performMiniaturize(_:)), keyEquivalent: "m")
        windows.addItem(withTitle: "Close", action: #selector(NSWindow.performClose(_:)), keyEquivalent: "w")
        main.addItem(withTitle: "Window", action: nil, keyEquivalent: "").submenu = windows
        NSApp.windowsMenu = windows

        return main
    }
}
