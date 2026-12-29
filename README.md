<p align="center">
  <img src="assets/Alpine.png" width="100%" alt="Moonlight over an alpine lake, from Emerald’s welcome note">
</p>

<h1 align="center">Emerald</h1>

<p align="center">
  <strong>A block editor for local Markdown folders on Mac, iPhone, and iPad.</strong><br>
  Zoom into a single paragraph, follow links across notes, or open the same files in your favorite editor.
</p>

<p align="center">
  <a href="#get-started">Get started</a> &nbsp;·&nbsp;
  <a href="docs/guide.md">User guide</a> &nbsp;·&nbsp;
  <a href="docs/guide.md#shortcuts">Shortcuts</a> &nbsp;·&nbsp;
  <a href="#command-line">CLI</a> &nbsp;·&nbsp;
  <a href="#development">Development</a>
</p>

## Inside Emerald

<table>
<tr>
<td width="50%" valign="top">

**Write in blocks**

Type <kbd>/</kbd> for a task, image, table, or code block. Drag a paragraph into place. On Mac, press <kbd>⌘ /</kbd> to see the Markdown underneath.

**Focus on one section**

Zoom into a heading to work on just that section, or into a list item to see its subtasks. On Mac, use the breadcrumbs to step back out.

</td>
<td width="50%">

[![Editing the Old Town stop in a weekend itinerary in Emerald](docs/tables/04-editing.png)](docs/guide.md#tables)

</td>
</tr>
</table>

| When you want to… | Try this on Mac |
| :--- | :--- |
| Find a half-remembered note | Press **⌘ K**. Even `weeknd` finds “Weekend in Riga”. |
| Connect two ideas | Type `[[` to link a note, heading, or block. Follow backlinks or press **⌘ G** to explore the graph. |
| Track projects across notes | Add a `status` property, then [save a query](docs/guide.md#queries-and-properties) to filter and edit projects in one table. |
| Keep a daily log | Press **⌘ T** to open today’s note in `Journal/`. |

## Get started

### macOS

Build from source on a Mac with Xcode Command Line Tools and [Rust via rustup](https://rustup.rs/). Use the native Rust toolchain for your Mac.

```sh
git clone https://github.com/alexzavalny/Emerald.git
cd Emerald
sh scripts/bundle-macos.sh
open /Applications/Emerald.app
```

The script installs or updates `/Applications/Emerald.app` and sets up the [command line](#command-line). The local build is signed but unnotarized.

On first launch, Emerald creates a sample folder at `~/Documents/Emerald` if it doesn’t already exist. Search for **Weekend hike**, zoom into **Checklist**, then follow the **Field notes** link in the full note.

> [!IMPORTANT]
> **⌘ O** opens your own folder in place. Emerald autosaves directly to its Markdown files. See [conflicts, trash, and recovery](docs/guide.md#local-files-and-recovery).

### iPhone and iPad

[Build with Xcode](#build-for-ios) for iOS 17 or later. Start in **Files → On My iPhone → Emerald**, or select **Choose vault folder…** to open an existing folder in iCloud Drive. Emerald has no sync service of its own.

On mobile you can edit blocks, follow backlinks, and browse saved queries. Creating queries, graph view, folding, persistent tabs, and AI generation are Mac features. [Read the mobile guide →](docs/guide.md#iphone-and-ipad)

## What lives on disk

Each note is a UTF-8 `.md` file. Its filename is the title, properties live in YAML front matter, and imported images use relative links to a nearby `Assets/` folder. A saved `.query` file holds the view settings. Deleting it leaves the notes intact.

Search, backlinks, and the graph use a local in-memory index. **[AI Generate](docs/guide.md#ai-generate)** is optional. When you generate text, Emerald sends your prompt and the current block’s text to OpenAI using your own API key, stored in macOS Keychain. API charges apply.

[Live Blocks](docs/guide.md#live-blocks) store a Markdown reference in the note. Type `/fide` to look up chess players through Lichess without an API key, or `/chess` for a player’s tournament results from your own API. On Mac, Emerald uses OMDb for searches and movie details. The OMDb key and cached data stay outside the vault.

## Command line

The `emerald` command works with the last folder opened on Mac, even when the app is closed. Put `~/.local/bin` on your `PATH`, then try these commands in the sample folder.

```sh
emerald search weekend
emerald read "Weekend hike"
emerald edit "Weekend hike" "- [ ] Charge the camera" "- [x] Charge the camera"
emerald set "Weekend hike" status Ready
```

Use `emerald --vault DIR` before a command to target another folder. Run `emerald --help` for all commands, or see [how to pipe output into a note](docs/guide.md#command-line).

## Development

Emerald shares a Rust core between the Mac editor, the CLI, and a SwiftUI app for iPhone and iPad.

| Path | Responsibility |
| --- | --- |
| [crates/core](crates/core) | Markdown, vault files, properties, links, and search |
| [apps/macos](apps/macos) | Mac editor and CLI |
| [apps/ios](apps/ios) | SwiftUI views and the UniFFI bridge to Rust |
| [assets](assets) | Artwork and starter notes |
| [scripts](scripts) | Build and installation scripts |

<details>
<summary><strong>Run and test on macOS</strong></summary>

On Apple Silicon, if Rust defaults to Intel, select the native toolchain with `export RUSTUP_TOOLCHAIN=stable-aarch64-apple-darwin`.

```sh
cargo run --locked --release
cargo run --locked --release -- /path/to/vault
cargo test --locked --release --workspace
cargo test --locked --release large_vault -- --ignored --nocapture
cargo clippy --locked --workspace --all-targets --release -- -D warnings
```

An explicit folder or Markdown file starts a temporary session and leaves the normal vault preference alone. Cargo builds the binary only. For every app build, run `sh scripts/bundle-macos.sh` and restart the installed copy. The script verifies the installed signature. If no Apple Development or Developer ID certificate is available, it signs ad hoc and Keychain may ask for access after each build.

</details>

### Build for iOS

On Apple Silicon, install Xcode, [XcodeGen](https://github.com/yonaskolb/XcodeGen), and the native stable Rust toolchain. From the repository root, run

```sh
rustup target add aarch64-apple-ios aarch64-apple-ios-sim --toolchain stable-aarch64-apple-darwin
sh scripts/build-ios.sh
open apps/ios/Emerald.xcodeproj
```

The script generates the project and checks that the app and tests compile for a device. Choose your team under **Signing & Capabilities**, select your device, then press **⌘ R** to run or **⌘ U** to test.

Edit [project.yml](apps/ios/project.yml) for project changes. Xcode rebuilds the Rust code on each build.
