# Hyalo

Hyalo is a desktop shell for Windows 11, written in Rust: a floating taskbar of glass islands, a pill that grows into whatever you need,
and, later, live wallpaper and desktop widgets. The aim is to use as little memory, processor and graphics time as possible.

**It is in early development.** Expect rough edges and missing pieces.

## Where it comes from

Hyalo is a fork of [Smooth](https://github.com/fursonek/smooth) by fursonek and contributors, starting from Smooth v0.5.0. Almost
everything that works today is their work. See [CREDITS.md](CREDITS.md).

## Trying it

You need [Rust](https://rustup.rs) and the Visual Studio C++ build tools.

```
cargo build -p smooth-shell --profile fast
target\fast\hyalo.exe --try
```

`--try` runs beside your normal taskbar and changes nothing. If the Windows taskbar ever stays hidden, run `hyalo.exe --restore`,
restart Windows Explorer from Task Manager, or restart the PC.

How it is built: [docs/DESIGN.md](docs/DESIGN.md). How to change it: [CONTRIBUTING.md](CONTRIBUTING.md).

## Licence

GPL-3.0, like Smooth ([LICENSE](LICENSE)). The crates `motion`, `shapes` and `compose` are also available under MIT or Apache-2.0.
