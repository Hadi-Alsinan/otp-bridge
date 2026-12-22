//! What the window asks of Windows: its sounds and fonts, the setting for
//! animations, and a title bar in the window's colour. Elsewhere, where the
//! window is only tried out, these do nothing.

/// The fonts the window uses, by the names view.rs gives them, from Windows' own fonts.
pub const FONT_FILES: [(&str, &str); 5] = [
    ("regular", "segoeui.ttf"),
    ("semibold", "seguisb.ttf"),
    ("bold", "segoeuib.ttf"),
    ("icons", "segmdl2.ttf"),    // Segoe MDL2 Assets
    ("symbols", "seguisym.ttf"), // Segoe UI Symbol, for the few characters Segoe UI lacks
];

#[cfg(windows)]
mod imp {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE,
    };
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    use windows_sys::Win32::System::Registry::{
        RegGetValueW, RegSetKeyValueW, HKEY_CURRENT_USER, REG_DWORD, RRF_RT_REG_DWORD,
        RRF_RT_REG_SZ,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SystemParametersInfoW, SPI_GETCLIENTAREAANIMATION,
    };

    const OUR_KEY: &str = r"Software\OTP Bridge";

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    /// Plays a WAV file held in memory, without waiting for it. A sound
    /// started while another plays replaces it.
    pub fn play(wav: &'static [u8]) {
        unsafe {
            PlaySoundW(
                wav.as_ptr().cast(),
                null_mut(),
                SND_MEMORY | SND_ASYNC | SND_NODEFAULT,
            )
        };
    }

    /// Settings → Personalisation → Themes → Sounds: "No Sounds" turns the window's sounds off too.
    pub fn system_sounds_on() -> bool {
        let mut scheme = [0u16; 64];
        let mut size = std::mem::size_of_val(&scheme) as u32;
        let key = wide(r"AppEvents\Schemes");
        let found = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                null(),
                RRF_RT_REG_SZ,
                null_mut(),
                scheme.as_mut_ptr().cast(),
                &mut size,
            )
        };
        let name = String::from_utf16_lossy(
            &scheme[..(size as usize / 2).saturating_sub(1).min(scheme.len())],
        );
        found != 0 || !name.eq_ignore_ascii_case(".None")
    }

    /// Settings → Accessibility → Visual effects → Animation effects.
    pub fn reduce_motion() -> bool {
        let mut animations: i32 = 1;
        let ok = unsafe {
            SystemParametersInfoW(
                SPI_GETCLIENTAREAANIMATION,
                0,
                (&mut animations as *mut i32).cast(),
                0,
            )
        };
        ok != 0 && animations == 0
    }

    /// The window's speaker button, as it was left last time.
    pub fn sounds_setting() -> Option<bool> {
        let (key, name) = (wide(OUR_KEY), wide("Sounds"));
        let mut value: u32 = 0;
        let mut size = 4u32;
        let found = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                RRF_RT_REG_DWORD,
                null_mut(),
                (&mut value as *mut u32).cast(),
                &mut size,
            )
        };
        (found == 0).then_some(value != 0)
    }

    pub fn save_sounds_setting(on: bool) {
        let (key, name) = (wide(OUR_KEY), wide("Sounds"));
        let value: u32 = on.into();
        unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                name.as_ptr(),
                REG_DWORD,
                (&value as *const u32).cast::<c_void>(),
                4,
            );
        }
    }

    pub fn font(file: &str) -> Option<Vec<u8>> {
        let windows = std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into());
        std::fs::read(std::path::Path::new(&windows).join("Fonts").join(file)).ok()
    }

    /// Says what went wrong in a message box, for when there is no window to say it in.
    pub fn show_error(text: &str) {
        use windows_sys::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};
        let (text, title) = (wide(text), wide("OTP Bridge"));
        unsafe {
            MessageBoxW(
                null_mut(),
                text.as_ptr(),
                title.as_ptr(),
                MB_OK | MB_ICONERROR,
            )
        };
    }

    /// A dark title bar, in the window's own colour where Windows allows it (Windows 11).
    pub fn match_title_bar(window: &impl raw_window_handle::HasWindowHandle, rgb: u32) {
        let Ok(handle) = window.window_handle() else {
            return;
        };
        let raw_window_handle::RawWindowHandle::Win32(handle) = handle.as_raw() else {
            return;
        };
        let hwnd = handle.hwnd.get() as *mut c_void;
        let dark: i32 = 1;
        // A COLORREF is 0x00BBGGRR.
        let colour: u32 = ((rgb & 0xFF) << 16) | (rgb & 0xFF00) | ((rgb >> 16) & 0xFF);
        unsafe {
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_USE_IMMERSIVE_DARK_MODE as _,
                (&dark as *const i32).cast(),
                4,
            );
            DwmSetWindowAttribute(
                hwnd,
                DWMWA_CAPTION_COLOR as _,
                (&colour as *const u32).cast(),
                4,
            );
        }
    }
}

#[cfg(not(windows))]
mod imp {
    pub fn play(_wav: &'static [u8]) {}
    pub fn system_sounds_on() -> bool {
        true
    }
    pub fn reduce_motion() -> bool {
        false
    }
    pub fn sounds_setting() -> Option<bool> {
        None
    }
    pub fn save_sounds_setting(_on: bool) {}
    pub fn font(_file: &str) -> Option<Vec<u8>> {
        None
    }
    pub fn match_title_bar<W>(_window: &W, _rgb: u32) {}
    pub fn show_error(text: &str) {
        eprintln!("{text}");
    }
}

pub use imp::*;
