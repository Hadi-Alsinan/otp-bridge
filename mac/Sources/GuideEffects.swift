import SwiftUI

// Adapted from Shelf's GuideEffects.swift (MIT, © 2026 Turki Faisal); see mac/THIRD-PARTY-NOTICES.md.
//
// The window's effects: the glowing backdrop on the welcome screen, sparkles and a sheen on the
// icon, a burst of little pieces when a step of the install is done, and confetti at the end. Each
// one skips its movement with Reduce Motion.

func rgb(_ value: UInt32, _ opacity: Double = 1) -> Color {
    Color(.sRGB, red: Double((value >> 16) & 0xFF) / 255, green: Double((value >> 8) & 0xFF) / 255,
          blue: Double(value & 0xFF) / 255, opacity: opacity)
}

/// OTP Bridge's colours, and the guide's green and orange, for bursts and confetti.
let guideConfettiColors: [Color] = [.white, rgb(0x6D6FF5), rgb(0x2F5FE8), rgb(0x0A84FF), rgb(0x30D158), rgb(0xFF9F0A), rgb(0xBF5AF2)]

/// Behind the welcome screen: three slow, blurred lights, and a soft spotlight where the pointer is.
struct WelcomeBackdrop: View {
    let pointer: CGPoint?
    @State private var shown = false
    @State private var drift = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack(alignment: .topLeading) {
            blob(rgb(0x2F6BFF), size: 380, at: CGPoint(x: 100, y: 60), move: CGSize(width: 70, height: 40),
                 scale: 1.15, seconds: 11, opacity: 0.34)
            blob(rgb(0x8B5CF6), size: 360, at: CGPoint(x: 690, y: 210), move: CGSize(width: -60, height: 50),
                 scale: 0.9, seconds: 13, opacity: 0.26)
            blob(rgb(0x06B6D4), size: 380, at: CGPoint(x: 420, y: 560), move: CGSize(width: 40, height: -50),
                 scale: 1.2, seconds: 9, opacity: 0.2)
            if let pointer {
                RadialGradient(colors: [Color.white.opacity(0.06), .clear],
                               center: UnitPoint(x: pointer.x / GuideStyle.size.width, y: pointer.y / GuideStyle.size.height),
                               startRadius: 0, endRadius: 420)
            }
        }
        .frame(width: GuideStyle.size.width, height: GuideStyle.size.height, alignment: .topLeading)
        .clipped()
        .opacity(shown ? 1 : 0)
        .allowsHitTesting(false)
        .accessibilityHidden(true)
        .onAppear {
            withAnimation(.easeOut(duration: 1.8)) { shown = true }
            if !reduceMotion { drift = true }
        }
    }

    private func blob(_ color: Color, size: CGFloat, at center: CGPoint, move: CGSize, scale: CGFloat,
                      seconds: Double, opacity: Double) -> some View {
        Circle()
            .fill(color)
            .frame(width: size, height: size)
            .blur(radius: 80)
            .opacity(opacity)
            .scaleEffect(drift ? scale : 1)
            .offset(drift ? move : .zero)
            .position(center)
            .animation(.easeInOut(duration: seconds).repeatForever(autoreverses: true), value: drift)
    }
}

/// A four-pointed star.
struct StarShape: Shape {
    func path(in rect: CGRect) -> Path {
        let c = CGPoint(x: rect.midX, y: rect.midY)
        let r = min(rect.width, rect.height) / 2
        let w = r * 0.22
        var p = Path()
        p.move(to: CGPoint(x: c.x, y: c.y - r))
        p.addLine(to: CGPoint(x: c.x + w, y: c.y - w))
        p.addLine(to: CGPoint(x: c.x + r, y: c.y))
        p.addLine(to: CGPoint(x: c.x + w, y: c.y + w))
        p.addLine(to: CGPoint(x: c.x, y: c.y + r))
        p.addLine(to: CGPoint(x: c.x - w, y: c.y + w))
        p.addLine(to: CGPoint(x: c.x - r, y: c.y))
        p.addLine(to: CGPoint(x: c.x - w, y: c.y - w))
        p.closeSubpath()
        return p
    }
}

/// A star that twinkles once, after `delay`.
struct Sparkle: View {
    let size: CGFloat
    let color: Color
    let delay: Double
    @State private var phase = 0   // 0 not yet, 1 bright, 2 gone
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        StarShape()
            .fill(color)
            .frame(width: size, height: size)
            .scaleEffect(phase == 1 ? 1 : (phase == 0 ? 0.01 : 0.2))
            .rotationEffect(.degrees(phase == 0 ? 0 : (phase == 1 ? 45 : 90)))
            .opacity(phase == 1 ? 1 : 0)
            .accessibilityHidden(true)
            .onAppear {
                guard !reduceMotion else { return }
                DispatchQueue.main.asyncAfter(deadline: .now() + delay) {
                    withAnimation(.easeOut(duration: 0.36)) { phase = 1 }
                }
                DispatchQueue.main.asyncAfter(deadline: .now() + delay + 0.36) {
                    withAnimation(.easeIn(duration: 0.54)) { phase = 2 }
                }
            }
    }
}

/// The glow behind the icon: it blooms as the dots land, then breathes.
struct IconGlow: View {
    let size: CGFloat
    @State private var bloom = false
    @State private var breathe = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        Circle()
            .fill(RadialGradient(colors: [rgb(0x468CFF, 0.55), rgb(0x8B5CF6, 0.25), .clear],
                                 center: .center, startRadius: 0, endRadius: size / 2))
            .frame(width: size, height: size)
            .blur(radius: 12)
            .scaleEffect(bloom ? 1 : 0.6)
            .opacity(bloom ? (breathe ? 0.45 : 0.75) : 0)
            .allowsHitTesting(false)
            .accessibilityHidden(true)
            .onAppear {
                withAnimation(.spring(response: 0.9, dampingFraction: 0.7).delay(0.9)) { bloom = true }
                guard !reduceMotion else { return }
                DispatchQueue.main.asyncAfter(deadline: .now() + 2.1) {
                    withAnimation(.easeInOut(duration: 2).repeatForever(autoreverses: true)) { breathe = true }
                }
            }
    }
}

/// A band of light that sweeps across once, after `delay` (the icon), or every few seconds
/// (`repeats`, the Get started button). Put it in an overlay and clip it to the shape.
struct Sheen: View {
    let width: CGFloat
    let travel: CGFloat
    let delay: Double
    var repeats = false
    var strength = 0.45
    @State private var across = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        LinearGradient(colors: [.clear, Color.white.opacity(strength), .clear], startPoint: .leading, endPoint: .trailing)
            .frame(width: width)
            .rotationEffect(.degrees(18))
            .offset(x: across ? travel : -travel)
            .opacity(reduceMotion ? 0 : 1)
            .allowsHitTesting(false)
            .onAppear {
                guard !reduceMotion else { return }
                let sweep = Animation.easeInOut(duration: repeats ? 1.3 : 0.9).delay(delay)
                withAnimation(repeats ? sweep.repeatForever(autoreverses: false) : sweep) { across = true }
            }
    }
}

/// Little pieces flying out from the middle and fading: a step done.
struct Burst: View {
    let count: Int
    let distance: CGFloat
    var colors: [Color] = guideConfettiColors
    var piece = CGSize(width: 5, height: 5)
    var spin = false
    @State private var out = false
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack {
            if !reduceMotion {
                ForEach(0..<count, id: \.self) { i in
                    let angle = Double(i) * 2 * Double.pi / Double(count) + 0.3
                    let reach = distance * (1 + CGFloat(i % 3) * 0.35)
                    RoundedRectangle(cornerRadius: min(piece.width, piece.height) / 2.5)
                        .fill(colors[i % colors.count])
                        .frame(width: piece.width, height: piece.height)
                        .rotationEffect(.degrees(out && spin ? Double((i * 67) % 360) : 0))
                        .scaleEffect(out ? 0.6 : 1)
                        .offset(x: out ? CGFloat(cos(angle)) * reach : 0, y: out ? CGFloat(sin(angle)) * reach * 0.8 : 0)
                        .opacity(out ? 0 : 1)
                }
            }
        }
        .allowsHitTesting(false)
        .accessibilityHidden(true)
        .onAppear { withAnimation(.timingCurve(0.15, 0.7, 0.3, 1, duration: 0.9)) { out = true } }
    }
}

/// Little pieces falling over the last screen.
struct ConfettiRain: View {
    @Environment(\.accessibilityReduceMotion) private var reduceMotion

    var body: some View {
        ZStack(alignment: .topLeading) {
            if !reduceMotion {
                ForEach(0..<28, id: \.self) { i in ConfettiPiece(index: i) }
            }
        }
        .frame(width: GuideStyle.size.width, height: GuideStyle.size.height, alignment: .topLeading)
        .clipped()
        .allowsHitTesting(false)
        .accessibilityHidden(true)
    }
}

private struct ConfettiPiece: View {
    let index: Int
    @State private var fallen = false
    @State private var visible = false

    var body: some View {
        let i = index
        let x = CGFloat(24 + (i * 97) % 712)
        let drift = CGFloat((i * 37) % 90 - 45)
        let duration = 2.4 + Double(i % 5) * 0.3
        let delay = Double(i % 7) * 0.12
        RoundedRectangle(cornerRadius: 2)
            .fill(guideConfettiColors[i % guideConfettiColors.count])
            .frame(width: CGFloat(6 + i % 3), height: CGFloat(9 + (i % 2) * 2))
            .rotationEffect(.degrees(fallen ? Double((i * 73) % 540) : 0))
            .offset(x: x + (fallen ? drift : 0), y: fallen ? 540 : -30)
            .opacity(visible ? 1 : 0)
            .onAppear {
                withAnimation(.timingCurve(0.3, 0.1, 0.6, 1, duration: duration).delay(delay)) { fallen = true }
                withAnimation(.easeOut(duration: 0.25).delay(delay)) { visible = true }
                DispatchQueue.main.asyncAfter(deadline: .now() + delay + duration - 0.6) {
                    withAnimation(.easeIn(duration: 0.6)) { visible = false }
                }
            }
    }
}
