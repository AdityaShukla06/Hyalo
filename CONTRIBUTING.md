# Changing Hyalo

Hyalo is a fork of [Smooth](https://github.com/fursonek/smooth). Fixes that belong upstream are welcome there too.

Start with [docs/DESIGN.md](docs/DESIGN.md); it is short and says which rules must hold.

## Building

[Rust](https://rustup.rs) and the Visual Studio C++ build tools are all that is needed.

```
cargo build -p smooth-shell -p smooth-ctl --profile fast     builds in seconds, runs like the release
target\fast\hyalo.exe --try                                  beside your taskbar, no keys taken
```

Please use `--try` while working. If you do hide the taskbar and something goes wrong, `hyalo --restore` brings it back.

## Before you send a change

```
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

- Logic belongs in `core`, with a test. A bug that can be tested gets a test that failed before the fix.
- A change to a view comes with a picture: `hyalo --render home out.png`, dark and light.
- Nothing may run while nothing happens. After a change to timers or animations, look at the processor time of an idle copy.
- Anything near the taskbar must survive `taskkill /F` at any moment.
- `unsafe` stays in `platform`, `compose` and the few window files of `shell`, close to the call that needs it.
- Texts of the interface are in English and go through `tr("...")`, the one place another language would hook in.
- New dependencies need a reason. There are few on purpose.
- A feature is one entry in `crates/core/src/features.rs`, with a title, a description and a default. Off, it must cost nothing: no thread,
  timer, window, hook or request. The README shows how to add one.
- A new address on the internet goes into `crates/core/src/online.rs` and `docs/PRIVACY.md`. A test looks for the first.

Changes to installing or updating also need their gates. Neither touches your own Hyalo:

```
python scripts\install_gate.py target\fast\hyalo.exe     installs and removes in a sandbox
python scripts\update_gate.py                             five updates against a server on this PC
```

## Making a release

1. Write a section `## x.y.z` at the top of [CHANGELOG.md](CHANGELOG.md). It is the text of the release and what people read before they update.
   Use headings, lists and plain sentences; the program shows nothing else.
2. Set the same version in `Cargo.toml`, and run `cargo check` so that `Cargo.lock` follows.
3. Run `powershell -ExecutionPolicy Bypass -File scripts\package.ps1` and try `dist\hyalo.exe`.
4. Commit, then `git tag vx.y.z` and `git push origin main vx.y.z`.

[The workflow](.github/workflows/release.yml) compares the three, tests, builds and publishes `hyalo.exe`, `hyaloctl.exe`, a zip and the checksums. Every running copy
of Hyalo offers the new version within about six hours, so try the build before the tag. Two things must stay as they are, because older copies rely on them:
the name `hyalo.exe` and the answer to `--version`. To take a release back, delete it on GitHub and publish a higher number: nobody goes back to a lower one.

## Reporting a problem

The forms on GitHub ask for what is needed: which build of Windows you have (`winver`), how many screens and at what scaling, whether it also happens with `--try`, and the resource report from Settings › Performance. If Hyalo ended by itself,
add `%LOCALAPPDATA%\Hyalo\crash.txt`.

## Licence

Contributions to `motion`, `shapes` and `compose` are under MIT or Apache-2.0, at the choice of whoever uses them; everything else is under GPL-3.0.
