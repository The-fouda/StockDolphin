# StockDolphin

An iPhone app that analyses two-player Draw dominoes: enter your seven tiles, record each play, and it shows the best move with the chance to win the round. Analysis only.

- `engine/`: the Rust engine. `src/wasm.rs` is its C interface and documents the position format. Test: `cargo test --release`.
- `engine/src/screen.rs`, `follow.rs`: read "Domino online" (Draw) from pictures of the screen and follow the round. Try a recording with `cargo run --release --bin watch`.
- `ios/Broadcast`: extension that hands the shared screen to the app, over a connection inside the phone.
- `ios/Core`: rules, app state and engine bridge, without any screen. `ios/App`: the SwiftUI screens.
- `.github/workflows/build.yml`: tests in the iOS simulator and builds an unsigned `.ipa`. Start it by hand (Actions, Build IPA, Run workflow) or push a `v*` tag.
