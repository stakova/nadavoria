## What and why

<!-- What changes for somebody who uses the app? Link the issue if there is one. -->

## Checked

- [ ] `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings` and `cargo test` pass
- [ ] For changes to playback, search or lyrics: `NADAVORIA_LIVE=1 cargo test --test live` passes
- [ ] For changes to the interface: a screenshot, and it works from the keyboard
- [ ] No cookies, session files or real media URLs are in the change
