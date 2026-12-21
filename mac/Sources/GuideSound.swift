import AppKit

// Adapted from Shelf's GuideSound.swift (MIT, © 2026 Turki Faisal); see mac/THIRD-PARTY-NOTICES.md.

/// The window's sounds: Shelf's short WAV files, in Resources/Sounds. They're off when the speaker
/// button is, and when macOS's "Play user interface sound effects" is off.
enum GuideSound: String {
    case intro      // the welcome screen: the icon builds and its three dots land
    case tick       // a screen changes, a step of the install is done
    case success    // the install is done

    static let enabledKey = "guideSounds"

    /// The speaker button. On unless turned off.
    static var enabled: Bool {
        get { UserDefaults.standard.object(forKey: enabledKey) as? Bool ?? true }
        set { UserDefaults.standard.set(newValue, forKey: enabledKey) }
    }

    /// System Settings → Sound → "Play user interface sound effects" (on by default).
    private static var systemAllows: Bool {
        UserDefaults.standard.object(forKey: "com.apple.sound.uiaudio.enabled") as? Bool ?? true
    }

    private static var loaded: [GuideSound: NSSound] = [:]

    func play() {
        guard Self.enabled, Self.systemAllows else { return }
        let sound: NSSound
        if let cached = Self.loaded[self] {
            sound = cached
        } else {
            guard let url = Bundle.main.url(forResource: rawValue, withExtension: "wav", subdirectory: "Sounds"),
                  let made = NSSound(contentsOf: url, byReference: true) else { return }
            made.volume = 0.8
            Self.loaded[self] = made
            sound = made
        }
        // A copy, so a sound can play again before the last one has finished.
        if sound.isPlaying, let again = sound.copy() as? NSSound {
            again.play()
        } else {
            sound.play()
        }
    }
}
