# Emerald

A native Rust block editor for local Markdown folders on macOS. Launch `dist/Emerald.app`. First launch creates a small example vault in `~/Documents/Emerald` if that folder does not already exist. Use **⌘ O** to open your own folder in place.

## Writing

Click a paragraph to edit it. Press **Enter** to split a block, or **Backspace** at its start to remove formatting and then merge. Hover in the left margin to see the six-dot handle. Drag the handle to reorder blocks, or click it to change type, duplicate, delete, or copy a block link.

Choose **Zoom in** from any block’s six-dot menu to make it the editable root. A heading includes everything up to the next heading of the same or higher rank. Other blocks include their indented descendants. Press **Enter** at the end of a text root to add content underneath it. Use the breadcrumbs to return to an earlier view or the full note. Markdown source always opens the full note.

Type **/** at the start of a block for headings, tasks, tables, images, lists, quotes, code, and dividers. Type **[[** for note suggestions. Links support `[[Note]]`, `[[Note|label]]`, `[[Note#Heading]]`, and `[[Note#^id]]`. Copying a block link adds a visible Markdown anchor to the source file. Click an inactive link to open its target. Click a hashtag to search for it.

Type `/image` and press **Enter** to choose a PNG, JPEG or WebP file. You can also choose **Image** from a paragraph’s six-dot menu to insert a picture below it. Click a picture to edit its Markdown beneath the preview, or choose **Replace image** from its six-dot menu. A picture in the first block becomes the cover above the title.

## Tables

Click **Table** on an empty line or type `/table` and press **Enter**. The first header cell is ready for typing. Choose **Table** from a paragraph’s six-dot menu to insert a grid below it.

- Click any cell to edit it. **Tab** moves across, **Enter** moves down, and **Shift** reverses either direction. Moving past the end adds a row.
- Click **+ Row** or **+ Column** to grow the grid. Use a cell’s arrow or right-click to insert or delete a row or column, or change column alignment.
- Paste tab-separated spreadsheet cells into an empty line to create a table, or paste into a cell to fill from there. Use **Copy table** in the six-dot menu to copy cells back to a spreadsheet.
- Click **Exit table** or press **⌘ Enter** to continue writing below. Use **⌘ Z** to undo a change.

Tables are saved as Markdown with a header row. You can type a vertical bar directly in a cell. Emerald escapes it in the file. Existing tables keep their original spacing until you edit them.

## AI Generate

Open **Settings** with **⌘ ,** or from the **…** menu. Save, replace, or remove your OpenAI API key in macOS Keychain. API usage is billed separately.

Type **/ai** and press **Enter** on a new line, or choose **AI Generate** from a block’s six-dot menu. Enter a prompt or choose a suggestion. Generate sends the prompt and the current block’s text to GPT-5.4 mini with `store: false`. Descendants and the rest of the vault stay local. Review the preview, regenerate, or insert Markdown as one undoable edit. Closing a running request discards its result and may still incur charges.

## Shortcuts

| Keys | Action |
| --- | --- |
| ⌘ N / ⇧ ⌘ N | Create note / folder. A name like `Work/Plan` creates a nested note. |
| ⌘ K | Search titles, paths, note text, and tags |
| ⌘ T | Open or create today's note in `Journal` |
| ⌘ G | Toggle the graph. Click a node to open it. Scroll to zoom, drag to pan. |
| ⌘ [ / ⌘ ] | Back / forward |
| ⌘ D | Toggle favorite |
| ⌘ / | Switch between blocks and Markdown source |
| ⌘ B / ⌘ I | Bold / italic |
| ⌥ ⌘ → / ⌥ ⌘ ← | Zoom into the current block / return one level |
| Tab / ⇧ Tab | Indent / outdent |
| ⇧ ⌘ ↑ / ⇧ ⌘ ↓ | Move block |
| ⌘ Enter | Continue below a code block or table |
| ⌘ Z / ⇧ ⌘ Z | Undo / redo |
| ⌘ S / ⌘ R | Save now / rescan files |

Click the title to rename or move a note. The **…** menu also offers a copy, Finder, and trash. Moving or renaming leaves links in other files untouched. Update those links manually.

## Local files and recovery

- Each note is UTF-8 Markdown. Each line is a block, except for grouped triple-backtick code fences and Markdown tables. Blank lines are preserved. The filename provides the title. Source mode is available for whole-note edits and Markdown syntax outside the rendered subset.
- Emerald copies imported pictures to an `Assets` folder next to the note and writes relative Markdown links. Removing or replacing a block leaves the image file intact for other notes. When moving a note between folders, move the related assets or update its links.
- The in-memory index powers search, wiki backlinks, and graphs. Hidden entries and symbolic links are skipped. The app rescans on focus or **⌘ R**. Preferences for the last vault live in `~/Library/Application Support/Emerald/prefs.json`.
- After about 330 ms of inactivity, edits are saved through a temporary file in the same folder. If the file changed on disk, choose **Save copy** to keep both versions or **Reload** to discard local edits. On a forced app exit that reaches the exit handler with an unsaved conflict, check the app support folder for a recovered copy.
- Deleted notes move to the vault’s hidden `.trash` folder. In Finder press **⇧ ⌘ .** to show hidden files, then move the note back. Renaming and trashing require a filesystem supporting hard links.
- This MVP has no sync service, plugin runtime, or database. Opening an existing folder edits its files directly.

## Development

Use a native Rust toolchain for the Mac. On this Apple Silicon machine the system default Rust toolchain targets Intel, so select the installed arm64 toolchain when building.

```sh
export RUSTUP_TOOLCHAIN=stable-aarch64-apple-darwin
cargo run --locked --release
cargo run --locked --release -- /path/to/vault
cargo test --locked --release
cargo test --locked --release large_vault -- --ignored --nocapture
cargo clippy --locked --all-targets --release -- -D warnings
sh scripts/bundle-macos.sh
```

The optional path may also point to a Markdown file. Explicit paths leave the normal vault preference alone. The bundle script creates and verifies a local ad hoc signature. The build is for local use and has not been notarized.
