# Third-party notices for the Windows app

## Shelf

The Windows app's window follows the Mac app's, which follows the welcome guide of Shelf, a
clipboard history app for macOS: https://github.com/lltrx/shelf-clipboard (version 2.1, commit
06fb4c1).

- It plays Shelf's sounds, `mac/Sounds/intro.wav`, `tick.wav` and `success.wav`, unchanged.
- `windows/src/guide/paint.rs`, `windows/src/sound.rs` and parts of `windows/src/guide/view.rs`
  (the colours, the step dots and badges, the buttons and the rise-in) are adapted from the Mac
  app's Swift code, which adapts Shelf's `GuideEffects.swift`, `GuideSound.swift` and
  `GuideView.swift`.

Shelf is released under this licence:

```
MIT License

Copyright (c) 2026 Turki Faisal

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.
```

## Node.js

The app carries Node.js for Windows (`node.exe`, unchanged, from nodejs.org). Its licence goes into
the app as `Node.js licence.txt`, and is copied next to Node.js when OTP Bridge is installed.

## Rust libraries

The app is built with Rust libraries, among them egui and eframe for its window. Each one, with its
licence, is listed after these notices in `Third-party notices.txt`, which goes into the app and is
copied next to Node.js when OTP Bridge is installed.
