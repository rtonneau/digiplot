# Web app: TypeScript UI over digiplot-core in WASM

_ADR 0011, recorded 2026-12-09 (session 2026-12-09__web-human-wasm-build)._

<!-- Format adapted from mattpocock-skills' domain-modeling (ADR-FORMAT.md): https://github.com/mattpocock/skills.git -->

The Web app, a browser version for human users on Vercel, is a TypeScript + Vite + canvas UI that calls digiplot-core compiled to WASM through a thin wasm-bindgen crate, not the Slint UI compiled to WASM. Slint on the web draws everything in one canvas and is its weakest target, and the desktop crate is built around synchronous dialogs and folders. To keep both front ends behaving the same, the UI-free editing logic (tools, Calibration run, undo wiring) moves from the desktop crate into digiplot-core. The Web app carries no MCP, Control port, Agent view or LiterArthur command.
