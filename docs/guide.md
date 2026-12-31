# Emerald user guide

[← README](../README.md) · [Shortcuts](#shortcuts) · [Files and recovery](#local-files-and-recovery) · [iPhone and iPad](#iphone-and-ipad)

Launch `/Applications/Emerald.app`. First launch creates a small example vault in `~/Documents/Emerald` if that folder does not already exist. Use **⌘ O** to open your own folder in place.

## Tabs

Opening a note adds a tab or switches to its existing tab. Use **+** or **⌘ K** to find a note, or **⌘ N** to create one. Hover over a tab to see its path. When the strip fills up, the down arrow lists all open tabs.

Click **×**, middle-click a tab, or press **⌘ W** to close it. The file stays in your folder. Emerald saves before leaving a note and keeps the tab open if saving fails. Each open note keeps its own undo history, zoom and source view while its file stays unchanged.

## Search

Press **⌘ K** and type the words you remember. For example, `weekend riga`, `riga weekend` and `weeknd` all find “Weekend in Riga”. Literal matches come first. Emerald then checks for all your words in any order across the note’s path and text, allowing gaps and small typos. Press **Enter** to open the result and reveal a matching block.

Words of 4–7 letters allow one typo. Words of 8–32 letters allow two. Swapping adjacent letters counts as one typo. Shorter or longer terms, numbers, #tags and Markdown punctuation keep literal matching. Search runs locally.

## Writing

Click a paragraph to edit it. Press **Enter** to split a block, or **Backspace** at its start to remove formatting and then merge. Hover in the left margin to see the six-dot handle. Drag the handle to reorder blocks, or click it to change type, duplicate, delete, or copy a block link.

Choose **Zoom in** from any block’s six-dot menu to make it the editable root. A heading includes everything up to the next heading of the same or higher rank. Other blocks include their indented descendants. Press **Enter** at the end of a text root to add content underneath it. Use the breadcrumbs to return to an earlier view or the full note. Markdown source always opens the full note.

Click the **chevron** beside a heading or a block with indented children to collapse or expand it. A green right arrow marks a collapsed branch. Nested folds stay in place when you reopen the parent. Use **… → Collapse all** or **Expand all** for the current view. Arrow keys skip hidden blocks, and following a link, search result or outline entry reveals its target. Moving a collapsed block moves its children with it.

Emerald remembers open tabs and folded sections in preferences for the last vault on normal launch. Folding leaves the Markdown unchanged. Opening an explicit path from the command line starts a separate temporary session.

Type **/** at the start of a block for headings, tasks, tables, images, lists, quotes, code, and dividers. Type **[[** for note suggestions. Links support `[[Note]]`, `[[Note|label]]`, `[[Note#Heading]]`, and `[[Note#^id]]`. Copying a block link adds a visible Markdown anchor to the source file. Click an inactive link to open its target. Click a hashtag to search for it.

Type `/image` and press **Enter** to choose a PNG, JPEG or WebP file. You can also choose **Image** from a paragraph’s six-dot menu to insert a picture below it. Pictures stay visible when clicked. Choose **Replace image** from the six-dot menu, or click an unavailable picture to replace it. Use **⌘ /** to edit the Markdown source.

Point at a note’s title and click **Cover** to put a picture above it. Point at the cover to change or remove it. Emerald saves it as the `cover` property, such as `cover: "Assets/Lake.png"`, relative to the note. iPhone and iPad don’t show covers yet.

## Live Blocks

On iPhone and iPad, tap **Live Blocks** in the writing toolbar or type `/imdb`, `/fide` or `/chess` on its own line and press Return. Tap a result to insert a card. Tap the card to see all rounds or details, open the source, refresh, copy the link or Markdown, change the selection or remove the block.

Open **Vault → Live Block Settings** on each device to enter your OMDb key and Chess-Results API base address without `/api/v1`. Both stay in local app preferences. FIDE works without configuration. The Markdown travels with your notes and each device keeps its own cache.

### FIDE

Choose **/ → Live Blocks → FIDE** or type `/fide` and press **Enter** on Mac. Search for a player by name, numeric FIDE ID or profile link. The picker shows federation and ID to help distinguish players with similar names. No API key is required.

Emerald saves a reference such as `![Magnus Carlsen](fide:1503014)`. The card links to the official FIDE profile. It shows the player’s title, federation, birth year, portrait and classical, rapid and blitz ratings when available. A dash means no rating was reported.

Player searches and IDs go to [Lichess](https://lichess.org/api#tag/FIDE), which provides FIDE rating list data and available photos. Emerald caches details for 24 hours and pictures for 30 days. Choose **Reload** from the six-dot or right-click menu to download both again. Cached cards remain readable offline.

### Chess results

On Mac, choose **/ → Live Blocks → Chess results** or type `/chess` and press **Enter**. Search by player name to list their tournaments, newest first, or paste a player’s link from Chess-Results.

Emerald saves a reference such as `![Jane Doe · Riga Open](chess-results:1234567/12)`: the tournament number, then the player’s starting number. The card shows the score, rank, performance and every round. A dash means the value is missing or the round has no result yet. Starting numbers can change before round 1, so check the name on cards added early.

Results come from your own Chess-Results API. On Mac, put its address, without `/api/v1`, in `~/Library/Application Support/Emerald/chess-results.url`, then reopen Emerald. Player searches and visible tournament and player numbers go to that address. Results are cached for an hour and stay readable offline. Choose **Reload** from the six-dot or right-click menu to update them sooner.

### IMDb

On Mac, choose **/ → Live Blocks → IMDb** or type `/imdb` and press **Enter**. Search by title, paste an IMDb title link, or enter an ID like `tt0133093`. Use the arrow keys and **Enter** to choose a result.

On Mac, set, replace or remove your [OMDb API key](https://www.omdbapi.com/apikey.aspx) in **Settings** (**⌘ ,**). Emerald saves it in a private plain-text file at `~/Library/Application Support/Emerald/omdb.key`. Searches and visible title IDs go to OMDb. Poster requests go to Amazon’s media host.

Only the reference is saved in the note, for example `![The Matrix](imdb:tt0133093)`. The card is read-only. Right-click it to reload, change the movie, copy the link or Markdown, or delete it. Click **IMDb ↗** to open the title.

Movie details are cached for seven days and posters for 30 days. Choose **Reload** from the six-dot or right-click menu to download both again. Older details stay visible while Emerald refreshes them or when you’re offline. Reloading a card leaves the note and its undo history untouched.

## Queries and properties

Hover over the note title and click **+ Property**. Enter a name and optional value, then press **Enter** to add it or **Esc** to cancel. Edit values below the title. Simple YAML fields are stored in the note itself. Enter a number, `true`, `false`, a JSON array of strings or plain text. Use **⌘ /** for nested YAML and multiline values.

Click **+** beside **Queries** in the sidebar to save a table of notes. Choose a folder including subfolders, filter by name, one property, or **Any property** (matches property names and values), and click a header to change the sort order. **+ Filter** adds another filter; notes must match all of them. **Columns** shows existing properties and lets you add a new column. Click a value to edit it, then press **Enter** to save or **Escape** to cancel. Click a note name to open it. **+ New note** creates a Markdown file in the selected folder.

Each `.query` file contains JSON view settings. Right-click a query to rename it or move it to the trash. Removing a query leaves all its notes intact.

## Secret notes

Choose **… → Encrypt with password…** to encrypt an open note. Each note has its own password. From then on the file holds only encrypted text below its front matter, which gains `encrypted: true`.

- **There is no way to recover a forgotten password.**
- The file name and all properties stay readable, also in queries. Pictures and other files in `Assets` are not encrypted.
- Opening the note asks for its password. On Mac it locks again when you open another note, close its tab, or choose **… → Lock**. On iPhone and iPad it locks when you go back or leave the app. On Mac it stays open while you use other apps.
- Search, backlinks and the graph ignore the encrypted text. Links inside it are not updated when another note moves.
- **… → Remove password** saves the note as plain Markdown again. To change the password, remove it and encrypt the note again.
- Encrypting replaces the file, but cannot erase older copies in backups, sync history or `.trash`.
- `emerald read` prints only the properties of a secret note, and `append` and `edit` refuse it.

The body is one line, `emerald-secret:1:` followed by base64 of a 16-byte salt, a 12-byte nonce and the text sealed with AES-256-GCM. The key is PBKDF2-HMAC-SHA256 of the password with 600,000 rounds.

## Tables

Click **Table** on an empty line or type `/table` and press **Enter**. The first header cell is ready for typing. Choose **Table** from a paragraph’s six-dot menu to insert a grid below it.

- Click any cell to edit it. **Tab** moves across, **Enter** moves down, and **Shift** reverses either direction. Moving past the end adds a row.
- Click **+ Row** or **+ Column** to grow the grid. Use a cell’s arrow or right-click to insert or delete a row or column, or change column alignment.
- Paste tab-separated spreadsheet cells into an empty line to create a table, or paste into a cell to fill from there. Use **Copy table** in the six-dot menu to copy cells back to a spreadsheet.
- Click **Exit table** or press **⌘ Enter** to continue writing below. Use **⌘ Z** to undo a change.

Tables are saved as Markdown with a header row. You can type a vertical bar directly in a cell. Emerald escapes it in the file. Existing tables keep their original spacing until you edit them.

## AI Generate

Open **Settings** with **⌘ ,** or from the **…** menu. Set **Appearance** to System, Light or Dark. Turn **Glass sidebar** off for a solid left panel. Save, replace, or remove your OpenAI API key in macOS Keychain. Emerald reads the key only when you generate text. API usage is billed separately.

Type **/ai** and press **Enter** on a new line, or choose **AI Generate** from a block’s six-dot menu. Enter a prompt or choose a suggestion. Generate sends the prompt and the current block’s text to GPT-5.4 mini with `store: false`. Descendants and the rest of the vault stay local. Review the preview, regenerate, or insert Markdown as one undoable edit. Closing a running request discards its result and may still incur charges.

## Command line

`emerald` lets scripts and coding agents work with the vault last opened in the app. The build script installs it at `~/.local/bin/emerald`. It works whether or not Emerald is running.

```sh
emerald search weekend riga
emerald read "Weekend hike"
emerald create "Projects/New idea" "First line"
git log -5 --oneline | emerald append "Work log" -
emerald edit "Weekend hike" "- [ ] Charge the camera" "- [x] Charge the camera"
emerald set "Weekend hike" status Done
```

Run `emerald --help` for every command. Use `--vault DIR` before the command for another folder. Results go to standard output. Errors go to standard error with exit status 1. Writes never overwrite a change made in the meantime. The app shows them when it regains focus or after **⌘ R**.

## Shortcuts

| Keys | Action |
| --- | --- |
| ⌘ N / ⇧ ⌘ N | Create note / folder. A name like `Work/Plan` creates a nested note. Right-click a folder and choose **New subfolder…** to create one inside it. |
| ⌘ K | Search titles, paths, note text, and tags |
| ⌘ W | Close the current tab or graph view |
| Control Tab / Shift Control Tab | Next / previous tab |
| ⌘ 1–9 | Select a tab by position |
| ⌥ ⌘ F | Collapse or expand the current block |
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

PNG, JPEG and WebP pictures appear in the sidebar’s **Files** list. Click one to view it, and press **⌘ W** to go back to your note. Drag a note, picture or folder in the list onto a folder to move it there, or onto the empty space below to move it to the top level. Press **Escape** to cancel. You can also click the title to rename or move a note. The **…** menu also offers a copy, Finder, and trash. Moving or renaming a note or folder updates `[[links]]`, Markdown links and picture paths across the vault, except inside code. Notes changed by another app in the meantime are left alone, and Emerald tells you how many. Saved queries keep their original folder.

## Local files and recovery

- Each note is UTF-8 Markdown. Each line is a block, except for grouped triple-backtick code fences and Markdown tables. Blank lines are preserved. The filename provides the title. Source mode is available for whole-note edits and Markdown syntax outside the rendered subset.
- Emerald copies imported pictures to an `Assets` folder next to the note and writes relative Markdown links. Removing or replacing a block leaves the image file intact for other notes. When a note moves to another folder, its pictures stay where they are and the links point back to them.
- The in-memory index powers search, wiki backlinks, and graphs. Hidden entries and symbolic links are skipped. The app rescans on focus or **⌘ R**. Preferences for the last vault live in `~/Library/Application Support/Emerald/prefs.json`.
- After about 330 ms of inactivity, edits are saved through a temporary file in the same folder. If the file changed on disk, choose **Save copy** to keep both versions or **Reload** to discard local edits. On a forced app exit that reaches the exit handler with an unsaved conflict, check the app support folder for a recovered copy.
- Deleted notes move to the vault’s hidden `.trash` folder. In Finder press **⇧ ⌘ .** to show hidden files, then move the note back. Renaming and trashing require a filesystem supporting hard links.
- This MVP has no sync service, plugin runtime, or database. Opening an existing folder edits its files directly.

## iPhone and iPad

Browse **Files**, **Recent** or **Favorites** and search the whole vault from any folder. Swipe right to favorite a note, or long-press a file or folder to rename, move or trash it. Use a vault-relative path to move an item. The calendar opens today's note in `Journal`. Favorites and recent notes are local to each device and vault. Open **Queries** to browse saved Mac queries. Tapping a column temporarily changes the sort order.

Tap to write. Swipe the keyboard toolbar sideways for links, photos, tables, indentation, block movement, focus and undo. Type `/h1`, `/h2`, `/h3`, `/task`, `/bullet`, `/number`, `/quote`, `/divider`, `/code` or `/table` on its own line and press Return. Tap a table to edit its grid or a photo to preview it. **Focus block** isolates a heading and its section or an item and its indented children. **Full note** returns to the entire document. Changing focus resets undo history.

Use the overlapping squares to switch notes. The note menu offers the outline, backlinks, simple YAML properties, Markdown source and sharing. Creating queries, the global graph, folding, persistent tabs and AI generation remain Mac features.

Notes live in the app's own folder, visible in Files under **On My iPhone → Emerald**. To use an existing vault, such as one in iCloud Drive, open the menu and pick **Choose vault folder…**. Edits are saved after a short pause and when you leave the note or the app. If the note was changed elsewhere in the meantime, your version is saved next to it as `Name (conflict).md`.
