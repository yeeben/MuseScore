# Code from other projects

Files here are copied in unchanged, so the app needs no build step and no network.

## Verovio

`verovio-toolkit-wasm.js` is the [Verovio](https://www.verovio.org) music engraver, version
6.4.1, as published at <https://www.verovio.org/javascript/6.4.1/verovio-toolkit-wasm.js>.
It draws the lead sheet on the Score screen from the MusicXML that `muse-score` writes. The
file holds the whole engraver, WebAssembly included, and is loaded the first time the Score
screen shows a score.

- Licence: LGPL-3.0. The source is at <https://github.com/rism-digital/verovio>.
- SHA-256: `682b0917fa3b1a4977ed69cc19615816c21a95a71334be261e64d0aa5fa8a584`

To take a newer version, replace the file with the one from the same address under the new
version number and update the two lines above. The app's content security policy allows
WebAssembly (`'wasm-unsafe-eval'`) for this file alone; nothing else in the app needs it.
