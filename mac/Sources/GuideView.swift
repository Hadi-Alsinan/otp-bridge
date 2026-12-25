import AppKit
import SwiftUI

// The window, in the style of Shelf's welcome guide. GuideStyle, Heading, StepBadge, StepDots,
// the buttons and Rise are adapted from Shelf's GuideView.swift (MIT, © 2026 Turki Faisal);
// see mac/THIRD-PARTY-NOTICES.md. The screens and OTP Bridge's icon are this app's own.

enum GuideStyle {
    static let window = rgb(0x18191D)
    static let card = rgb(0x222328)
    static let cardLine = rgb(0x2F3036)
    static let key = rgb(0x2A2B30)
    static let keyLine = rgb(0x44454C)
    static let text = rgb(0xF5F5F7)
    static let soft = rgb(0xE5E5EA)
    static let secondary = rgb(0xA1A1AA)
    static let muted = rgb(0x8E8E96)
    static let dot = rgb(0x3A3B41)
    static let row = rgb(0x202126)
    static let accent = rgb(0x0A84FF)
    static let green = rgb(0x30D158)
    static let orange = rgb(0xFF9F0A)
    static let size = CGSize(width: 760, height: 500)
}

struct GuideRoot: View {
    @ObservedObject var model: GuideModel

    var body: some View {
        GuideFlowView(model: model)
            .frame(width: GuideStyle.size.width, height: GuideStyle.size.height)
            .ignoresSafeArea()   // the design runs under the transparent title bar
            .background(GuideStyle.window)
            .foregroundStyle(GuideStyle.text)
            .environment(\.colorScheme, .dark)
    }
}

// MARK: - Words

/// What the welcome screen says, for what is on this Mac.
private struct WelcomeWords {
    let eyebrow: String
    let headline: String
    let body: String

    init(_ situation: Situation?, bundled: String) {
        switch situation {
        case nil, .fresh?:
            eyebrow = "WELCOME TO OTP BRIDGE"
            headline = "Codes from your phone,\nready to fill in."
            body = "Codes that arrive by text, WhatsApp or Gmail appear in your browser, and one click fills them in. Setting it up takes two minutes."
        case .update(let from)?:
            eyebrow = "OTP BRIDGE \(bundled)"
            headline = "A newer OTP Bridge\nis ready."
            body = "This Mac has version \(from). Updating keeps your settings, your phone's setup and your browser's link."
        case .installed(let version)?:
            eyebrow = "OTP BRIDGE \(version)"
            headline = "Already installed,\nand running."
            body = "It starts by itself when you log in. The dashboard has the rest: the extension, texts, WhatsApp and Gmail."
        case .stopped(let version)?:
            eyebrow = "OTP BRIDGE \(version)"
            headline = "Installed, but\nnot running."
            body = "It is installed, but stopped. Start it again: your settings and your phone's setup stay as they are."
        }
    }
}

/// What the install screen and its button say.
private struct InstallWords {
    let title: String
    let subtitle: String
    let verb: String
    let doing: String

    init(_ situation: Situation?, bundled: String) {
        switch situation {
        case .update?:
            title = "Update to \(bundled)."
            subtitle = "Your settings, your phone's setup and your browser's link stay as they are."
            verb = "Update"
            doing = "Updating…"
        case .stopped?:
            title = "Start OTP Bridge again."
            subtitle = "It runs quietly in the background and starts by itself when you log in."
            verb = "Start"
            doing = "Starting…"
        case .installed?:
            title = "Install it again."
            subtitle = "Your settings, your phone's setup and your browser's link stay as they are."
            verb = "Install"
            doing = "Installing…"
        case nil, .fresh?:
            title = "Install OTP Bridge."
            subtitle = "It runs quietly in the background and starts by itself when you log in."
            verb = "Install"
            doing = "Installing…"
        }
    }

    static func title(_ step: Installer.Step) -> String {
        switch step {
        case .stop: return "Stop the copy that is running"
        case .copy: return "Copy OTP Bridge to this Mac"
        case .register: return "Switch on start at login"
        case .start: return "Start OTP Bridge"
        }
    }

    static func detail(_ step: Installer.Step) -> String {
        switch step {
        case .stop: return "If OTP Bridge is running, it stops for a moment."
        case .copy: return "With its own Node.js, into your Library folder. This app can go afterwards."
        case .register: return "macOS may say a background item was added: that is OTP Bridge."
        case .start: return "From then on your phone and your browser can reach it."
        }
    }
}

// MARK: - Pieces

private struct Heading: View {
    let title: String
    let subtitle: String

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(title).font(.system(size: 34, weight: .bold)).tracking(-0.5)
            Text(subtitle)
                .font(.system(size: 16))
                .foregroundStyle(GuideStyle.secondary)
                .lineSpacing(3)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// A numbered step that turns into a turning ring while it runs, then a green tick (with a burst of
/// little pieces), or an orange mark if it went wrong.
private struct StepBadge: View {
    enum Look: Hashable { case number(Int), active, done, failed }
    let look: Look

    var body: some View {
        ZStack {
            switch look {
            case .done:
                Burst(count: 14, distance: 46, piece: CGSize(width: 7, height: 9), spin: true)
                Circle().fill(GuideStyle.green)
                Image(systemName: "checkmark").font(.system(size: 12, weight: .heavy)).foregroundStyle(rgb(0x0B2E16))
            case .failed:
                Circle().fill(GuideStyle.orange)
                Image(systemName: "exclamationmark").font(.system(size: 13, weight: .heavy)).foregroundStyle(rgb(0x3A2300))
            case .active:
                Circle().fill(GuideStyle.key)
                Spinner().padding(4)
            case .number(let n):
                Circle().fill(GuideStyle.key)
                Circle().strokeBorder(GuideStyle.dot, lineWidth: 1)
                Text("\(n)").font(.system(size: 13, weight: .semibold))
            }
        }
        .frame(width: 28, height: 28)
        .transition(.scale(scale: 0.6).combined(with: .opacity))
        .id(look)
    }
}

private struct Spinner: View {
    @State private var turning = false

    var body: some View {
        Circle()
            .trim(from: 0, to: 0.7)
            .stroke(GuideStyle.accent, style: StrokeStyle(lineWidth: 2, lineCap: .round))
            .rotationEffect(.degrees(turning ? 360 : 0))
            .animation(.linear(duration: 0.9).repeatForever(autoreverses: false), value: turning)
            .onAppear { turning = true }
            .accessibilityLabel("Working")
    }
}

private struct StepDots: View {
    let index: Int
    let count: Int

    var body: some View {
        HStack(spacing: 6) {
            ForEach(0..<count, id: \.self) { i in
                Capsule()
                    .fill(i == index ? GuideStyle.text : GuideStyle.dot)
                    .frame(width: i == index ? 18 : 6, height: 6)
            }
        }
        .animation(.spring(response: 0.35, dampingFraction: 0.8), value: index)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Step \(index + 1) of \(count)")
    }
}

/// White, with ↩ when Return presses it.
private struct PrimaryButtonStyle: ButtonStyle {
    var showsReturn = true
    var shimmer = false   // a glow, and light sweeping across now and then (Get started)

    func makeBody(configuration: Configuration) -> some View {
        PrimaryButtonLabel(configuration: configuration, showsReturn: showsReturn, shimmer: shimmer)
    }
}

private struct PrimaryButtonLabel: View {
    let configuration: ButtonStyleConfiguration
    let showsReturn: Bool
    let shimmer: Bool
    @Environment(\.isEnabled) private var enabled

    var body: some View {
        HStack(spacing: 10) {
            configuration.label.font(.system(size: 15, weight: .semibold))
            if showsReturn && enabled {
                Text("↩")
                    .font(.system(size: 12))
                    .foregroundStyle(rgb(0x3A3B41))
                    .padding(.horizontal, 6)
                    .frame(height: 22)
                    .background(RoundedRectangle(cornerRadius: 5).fill(Color.black.opacity(0.08)))
            }
        }
        .foregroundStyle(enabled ? GuideStyle.window : GuideStyle.muted)
        .padding(.leading, 18)
        .padding(.trailing, showsReturn && enabled ? 11 : 18)
        .frame(height: 40)
        .background(RoundedRectangle(cornerRadius: 10).fill(
            !enabled ? GuideStyle.key : configuration.isPressed ? rgb(0xD5D5DA) : GuideStyle.text))
        .overlay {
            if shimmer && enabled {
                Sheen(width: 50, travel: 120, delay: 2.2, repeats: true, strength: 0.75)
                    .clipShape(RoundedRectangle(cornerRadius: 10))
            }
        }
        .shadow(color: rgb(0x508CFF).opacity(shimmer && enabled ? 0.35 : 0), radius: 15, y: 8)
        .scaleEffect(configuration.isPressed ? 0.97 : 1)
        .animation(.spring(response: 0.25, dampingFraction: 0.7), value: configuration.isPressed)
        .contentShape(Rectangle())
    }
}

private struct LinkButton: View {
    let title: String
    let action: () -> Void
    @State private var hover = false

    init(_ title: String, action: @escaping () -> Void) {
        self.title = title
        self.action = action
    }

    var body: some View {
        Button(action: action) {
            Text(title).font(.system(size: 14)).foregroundStyle(hover ? GuideStyle.text : GuideStyle.secondary)
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
    }
}

/// Fades in and rises a little, after a delay (only fades with Reduce Motion).
private struct Rise: ViewModifier {
    let shown: Bool
    let delay: Double
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    func body(content: Content) -> some View {
        content
            .opacity(shown ? 1 : 0)
            .offset(y: shown || reduceMotion ? 0 : 12)
            .blur(radius: shown || reduceMotion ? 0 : 10)
            .animation(.spring(response: 0.6, dampingFraction: 0.85).delay(delay), value: shown)
    }
}

private extension View {
    func rise(_ shown: Bool, delay: Double) -> some View { modifier(Rise(shown: shown, delay: delay)) }

    func guideCard() -> some View {
        background(RoundedRectangle(cornerRadius: 12).fill(GuideStyle.card))
            .overlay(RoundedRectangle(cornerRadius: 12).strokeBorder(GuideStyle.cardLine, lineWidth: 1))
    }
}

/// The speech bubble of OTP Bridge's icon (companion/web/icon.svg), in its 128-point box.
struct BubbleShape: Shape {
    func path(in rect: CGRect) -> Path {
        let k = min(rect.width, rect.height) / 128
        func p(_ x: CGFloat, _ y: CGFloat) -> CGPoint { CGPoint(x: rect.minX + x * k, y: rect.minY + y * k) }
        var path = Path()
        path.move(to: p(22, 37))
        path.addCurve(to: p(36, 23), control1: p(22, 29.3), control2: p(28.3, 23))
        path.addLine(to: p(92, 23))
        path.addCurve(to: p(106, 37), control1: p(99.7, 23), control2: p(106, 29.3))
        path.addLine(to: p(106, 74))
        path.addCurve(to: p(92, 88), control1: p(106, 81.7), control2: p(99.7, 88))
        path.addLine(to: p(61, 88))
        path.addLine(to: p(42.5, 104.5))
        path.addCurve(to: p(39.2, 103), control1: p(41.2, 105.6), control2: p(39.2, 104.7))
        path.addLine(to: p(39.2, 88))
        path.addLine(to: p(36, 88))
        path.addCurve(to: p(22, 74), control1: p(28.3, 88), control2: p(22, 81.7))
        path.closeSubpath()
        return path
    }
}

/// OTP Bridge's icon, built piece by piece: the bubble grows from its tail, then the three dots drop
/// into it, at the moments the intro sound was made for.
struct BridgeIconBuild: View {
    var play: Bool
    var size: CGFloat = 136
    var effects = false   // the welcome screen: a glow behind, a sheen across, sparkles around

    var body: some View {
        let s = size / 128
        ZStack(alignment: .topLeading) {
            RoundedRectangle(cornerRadius: 29 * s, style: .continuous)
                .fill(LinearGradient(colors: [rgb(0x6D6FF5), rgb(0x2F5FE8)], startPoint: .topLeading, endPoint: .bottomTrailing))
                .overlay(RoundedRectangle(cornerRadius: 29 * s, style: .continuous).strokeBorder(Color.white.opacity(0.12), lineWidth: 1))
                .shadow(color: .black.opacity(0.45), radius: 20 * s, y: 18 * s)
            BubbleShape()
                .fill(Color.white)
                .frame(width: size, height: size)
                .scaleEffect(play ? 1 : 0.001, anchor: UnitPoint(x: 40 / 128, y: 100 / 128))
                .opacity(play ? 1 : 0)
                .animation(.spring(response: 0.5, dampingFraction: 0.7).delay(0.15), value: play)
            dot(x: 43, delay: 0.4, s: s)
            dot(x: 64, delay: 0.55, s: s)
            dot(x: 85, delay: 0.7, s: s)
        }
        .frame(width: size, height: size, alignment: .topLeading)
        .overlay {
            if effects {
                Sheen(width: 46 * s, travel: 120 * s, delay: 1.25)
                    .clipShape(RoundedRectangle(cornerRadius: 29 * s, style: .continuous))
            }
        }
        .background { if effects { IconGlow(size: 228 * s) } }
        .overlay(alignment: .topLeading) { if effects { sparkles(size / 136) } }
        .accessibilityHidden(true)
    }

    private func dot(x: CGFloat, delay: Double, s: CGFloat) -> some View {
        Circle()
            .fill(rgb(0x4A4FE0))
            .frame(width: 15 * s, height: 15 * s)
            .offset(x: (x - 7.5) * s, y: (48 - (play ? 0 : 22)) * s)
            .opacity(play ? 1 : 0)
            .animation(.spring(response: 0.5, dampingFraction: 0.62).delay(delay), value: play)
    }

    /// Where the sparkles twinkle, around the icon: x, y, size, colour, delay (after the dots land).
    private func sparkles(_ s: CGFloat) -> some View {
        let spots: [(CGFloat, CGFloat, CGFloat, UInt32, Double)] = [
            (-30, 12, 14, 0xFFFFFF, 1.12), (150, -8, 10, 0x8AB4FF, 1.2), (162, 70, 14, 0xFFFFFF, 1.28),
            (-38, 92, 10, 0xC4A8FF, 1.34), (40, -32, 8, 0xFFFFFF, 1.24), (104, 150, 9, 0x8AE9FF, 1.4),
            (-10, 150, 7, 0xFFFFFF, 1.32), (148, 132, 7, 0xFFFFFF, 1.16),
        ]
        return ZStack(alignment: .topLeading) {
            ForEach(spots.indices, id: \.self) { i in
                Sparkle(size: spots[i].2 * s, color: rgb(spots[i].3), delay: spots[i].4)
                    .offset(x: spots[i].0 * s, y: spots[i].1 * s)
            }
        }
    }
}

// MARK: - The window

private struct GuideFlowView: View {
    @ObservedObject var model: GuideModel
    @State private var pointer: CGPoint?   // for the welcome screen's spotlight

    var body: some View {
        ZStack(alignment: .topLeading) {
            if model.step == .welcome {
                WelcomeBackdrop(pointer: pointer).transition(.opacity)
            }
            if model.step == .done {
                ConfettiRain().transition(.opacity)
            }
            VStack(spacing: 0) {
                screen
                    .id(model.step)
                    .transition(.asymmetric(
                        insertion: .opacity.combined(with: .offset(x: model.forward ? 28 : -28)),
                        removal: .opacity.combined(with: .offset(x: model.forward ? -28 : 28))))
                    .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .topLeading)
                GuideFooter(model: model)
                    .frame(height: 76)
            }
            // Esc closes the window, except while installing.
            Button("") { NSApp.keyWindow?.performClose(nil) }
                .keyboardShortcut(.cancelAction)
                .disabled(model.isWorking)
                .opacity(0)
                .frame(width: 0, height: 0)
            Button { model.toggleSound() } label: {
                Image(systemName: model.soundOn ? "speaker.wave.2" : "speaker.slash")
                    .font(.system(size: 12, weight: .medium))
                    .frame(width: 26, height: 26)
                    .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .foregroundStyle(GuideStyle.secondary)
            .help(model.soundOn ? "Turn sounds off" : "Turn sounds on")
            .accessibilityLabel(model.soundOn ? "Turn sounds off" : "Turn sounds on")
            .padding(.top, 8)
            .padding(.leading, 76)
        }
        .onContinuousHover { phase in
            switch phase {
            case .active(let location): pointer = location
            case .ended: pointer = nil
            }
        }
    }

    @ViewBuilder private var screen: some View {
        switch model.step {
        case .welcome: WelcomeScreen(model: model)
        case .install: InstallScreen(model: model)
        case .browser: BrowserScreen(model: model)
        case .done: DoneScreen(model: model)
        }
    }
}

private struct GuideFooter: View {
    @ObservedObject var model: GuideModel

    var body: some View {
        HStack(spacing: 0) {
            HStack { leading }
                .frame(maxWidth: .infinity, alignment: .leading)
            StepDots(index: model.step.rawValue, count: GuideStep.allCases.count)
            HStack(spacing: 16) { trailing }
                .frame(maxWidth: .infinity, alignment: .trailing)
        }
        .padding(.horizontal, 28)
    }

    @ViewBuilder private var leading: some View {
        switch model.step {
        case .welcome:
            if case .installed? = model.situation { LinkButton("Install again") { model.go(.install) } }
        case .install:
            if !model.isWorking && model.install != .done { LinkButton("Back") { model.back() } }
        case .browser:
            EmptyView()
        case .done:
            if !model.browsers.isEmpty { LinkButton("Back") { model.back() } }
        }
    }

    @ViewBuilder private var trailing: some View {
        let words = InstallWords(model.situation, bundled: model.bundledVersion)
        switch model.step {
        case .welcome:
            if case .installed? = model.situation {
                Button("Open the dashboard") { model.openDashboard() }
                    .buttonStyle(PrimaryButtonStyle())
                    .keyboardShortcut(.defaultAction)
            } else {
                Button("Get started") { model.next() }
                    .buttonStyle(PrimaryButtonStyle(shimmer: true))
                    .keyboardShortcut(.defaultAction)
                    .disabled(model.situation == nil)
            }
        case .install:
            switch model.install {
            case .idle:
                Button(words.verb) { model.runInstall() }
                    .buttonStyle(PrimaryButtonStyle())
                    .keyboardShortcut(.defaultAction)
            case .working:
                Button(words.doing) {}
                    .buttonStyle(PrimaryButtonStyle())
                    .disabled(true)
            case .done:
                Button("Continue") { model.next() }
                    .buttonStyle(PrimaryButtonStyle())
                    .keyboardShortcut(.defaultAction)
            case .failed:
                Button("Try again") { model.runInstall() }
                    .buttonStyle(PrimaryButtonStyle())
                    .keyboardShortcut(.defaultAction)
            }
        case .browser:
            Button("Continue") { model.next() }
                .buttonStyle(PrimaryButtonStyle())
                .keyboardShortcut(.defaultAction)
        case .done:
            Button("Open the dashboard") { model.openDashboard() }
                .buttonStyle(PrimaryButtonStyle())
                .keyboardShortcut(.defaultAction)
        }
    }
}

// MARK: 1 · Welcome

private struct WelcomeScreen: View {
    @ObservedObject var model: GuideModel
    @State private var appeared = false

    var body: some View {
        let words = WelcomeWords(model.situation, bundled: model.bundledVersion)
        // The words wait for the check of this Mac, so they never change once shown.
        let shown = appeared && model.situation != nil
        VStack(spacing: 0) {
            BridgeIconBuild(play: appeared, effects: true)
                .padding(.bottom, 30)
            Text(words.eyebrow)
                .font(.system(size: 13, weight: .semibold))
                .tracking(1)
                .foregroundStyle(GuideStyle.muted)
                .padding(.bottom, 10)
                .rise(shown, delay: 0.95)
            Text(words.headline)
                .font(.system(size: 44, weight: .bold))
                .tracking(-0.8)
                .multilineTextAlignment(.center)
                .rise(shown, delay: 1.05)
            Text(model.problem ?? words.body)
                .font(.system(size: 16))
                .foregroundStyle(model.problem == nil ? GuideStyle.secondary : GuideStyle.orange)
                .lineSpacing(3)
                .multilineTextAlignment(.center)
                .frame(maxWidth: 500)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, 16)
                .rise(shown, delay: 1.2)
        }
        .frame(maxWidth: .infinity, maxHeight: .infinity)
        .padding(.top, 36)
        .onAppear {
            appeared = true
            GuideSound.intro.play()   // timed to the bubble growing and the three dots landing
        }
    }
}

// MARK: 2 · Install

private struct InstallScreen: View {
    @ObservedObject var model: GuideModel

    var body: some View {
        let words = InstallWords(model.situation, bundled: model.bundledVersion)
        VStack(alignment: .leading, spacing: 0) {
            Heading(title: words.title, subtitle: words.subtitle)
            VStack(spacing: 0) {
                ForEach(Installer.Step.allCases, id: \.rawValue) { step in
                    if step != .stop {
                        Rectangle().fill(GuideStyle.cardLine).frame(height: 1)
                    }
                    row(step)
                }
            }
            .padding(.horizontal, 16)
            .guideCard()
            .padding(.top, 22)
        }
        .padding(.horizontal, 64)
        .padding(.top, 54)
    }

    private func row(_ step: Installer.Step) -> some View {
        HStack(spacing: 14) {
            StepBadge(look: look(step))
            VStack(alignment: .leading, spacing: 2) {
                Text(InstallWords.title(step)).font(.system(size: 15, weight: .semibold))
                if case .failed(let at, let message) = model.install, at == step {
                    Text(message)
                        .font(.system(size: 13))
                        .foregroundStyle(GuideStyle.orange)
                        .lineLimit(3)
                        .fixedSize(horizontal: false, vertical: true)
                        .textSelection(.enabled)
                        .help(message)
                } else {
                    Text(InstallWords.detail(step))
                        .font(.system(size: 13))
                        .foregroundStyle(GuideStyle.secondary)
                }
            }
            Spacer(minLength: 0)
        }
        .padding(.vertical, 9)
    }

    private func look(_ step: Installer.Step) -> StepBadge.Look {
        switch model.install {
        case .idle:
            return .number(step.rawValue + 1)
        case .working(let current):
            if step.rawValue < current.rawValue { return .done }
            return step == current ? .active : .number(step.rawValue + 1)
        case .done:
            return .done
        case .failed(let at, _):
            if step.rawValue < at.rawValue { return .done }
            return step == at ? .failed : .number(step.rawValue + 1)
        }
    }
}

// MARK: 3 · Browser

private struct BrowserScreen: View {
    @ObservedObject var model: GuideModel

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Heading(title: "Choose your browser.",
                    subtitle: model.browsers.isEmpty
                        ? "No browser that can have the extension was found on this Mac. Install Chrome, Edge or Brave, then open the dashboard in it."
                        : "The extension goes there. The dashboard opens in it next, and shows how to add it.")
            ScrollView(showsIndicators: model.browsers.count > 8) {
                LazyVGrid(columns: [GridItem(.flexible(), spacing: 10), GridItem(.flexible(), spacing: 10)], spacing: 10) {
                    ForEach(model.browsers) { BrowserTile(browser: $0, chosen: $0 == model.browser, choose: model.choose) }
                }
            }
            .padding(.top, 24)
        }
        .padding(.horizontal, 64)
        .padding(.top, 58)
    }
}

private struct BrowserTile: View {
    let browser: Browser
    let chosen: Bool
    let choose: (Browser) -> Void
    @State private var hover = false

    var body: some View {
        Button { choose(browser) } label: {
            HStack(spacing: 12) {
                Image(nsImage: NSWorkspace.shared.icon(forFile: browser.app.path))
                    .resizable()
                    .frame(width: 34, height: 34)
                VStack(alignment: .leading, spacing: 1) {
                    Text(browser.name).font(.system(size: 15, weight: .semibold)).lineLimit(1)
                    if let note = browser.note {
                        Text(note).font(.system(size: 13)).foregroundStyle(GuideStyle.secondary).lineLimit(1)
                    }
                }
                Spacer(minLength: 0)
                Image(systemName: chosen ? "checkmark.circle.fill" : "circle")
                    .font(.system(size: 17))
                    .foregroundStyle(chosen ? GuideStyle.accent : GuideStyle.keyLine)
            }
            .padding(.horizontal, 12)
            .frame(height: 56)
            .background(RoundedRectangle(cornerRadius: 10).fill(chosen || hover ? GuideStyle.card : GuideStyle.row))
            .overlay(RoundedRectangle(cornerRadius: 10)
                .strokeBorder(chosen ? GuideStyle.accent : GuideStyle.cardLine, lineWidth: chosen ? 1.5 : 1))
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .onHover { hover = $0 }
        .accessibilityLabel([browser.name, browser.note].compactMap { $0 }.joined(separator: ", "))
        .accessibilityAddTraits(chosen ? .isSelected : [])
    }
}

// MARK: 4 · Done

private struct DoneScreen: View {
    @ObservedObject var model: GuideModel

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            Heading(title: "You're all set.", subtitle: "OTP Bridge is running, and starts by itself when you log in.")
            VStack(spacing: 10) {
                row("puzzlepiece.extension", "Add the extension",
                    "To \(model.browser?.name ?? "Chrome, Edge or Brave"). The dashboard shows the folder to pick.")
                row("iphone", "Connect your phone", "Scan the code on the dashboard. For texts, and WhatsApp on an iPhone.")
                row("envelope", "Codes from Gmail", "One switch in the extension. No phone needed.")
            }
            .padding(.top, 24)
            Text(model.problem ?? "The dashboard walks you through each one." + (model.browser.map { " It opens in \($0.name)." } ?? ""))
                .font(.system(size: 14))
                .foregroundStyle(model.problem == nil ? GuideStyle.secondary : GuideStyle.orange)
                .fixedSize(horizontal: false, vertical: true)
                .padding(.top, 18)
        }
        .padding(.horizontal, 64)
        .padding(.top, 58)
    }

    private func row(_ symbol: String, _ title: String, _ detail: String) -> some View {
        HStack(spacing: 14) {
            Image(systemName: symbol)
                .font(.system(size: 15, weight: .medium))
                .foregroundStyle(GuideStyle.soft)
                .frame(width: 36, height: 34)
                .background(RoundedRectangle(cornerRadius: 8).fill(GuideStyle.key))
                .overlay(RoundedRectangle(cornerRadius: 8).strokeBorder(GuideStyle.keyLine, lineWidth: 1))
            VStack(alignment: .leading, spacing: 1) {
                Text(title).font(.system(size: 15, weight: .semibold))
                Text(detail).font(.system(size: 13)).foregroundStyle(GuideStyle.secondary)
            }
            Spacer(minLength: 0)
        }
        .padding(.horizontal, 12)
        .frame(height: 56)
        .background(RoundedRectangle(cornerRadius: 10).fill(GuideStyle.row))
    }
}
