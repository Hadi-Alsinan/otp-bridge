import AppKit
import SwiftUI

/// The window's screens, in order.
enum GuideStep: Int, CaseIterable, Comparable {
    case welcome, install, browser, done

    var next: GuideStep? { GuideStep(rawValue: rawValue + 1) }
    var previous: GuideStep? { GuideStep(rawValue: rawValue - 1) }

    static func < (a: GuideStep, b: GuideStep) -> Bool { a.rawValue < b.rawValue }
}

/// What is on this Mac now, which decides what the window offers.
enum Situation: Equatable {
    case fresh                  // nothing installed: the whole guide
    case update(from: String)   // an older version starts at login
    case installed(String)      // this version, or a newer one, is installed and running
    case stopped(String)        // installed, but not running

    static func from(_ status: Installer.Status, bundled: String) -> Situation {
        guard let installed = status.installedVersion else { return .fresh }
        if Installer.isNewer(bundled, than: installed) { return .update(from: installed) }
        return status.running ? .installed(installed) : .stopped(installed)
    }
}

enum InstallState: Equatable {
    case idle
    case working(Installer.Step)
    case done
    case failed(Installer.Step, String)
}

final class GuideModel: ObservableObject {
    @Published var situation: Situation?           // nil while this Mac is being checked
    @Published private(set) var step: GuideStep
    @Published private(set) var forward = true      // which way the screens slide
    @Published var install: InstallState
    @Published var soundOn = GuideSound.enabled     // the speaker button
    @Published var problem: String?                 // the dashboard could not be opened
    @Published private(set) var browsers: [Browser] = []   // the ones the extension can go to
    @Published var browser: Browser?                // the one chosen for it

    let installer: Installer
    /// Closes the window, once the dashboard is open (set by AppDelegate).
    var onFinish: () -> Void = {}

    init(installer: Installer, situation: Situation? = nil, step: GuideStep = .welcome, install: InstallState = .idle) {
        self.installer = installer
        self.situation = situation
        self.step = step
        self.install = install
    }

    var bundledVersion: String { installer.bundledVersion }

    var isWorking: Bool {
        if case .working = install { return true }
        return false
    }

    func check() {
        let installer = self.installer
        DispatchQueue.global().async {
            let browsers = Browsers.onThisMac()
            let situation = Situation.from(installer.status(), bundled: installer.bundledVersion)
            DispatchQueue.main.async {
                self.offer(browsers)
                self.situation = situation
            }
        }
    }

    /// The first one, which is the default browser if it can have the extension, is chosen to begin with.
    func offer(_ browsers: [Browser]) {
        self.browsers = browsers
        browser = browsers.first
    }

    func choose(_ browser: Browser) {
        guard browser != self.browser else { return }
        GuideSound.tick.play()
        withAnimation(.spring(response: 0.3, dampingFraction: 0.8)) { self.browser = browser }
    }

    func toggleSound() {
        soundOn.toggle()
        GuideSound.enabled = soundOn
        GuideSound.tick.play()
    }

    func next() {
        if let next = step.next { go(next) }
    }

    func back() {
        if let previous = step.previous, !isWorking { go(previous) }
    }

    func go(_ target: GuideStep) {
        guard target != step else { return }
        forward = target > step
        GuideSound.tick.play()
        withAnimation(Self.slide) { step = target }
    }

    static var slide: Animation {
        NSWorkspace.shared.accessibilityDisplayShouldReduceMotion
            ? .easeOut(duration: 0.15) : .spring(response: 0.42, dampingFraction: 0.88)
    }

    func runInstall() {
        guard !isWorking else { return }
        problem = nil
        withAnimation(.spring(response: 0.35, dampingFraction: 0.8)) { install = .working(.stop) }
        let installer = self.installer
        DispatchQueue.global().async {
            var current = Installer.Step.stop
            do {
                try installer.install { step in
                    current = step
                    DispatchQueue.main.async {
                        if step != .stop { GuideSound.tick.play() }   // the step before it is done
                        withAnimation(.spring(response: 0.35, dampingFraction: 0.8)) { self.install = .working(step) }
                    }
                }
                DispatchQueue.main.async {
                    GuideSound.success.play()
                    withAnimation(.spring(response: 0.35, dampingFraction: 0.8)) { self.install = .done }
                }
            } catch {
                let failed = current
                DispatchQueue.main.async {
                    withAnimation(.spring(response: 0.35, dampingFraction: 0.8)) {
                        self.install = .failed(failed, error.localizedDescription)
                    }
                }
            }
        }
    }

    /// Opens the dashboard in the browser, then closes the window. After an install that is the
    /// browser that was chosen: the extension is added from there.
    func openDashboard() {
        problem = nil
        let installer = self.installer
        let browser = step == .done ? self.browser : nil
        DispatchQueue.global().async {
            do {
                try installer.openDashboard(in: browser)
                DispatchQueue.main.async { self.onFinish() }
            } catch {
                DispatchQueue.main.async { self.problem = error.localizedDescription }
            }
        }
    }
}
