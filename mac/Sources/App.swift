import AppKit
import SwiftUI

struct OTPBridgeApp: App {
    @NSApplicationDelegateAdaptor(AppDelegate.self) private var delegate

    var body: some Scene {
        Window("OTP Bridge", id: "main") {
            InstallerView(model: InstallerModel())
        }
        .windowResizability(.contentSize)
    }
}

final class AppDelegate: NSObject, NSApplicationDelegate {
    func applicationShouldTerminateAfterLastWindowClosed(_ sender: NSApplication) -> Bool { true }
}

final class InstallerModel: ObservableObject {
    enum Phase {
        case checking
        case ready(Installer.Status)
        case working(String)
        case installed
        case failed(String)
    }

    @Published var phase: Phase
    let installer: Installer

    init(installer: Installer = .forThisApp(), phase: Phase = .checking) {
        self.installer = installer
        self.phase = phase
    }

    func check() {
        phase = .checking
        let installer = self.installer
        DispatchQueue.global().async {
            let status = installer.status()
            DispatchQueue.main.async { self.phase = .ready(status) }
        }
    }

    func install() {
        phase = .working("Getting ready")
        let installer = self.installer
        DispatchQueue.global().async {
            do {
                try installer.install { step in DispatchQueue.main.async { self.phase = .working(step) } }
                DispatchQueue.main.async { self.phase = .installed }
                try? installer.openDashboard()
            } catch {
                DispatchQueue.main.async { self.phase = .failed(error.localizedDescription) }
            }
        }
    }

    func openDashboard() {
        let installer = self.installer
        DispatchQueue.global().async {
            do {
                try installer.openDashboard()
            } catch {
                DispatchQueue.main.async { self.phase = .failed(error.localizedDescription) }
            }
        }
    }
}

struct InstallerView: View {
    @ObservedObject var model: InstallerModel

    var body: some View {
        VStack(spacing: 14) {
            Image(nsImage: NSApp?.applicationIconImage ?? NSImage())
                .resizable()
                .frame(width: 88, height: 88)
                .accessibilityHidden(true)
            Text("OTP Bridge")
                .font(.title.weight(.semibold))
            Text("Fills in the verification codes that reach your phone or Gmail, with one click in your browser.")
                .multilineTextAlignment(.center)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            Divider().padding(.vertical, 4)
            phaseView
                .frame(maxWidth: .infinity, minHeight: 116, alignment: .top)
        }
        .padding(.horizontal, 32)
        .padding(.vertical, 26)
        .frame(width: 460)
        .onAppear {
            if case .checking = model.phase { model.check() }
        }
    }

    @ViewBuilder private var phaseView: some View {
        switch model.phase {
        case .checking:
            busy("Checking this Mac")
        case .working(let step):
            busy(step)
        case .ready(let status):
            ready(status)
        case .installed:
            VStack(spacing: 12) {
                Label {
                    Text("OTP Bridge is installed and running.")
                } icon: {
                    Image(systemName: "checkmark.circle.fill").foregroundStyle(.green)
                }
                .font(.headline)
                Text("It starts by itself when you log in. The dashboard has opened in your browser: it shows how to add the extension and connect your phone.")
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                Text("If macOS says a background item was added, or asks whether OTP Bridge may accept incoming connections, that is this. Allow the connections, so your phone can reach it.")
                    .font(.callout)
                    .foregroundStyle(.secondary)
                    .multilineTextAlignment(.center)
                    .fixedSize(horizontal: false, vertical: true)
                HStack {
                    Button("Open the dashboard") { model.openDashboard() }
                    Button("Done") { NSApp.terminate(nil) }
                        .keyboardShortcut(.defaultAction)
                        .buttonStyle(.borderedProminent)
                }
            }
        case .failed(let message):
            VStack(spacing: 12) {
                Label {
                    Text("Installing did not work.")
                } icon: {
                    Image(systemName: "exclamationmark.triangle.fill").foregroundStyle(.orange)
                }
                .font(.headline)
                Text(message)
                    .multilineTextAlignment(.center)
                    .textSelection(.enabled)
                    .fixedSize(horizontal: false, vertical: true)
                Button("Try again") { model.install() }
                    .keyboardShortcut(.defaultAction)
                    .buttonStyle(.borderedProminent)
            }
        }
    }

    private func busy(_ text: String) -> some View {
        VStack(spacing: 12) {
            ProgressView().controlSize(.small)
            Text(text + "…").foregroundStyle(.secondary)
        }
        .padding(.top, 8)
    }

    @ViewBuilder private func ready(_ status: Installer.Status) -> some View {
        let bundled = model.installer.bundledVersion
        if let installed = status.installedVersion {
            if Installer.isNewer(bundled, than: installed) {
                choice("OTP Bridge \(installed) is on this Mac. Update it to \(bundled). Your settings and your phone's setup stay as they are.",
                       main: "Update", action: model.install)
            } else if status.running {
                VStack(spacing: 12) {
                    Text("OTP Bridge \(installed) is installed and running. It starts by itself when you log in.")
                        .multilineTextAlignment(.center)
                        .fixedSize(horizontal: false, vertical: true)
                    HStack {
                        Button("Install again") { model.install() }
                        Button("Open the dashboard") { model.openDashboard() }
                            .keyboardShortcut(.defaultAction)
                            .buttonStyle(.borderedProminent)
                    }
                }
            } else {
                choice("OTP Bridge \(installed) is installed, but it is not running right now.",
                       main: "Start OTP Bridge", action: model.install)
            }
        } else {
            choice("It runs quietly in the background and starts by itself when you log in. Nothing else needs to be installed.",
                   main: "Install", action: model.install)
        }
    }

    private func choice(_ text: String, main: String, action: @escaping () -> Void) -> some View {
        VStack(spacing: 12) {
            Text(text)
                .multilineTextAlignment(.center)
                .fixedSize(horizontal: false, vertical: true)
            Button(main, action: action)
                .keyboardShortcut(.defaultAction)
                .buttonStyle(.borderedProminent)
                .controlSize(.large)
        }
    }
}
