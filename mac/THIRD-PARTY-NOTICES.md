# Third-party notices for the Mac app

## Shelf

The Mac app's window follows the welcome guide of Shelf, a clipboard history app for macOS:
https://github.com/lltrx/shelf-clipboard (version 2.1, commit 06fb4c1).

- `mac/Sounds/intro.wav`, `tick.wav` and `success.wav` are Shelf's sounds, unchanged. Shelf makes
  them with its `scripts/make_sounds.py` from synthesized tones; nothing in them is recorded.
- `mac/Sources/GuideEffects.swift`, `GuideSound.swift` and parts of `GuideView.swift` (the colours,
  the step dots and badges, the buttons, the rise-in, and the window's set-up in
  `AppDelegate.swift`) are adapted from Shelf's `GuideEffects.swift`, `GuideSound.swift`,
  `GuideView.swift` and `Guide.swift`.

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

The app carries Node.js, whose licence is copied into the app as `Node.js licence.txt` when it is
built (from the Node.js download, `LICENSE`).
