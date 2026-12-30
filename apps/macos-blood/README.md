# Emerald in Blood

The macOS app of Emerald, written in Blood with `pkg/ui`.

```sh
sh ../../scripts/bundle-macos.sh   # builds, signs and installs /Applications/Emerald.app
blood test                         # runs all tests, without a window
emerald --help
```

| Folder | Contents |
| --- | --- |
| `src/core` | Notes, links, search, tables, properties and files. No interface |
| `src/live` | Movies, chess players and tournament results from the web |
| `src/gui` | A small immediate-mode layer over `pkg/ui`: text layout, fields, icons |
| `src/note` | The block editor |
| `src/app` | State, tabs, shortcuts and background work |
| `src/view` | Sidebar, toolbar, dialogs, graph, queries and settings |
| `src/tests` | Whole-interface tests |
| `src/cli.blood` | The command line |
| `src/mac`, `mac` | The few macOS calls that `pkg/ui` lacks, in Objective-C |
| `assets` | Hack, the font for code, and its license |
