use super::*;
use eframe::App as _;
use std::path::Path;

struct UiTest {
    app: App,
    ctx: Context,
}
impl UiTest {
    fn open(root: &Path) -> Self {
        let ctx = Context::default();
        setup(&ctx);
        let mut app = App::new(&ctx, Some(root.into()));
        let start = Instant::now();
        while app.scan.is_some() {
            assert!(start.elapsed() < Duration::from_secs(8));
            app.accept_scan();
            std::thread::yield_now();
        }
        let mut test = Self { app, ctx };
        test.frame(vec![]);
        test.frame(vec![]);
        test
    }
    fn frame(&mut self, events: Vec<Event>) {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 820.))),
            events,
            ..Default::default()
        };
        let _ = self.ctx.run(raw, |ctx| {
            self.app.update(ctx, &mut eframe::Frame::_new_kittest())
        });
    }
    fn key(&mut self, key: Key, modifiers: Modifiers) {
        for pressed in [true, false] {
            self.frame(vec![Event::Key {
                key,
                modifiers,
                physical_key: None,
                pressed,
                repeat: false,
            }]);
        }
        self.frame(vec![]);
    }
    fn type_text(&mut self, s: &str) {
        self.frame(vec![Event::Text(s.to_owned())]);
        self.frame(vec![]);
    }
    fn click(&mut self, p: Pos2) {
        self.frame(vec![Event::PointerMoved(p)]);
        for pressed in [true, false] {
            self.frame(vec![Event::PointerButton {
                pos: p,
                button: PointerButton::Primary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        self.frame(vec![]);
    }
}

#[test]
fn fuzzy_search_previews_and_reveals_folded_matches() {
    let root = tempfile::tempdir().unwrap();
    let source = "# Day one\r\n```\r\nline\r\n```\r\n## Day two\r\n| Stop | Time |\r\n| --- | --- |\r\n| Central market | Noon |\r\nWeekend in Riga";
    vault::create(root.path(), "A.md", b"Home").unwrap();
    vault::create(root.path(), "Trips.md", source.as_bytes()).unwrap();
    let mut t = UiTest::open(root.path());
    assert!(t.app.open("Trips.md", true));
    t.app.editor.fold_all(true);
    assert!(t.app.open("A.md", true));
    for (q, expected, block) in [
        ("riga weeknd", "Weekend in Riga", 4),
        ("market cetnral", "| Central market | Noon |", 3),
    ] {
        t.key(Key::K, Modifiers::COMMAND);
        t.type_text(q);
        assert_eq!(t.app.results.len(), 1);
        let hit = &t.app.results[0];
        assert_eq!(hit.preview(&t.app.idx.notes[&hit.path]), expected);
        t.key(Key::Enter, Modifiers::NONE);
        assert_eq!(t.app.prefs.current, "Trips.md");
        assert_eq!(t.app.editor.caret.0, block);
        assert!(!t.app.editor.doc.blocks[0].folded);
        assert!(!t.app.editor.doc.blocks[2].folded);
        assert_eq!(t.app.editor.markdown(), source);
        t.app.editor.fold_all(true);
    }
    assert_eq!(t.app.prefs.tabs, ["A.md", "Trips.md"]);
}

#[test]
fn nested_folds_skip_hidden_blocks_and_reveal_links() {
    let root = tempfile::tempdir().unwrap();
    let source = "# Plans\n- Hike\n  - Lake ^lake\n- Cycle\n# Notes\nDetails";
    vault::create(root.path(), "A.md", source.as_bytes()).unwrap();
    let mut t = UiTest::open(root.path());
    t.click(pos2(275., 210.));
    assert!(t.app.editor.doc.blocks[1].folded);
    t.click(pos2(275., 171.));
    assert!(t.app.editor.doc.blocks[0].folded);
    t.click(pos2(275., 171.));
    assert!(!t.app.editor.doc.blocks[0].folded);
    assert!(t.app.editor.doc.blocks[1].folded);
    t.click(pos2(370., 210.));
    t.key(Key::ArrowDown, Modifiers::NONE);
    assert_eq!(t.app.editor.caret.0, 3);
    t.key(Key::ArrowUp, Modifiers::NONE);
    assert_eq!(t.app.editor.caret.0, 1);
    t.app.editor.fold_all(true);
    t.frame(vec![]);
    assert_eq!(t.app.editor.doc.folds().len(), 3);
    t.app.follow(&t.ctx, "A#^lake".into());
    t.frame(vec![]);
    assert!(!t.app.editor.doc.blocks[0].folded);
    assert!(!t.app.editor.doc.blocks[1].folded);
    assert!(t.app.editor.doc.blocks[4].folded);
    assert_eq!(t.app.editor.markdown(), source);
    assert!(t.app.dirty.is_none());
    t.app.editor.fold_all(false);
    assert!(t.app.editor.doc.folds().is_empty());
}

#[test]
fn folding_moves_with_content_and_survives_source_edits() {
    let root = tempfile::tempdir().unwrap();
    let source = "# A\nFirst\n# B\nSecond\n";
    vault::create(root.path(), "A.md", source.as_bytes()).unwrap();
    let mut t = UiTest::open(root.path());
    t.app.editor.fold_all(true);
    t.frame(vec![]);
    t.click(pos2(380., 170.));
    t.key(Key::ArrowDown, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(t.app.editor.markdown(), "# B\nSecond\n\n# A\nFirst");
    t.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.app.editor.markdown(), source);
    assert!(t.app.editor.doc.blocks[0].folded);
    t.key(Key::F, Modifiers::COMMAND | Modifiers::ALT);
    assert!(!t.app.editor.doc.blocks[0].folded);
    assert!(t.app.dialog.is_none());
    t.key(Key::Slash, Modifiers::COMMAND);
    t.app
        .editor
        .source
        .as_mut()
        .unwrap()
        .insert_str(0, "Intro\n");
    t.key(Key::Slash, Modifiers::COMMAND);
    assert!(t.app.editor.doc.blocks[3].folded);
    t.key(Key::K, Modifiers::COMMAND);
    t.type_text("Second");
    t.key(Key::Enter, Modifiers::NONE);
    assert!(!t.app.editor.doc.blocks[3].folded);
}

#[test]
fn tab_clicks_shortcuts_and_conflict_protection() {
    let root = tempfile::tempdir().unwrap();
    let a = root.path().join("A.md");
    fs::write(&a, "").unwrap();
    vault::create(root.path(), "B.md", b"Bee").unwrap();
    let mut t = UiTest::open(root.path());
    t.type_text("Alpha");
    t.click(pos2(560., 25.));
    assert!(t.app.dialog == Some(Dialog::Search));
    t.type_text("Bee");
    t.key(Key::Enter, Modifiers::NONE);
    assert_eq!(fs::read_to_string(&a).unwrap(), "Alpha");
    assert_eq!(t.app.prefs.tabs, ["A.md", "B.md"]);
    t.click(pos2(414., 25.));
    assert_eq!(t.app.prefs.current, "A.md");
    t.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.app.editor.markdown(), "");
    t.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(t.app.editor.markdown(), "Alpha");
    t.key(Key::Tab, Modifiers::CTRL);
    assert_eq!(t.app.prefs.current, "B.md");
    t.key(Key::Slash, Modifiers::COMMAND);
    t.key(Key::Tab, Modifiers::CTRL | Modifiers::SHIFT);
    assert_eq!(t.app.prefs.current, "A.md");
    t.key(Key::Num2, Modifiers::COMMAND);
    assert_eq!(t.app.editor.source.as_deref(), Some("Bee"));
    assert!(t.app.open("A.md", true));
    assert_eq!(t.app.prefs.tabs, ["A.md", "B.md"]);
    t.frame(vec![]);
    assert_eq!(t.app.editor.markdown(), "Alpha");
    t.key(Key::End, Modifiers::NONE);
    t.type_text("!");
    assert_eq!(t.app.editor.markdown(), "Alpha!");
    fs::write(&a, "external").unwrap();
    t.key(Key::W, Modifiers::COMMAND);
    assert!(t.app.failed);
    assert_eq!(t.app.prefs.current, "A.md");
    t.key(Key::Num2, Modifiers::COMMAND);
    assert_eq!(t.app.editor.markdown(), "Alpha!");
    assert_eq!(fs::read_to_string(&a).unwrap(), "external");
    t.app.prompt(Dialog::Reload, "");
    assert!(t.app.submit(&t.ctx));
    t.app.dialog = None;
    t.frame(vec![]);
    t.click(pos2(525., 25.));
    assert_eq!(t.app.prefs.current, "B.md");
    assert_eq!(t.app.prefs.tabs, ["B.md"]);
    t.key(Key::W, Modifiers::COMMAND);
    assert!(t.app.prefs.current.is_empty());
    assert!(t.app.prefs.tabs.is_empty());
    assert!(a.is_file());
    t.key(Key::G, Modifiers::COMMAND);
    assert!(t.app.graph);
    t.key(Key::W, Modifiers::COMMAND);
    assert!(!t.app.graph);
    assert!(t.app.prefs.tabs.is_empty());
    assert!(t.app.open("A.md", true));
    assert_eq!(t.app.editor.markdown(), "external");
}

#[test]
fn overflow_tabs_stay_in_place_and_close_independently() {
    let root = tempfile::tempdir().unwrap();
    for i in 1..=8 {
        vault::create(root.path(), &format!("Note {i}.md"), b"Body").unwrap();
    }
    let mut t = UiTest::open(root.path());
    for i in 2..=8 {
        assert!(t.app.open(&format!("Note {i}.md"), true));
    }
    t.frame(vec![]);
    t.click(pos2(400., 25.));
    assert_eq!(t.app.prefs.current, "Note 4.md");
    t.click(pos2(535., 25.));
    assert_eq!(t.app.prefs.current, "Note 5.md");
    t.click(pos2(463., 25.));
    assert_eq!(t.app.prefs.current, "Note 5.md");
    assert!(!t.app.prefs.tabs.iter().any(|p| p == "Note 4.md"));
    assert_eq!(t.app.parked.len(), 6);
    t.click(pos2(1058., 25.));
    assert!(Popup::is_any_open(&t.ctx));
    t.key(Key::Escape, Modifiers::NONE);
    t.key(Key::Num1, Modifiers::COMMAND);
    assert_eq!(t.app.prefs.current, "Note 1.md");
    t.key(Key::Tab, Modifiers::CTRL | Modifiers::SHIFT);
    assert_eq!(t.app.prefs.current, "Note 8.md");
}

#[test]
fn window_title_follows_the_open_note() {
    let root = tempfile::tempdir().unwrap();
    vault::create(root.path(), "A.md", b"Ay").unwrap();
    vault::create(root.path(), "Work/B.md", b"Bee").unwrap();
    let mut t = UiTest::open(root.path());
    let sent = |t: &mut UiTest, shown: &str| {
        let mut raw = RawInput::default();
        raw.viewports.entry(ViewportId::ROOT).or_default().title = Some(shown.into());
        let out = t.ctx.run(raw, |ctx| {
            t.app.update(ctx, &mut eframe::Frame::_new_kittest())
        });
        out.viewport_output[&ViewportId::ROOT]
            .commands
            .iter()
            .find_map(|c| match c {
                ViewportCommand::Title(s) => Some(s.clone()),
                _ => None,
            })
    };
    assert!(t.app.open("Work/B.md", true));
    assert_eq!(sent(&mut t, "A").as_deref(), Some("B"));
    assert_eq!(sent(&mut t, "B"), None);
    t.app.clear_note();
    assert_eq!(sent(&mut t, "B").as_deref(), Some("Emerald"));
}

#[test]
fn tab_session_rename_trash_and_external_changes() {
    let root = tempfile::tempdir().unwrap();
    let source = "# Title\nFirst\n## Sub\nChild\n# Next";
    vault::create(root.path(), "A.md", source.as_bytes()).unwrap();
    vault::create(root.path(), "B.md", b"Bee").unwrap();
    let mut t = UiTest::open(root.path());
    t.app.editor.toggle_fold(2);
    t.app.editor.zoom_in(0);
    assert!(t.app.open("B.md", true));
    assert!(t.app.open("A.md", true));
    assert_eq!(t.app.editor.visible_blocks(), 0..4);
    assert!(t.app.editor.doc.blocks[2].folded);
    t.app.prompt(Dialog::Rename, "");
    t.app.query = "Work/New".into();
    assert!(t.app.submit(&t.ctx));
    assert_eq!(t.app.prefs.tabs, ["Work/New.md", "B.md"]);
    t.app.persist();
    let json = serde_json::to_string(&t.app.prefs).unwrap();
    assert!(!json.contains("Sub"));
    let mut t = UiTest::open(root.path());
    t.app.prefs = serde_json::from_str(&json).unwrap();
    t.app.idx = Index::default();
    t.app.refresh(&t.ctx);
    while t.app.scan.is_some() {
        t.app.accept_scan();
        std::thread::yield_now();
    }
    assert_eq!(t.app.prefs.current, "Work/New.md");
    assert!(t.app.editor.doc.blocks[2].folded);
    assert!(t.app.open("B.md", true));
    fs::write(root.path().join("Work/New.md"), format!("Intro\n{source}")).unwrap();
    assert!(t.app.open("Work/New.md", true));
    assert_eq!(t.app.editor.doc.blocks[0].label(), "Intro");
    assert!(t.app.editor.doc.blocks[3].folded);
    t.app.prompt(Dialog::Delete, "");
    assert!(t.app.submit(&t.ctx));
    assert_eq!(t.app.prefs.current, "B.md");
    assert_eq!(t.app.prefs.tabs, ["B.md"]);
    assert!(t.app.prefs.folds.is_empty());
}

#[test]
fn edit_save_and_reopen() {
    let root = tempfile::tempdir().unwrap();
    vault::create(root.path(), "Ideas.md", b"Creative prompt").unwrap();
    let mut t = UiTest::open(root.path());
    t.key(Key::N, Modifiers::COMMAND);
    assert!(t.app.dialog == Some(Dialog::New));
    t.type_text("Work/Quick note");
    assert_eq!(t.app.query, "Work/Quick note");
    t.key(Key::Enter, Modifiers::NONE);
    assert_eq!(t.app.prefs.current, "Work/Quick note.md");
    t.type_text("## ");
    t.type_text("Первая идея");
    t.key(Key::Enter, Modifiers::NONE);
    t.type_text("/to");
    t.key(Key::Enter, Modifiers::NONE);
    t.type_text("Read [[Ide");
    t.key(Key::Enter, Modifiers::NONE);
    let expected = "## Первая идея\n- [ ] Read [[Ideas]]";
    assert_eq!(t.app.editor.markdown(), expected);
    t.key(Key::ArrowUp, Modifiers::COMMAND | Modifiers::SHIFT);
    assert!(t.app.editor.markdown().starts_with("- [ ]"));
    t.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.app.editor.markdown(), expected);
    t.key(Key::S, Modifiers::COMMAND);
    let path = root.path().join("Work/Quick note.md");
    assert_eq!(fs::read_to_string(&path).unwrap(), expected);
    t.key(Key::K, Modifiers::COMMAND);
    t.type_text("Creative prompt");
    assert_eq!(t.app.results.len(), 1);
    assert_eq!(t.app.results[0].path, "Ideas.md");
    t.key(Key::Enter, Modifiers::NONE);
    assert_eq!(t.app.prefs.current, "Ideas.md");
    assert_eq!(t.app.backlinks.len(), 1);
    let t = UiTest::open(&path);
    assert_eq!(t.app.editor.markdown(), expected);
}

#[test]
fn pointer_and_conflict_recovery() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("A.md");
    fs::write(&path, "- [ ] Task\nSee [[Ideas]]").unwrap();
    fs::write(root.path().join("Ideas.md"), "Ideas here").unwrap();
    let mut t = UiTest::open(&path);
    t.click(pos2(297., 152.));
    assert_eq!(t.app.editor.markdown(), "- [x] Task\nSee [[Ideas]]");
    t.click(pos2(345., 184.));
    assert_eq!(t.app.prefs.current, "Ideas.md");
    assert_eq!(
        fs::read_to_string(&path).unwrap(),
        "- [x] Task\nSee [[Ideas]]"
    );
    t.click(pos2(440., 152.));
    t.type_text("!");
    assert_eq!(t.app.editor.markdown(), "Ideas here!");
    fs::write(root.path().join("Ideas.md"), "external edit").unwrap();
    t.key(Key::S, Modifiers::COMMAND);
    assert!(t.app.failed);
    t.app.prompt(Dialog::Copy, "");
    assert!(t.app.submit(&t.ctx));
    assert_eq!(
        fs::read_to_string(root.path().join("Ideas.md")).unwrap(),
        "external edit"
    );
    assert_eq!(
        fs::read_to_string(root.path().join("Ideas copy.md")).unwrap(),
        "Ideas here!"
    );
}

#[test]
#[ignore = "local release performance check"]
fn large_vault() {
    let temp = tempfile::tempdir().unwrap();
    for i in 0..10_000 {
        fs::write(
            temp.path().join(format!("Note {i}.md")),
            format!(
                "## Entry {i}\n{}\n[[Note {}]]",
                "Testing local notes. ".repeat(45),
                i / 2
            ),
        )
        .unwrap();
    }
    let start = Instant::now();
    let idx = Index::scan(temp.path());
    let scan = start.elapsed();
    assert_eq!(idx.notes.len(), 10000);
    let start = Instant::now();
    for _ in 0..25 {
        assert_eq!(idx.search("Entry 9876").len(), 1);
    }
    let search = start.elapsed() / 25;
    let start = Instant::now();
    for _ in 0..25 {
        assert_eq!(idx.search("tseting").len(), 10_000);
    }
    let fuzzy = start.elapsed() / 25;
    let mut test = UiTest::open(temp.path());
    let start = Instant::now();
    for _ in 0..60 {
        test.frame(vec![])
    }
    println!(
        "10,000 notes: scan {scan:?}, search {search:?}, fuzzy {fuzzy:?}, idle UI layout {:?} per frame",
        start.elapsed() / 60
    );
}

#[test]
fn drag_block_and_follow_anchor() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("A.md");
    fs::write(&path, "First\nSecond\nThird").unwrap();
    let mut t = UiTest::open(&path);
    let from = pos2(275., 152.);
    let dest = pos2(360., 220.);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    t.frame(vec![Event::PointerMoved(from)]);
    t.frame(vec![button(from, true)]);
    t.frame(vec![Event::PointerMoved(dest)]);
    t.frame(vec![button(dest, false)]);
    t.frame(vec![]);
    assert_eq!(t.app.editor.markdown(), "Second\nThird\nFirst");
    let id = t.app.editor.doc.reference_block(2);
    assert_eq!(t.app.editor.doc.reference_block(2), id);
    t.app.editor.doc.move_range(2..3, 1);
    assert!(t.app.save());
    let mut t = UiTest::open(&path);
    t.app.follow(&t.ctx, format!("A#^{id}"));
    assert_eq!(t.app.editor.jump, Some(1));
    assert_eq!(t.app.editor.doc.blocks[1].label(), "First");
}

#[test]
fn source_paste_and_trash() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("A.md");
    fs::write(&path, "").unwrap();
    let mut t = UiTest::open(&path);
    let pasted = "# Hello\n- One\n- Two\n\n> Quote";
    t.frame(vec![Event::Paste(pasted.into())]);
    t.frame(vec![]);
    assert_eq!(t.app.editor.markdown(), pasted);
    assert_eq!(t.app.editor.doc.blocks.len(), 5);
    t.key(Key::Slash, Modifiers::COMMAND);
    assert_eq!(t.app.editor.source.as_deref(), Some(pasted));
    t.click(pos2(555., 90.));
    t.key(Key::A, Modifiers::COMMAND);
    t.type_text("## Replaced");
    t.key(Key::Slash, Modifiers::COMMAND);
    assert_eq!(t.app.editor.markdown(), "## Replaced");
    t.app.prompt(Dialog::Rename, "");
    t.app.query = "Folder/B".into();
    assert!(t.app.submit(&t.ctx));
    assert!(!path.exists());
    assert_eq!(
        fs::read_to_string(root.path().join("Folder/B.md")).unwrap(),
        "## Replaced"
    );
    t.app.prompt(Dialog::Delete, "");
    assert!(t.app.submit(&t.ctx));
    assert!(t.app.prefs.current.is_empty());
    assert_eq!(fs::read_dir(root.path().join(".trash")).unwrap().count(), 1);
}

#[test]
fn autosave_typing_and_daily_note() {
    let root = tempfile::tempdir().unwrap();
    let mut t = UiTest::open(root.path());
    t.key(Key::T, Modifiers::COMMAND);
    let path = root.path().join(&t.app.prefs.current);
    assert_eq!(path.parent(), Some(root.path().join("Journal").as_path()));
    for c in "- [ ] Review".chars() {
        t.type_text(&c.to_string())
    }
    assert_eq!(
        t.app.editor.doc.blocks[0].kind(),
        document::Kind::Task(false)
    );
    t.app.dirty = Some(Instant::now() - Duration::from_secs(1));
    t.frame(vec![]);
    assert_eq!(fs::read_to_string(&path).unwrap(), "- [ ] Review");
    t.key(Key::T, Modifiers::COMMAND);
    assert_eq!(t.app.idx.notes.len(), 1);
    assert_eq!(t.app.editor.markdown(), "- [ ] Review");
}

#[test]
fn rapid_typing_across_blocks() {
    let root = tempfile::tempdir().unwrap();
    fs::write(root.path().join("Typing.md"), "").unwrap();
    let mut t = UiTest::open(root.path());
    t.frame(vec![
        Event::Text("before".into()),
        Event::Key {
            key: Key::Enter,
            modifiers: Modifiers::NONE,
            physical_key: None,
            pressed: true,
            repeat: false,
        },
        Event::Text("after".into()),
    ]);
    t.frame(vec![]);
    t.frame(vec![]);
    assert_eq!(t.app.editor.markdown(), "before\nafter");
}

#[test]
fn image_import_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("Vault");
    let note = "Journal/A.md";
    vault::create(&root, note, b"Keep this paragraph").unwrap();
    vault::create(&root, "Journal/Assets/Lake view.png", b"earlier photo").unwrap();
    let path = dir.path().join("Lake view.png");
    let mut t = UiTest::open(&root);
    fs::write(&path, b"invalid").unwrap();
    assert!(
        t.app
            .editor
            .insert_image(&t.ctx, &root, note, 1..1, &path)
            .is_err()
    );
    assert_eq!(t.app.editor.markdown(), "Keep this paragraph");
    let png = include_bytes!("../../../assets/Alpine.png");
    fs::write(&path, png).unwrap();
    t.app
        .editor
        .insert_image(&t.ctx, &root, note, 1..1, &path)
        .unwrap();
    let expected = "Keep this paragraph\n![Lake view](Assets/Lake%20view-2.png)";
    assert_eq!(t.app.editor.markdown(), expected);
    assert_eq!(
        fs::read(root.join("Journal/Assets/Lake view.png")).unwrap(),
        b"earlier photo"
    );
    assert_eq!(
        fs::read(root.join("Journal/Assets/Lake view-2.png")).unwrap(),
        png
    );
    t.app.editor.undo(false);
    assert_eq!(t.app.editor.markdown(), "Keep this paragraph");
    t.app.editor.undo(true);
    assert!(t.app.save());
    fs::remove_file(path).unwrap();
    let mut t = UiTest::open(&root);
    assert_eq!(t.app.editor.markdown(), expected);
    assert_eq!(t.app.editor.doc.blocks[1].kind(), document::Kind::Image);
    t.click(pos2(400., 206.));
    assert!(!t.ctx.wants_keyboard_input());
    assert_eq!(t.app.editor.markdown(), expected);
    let out = t.ctx.run(RawInput::default(), |ctx| {
        t.app.update(ctx, &mut eframe::Frame::_new_kittest())
    });
    let meshes = t.ctx.tessellate(out.shapes, out.pixels_per_point);
    assert!(meshes.iter().any(|p| {
        matches!(&p.primitive, epaint::Primitive::Mesh(m) if m.texture_id != TextureId::default())
    }));
}

#[test]
fn image_command_requests_picker_without_changing_note() {
    let dir = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    setup(&ctx);
    let mut editor = Editor::new("");
    let mut action = None;
    let enter = Event::Key {
        key: Key::Enter,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    for events in [
        vec![],
        vec![Event::Text("/image".into())],
        vec![],
        vec![enter],
    ] {
        let _ = ctx.run(
            RawInput {
                events,
                ..Default::default()
            },
            |ctx| {
                CentralPanel::default().show(ctx, |ui| {
                    if let Some(a) = editor.show(
                        ui,
                        dir.path(),
                        "Test.md",
                        &Index::default(),
                        &mut live::Live::new(),
                    ) {
                        action = Some(a);
                    }
                });
            },
        );
    }
    assert!(matches!(action,Some(Action::PickImage(range)) if range== (0..1)));
    assert_eq!(editor.markdown(), "/image");
}

#[test]
fn outline_ranges_and_navigation() {
    let source = "intro\n# A\ntext\n## B\n### C\n- task\n  child\n\n    nested\n- peer\n## D\n```\n# code\n```\n# E";
    let mut e = Editor::new(source);
    e.zoom_in(1);
    assert_eq!(e.visible_blocks(), 1..12);
    e.zoom_in(3);
    assert_eq!(e.visible_blocks(), 3..10);
    e.zoom_in(5);
    assert_eq!(e.visible_blocks(), 5..9);
    e.zoom_in(8);
    assert_eq!(e.visible_blocks(), 8..9);
    e.zoom_out();
    assert_eq!(e.visible_blocks(), 5..9);
    e.toggle_source();
    assert_eq!(e.visible_blocks(), 0..13);
    assert_eq!(e.markdown(), source);
    assert!(!e.changed);
}

#[test]
fn zoom_edit_and_return() {
    let root = tempfile::tempdir().unwrap();
    let source = "before\n# Heading\nleaf\n# Next";
    vault::create(root.path(), "Outline.md", source.as_bytes()).unwrap();
    let mut t = UiTest::open(root.path());
    assert!(t.app.open("Outline.md", true));
    let zoom = Modifiers::COMMAND | Modifiers::ALT;
    t.app.editor.caret = document::Caret(1, 7);
    t.key(Key::ArrowRight, zoom);
    assert_eq!(t.app.editor.visible_blocks(), 1..3);
    t.key(Key::ArrowRight, Modifiers::NONE);
    t.key(Key::ArrowRight, zoom);
    assert_eq!(t.app.editor.visible_blocks(), 2..3);
    t.key(Key::Backspace, Modifiers::NONE);
    t.key(Key::ArrowUp, Modifiers::SHIFT | Modifiers::COMMAND);
    assert_eq!(t.app.editor.markdown(), source);
    t.key(Key::End, Modifiers::NONE);
    t.key(Key::Delete, Modifiers::NONE);
    assert_eq!(t.app.editor.markdown(), source);
    t.key(Key::Enter, Modifiers::NONE);
    t.type_text("child");
    assert_eq!(
        t.app.editor.markdown(),
        "before\n# Heading\nleaf\n  child\n# Next"
    );
    assert_eq!(t.app.editor.visible_blocks(), 2..4);
    t.key(Key::ArrowLeft, zoom);
    assert_eq!(t.app.editor.visible_blocks(), 1..4);
    t.key(Key::ArrowLeft, zoom);
    assert_eq!(t.app.editor.visible_blocks(), 0..5);
}

#[test]
fn ai_settings_and_slash_command_keep_credentials_out_of_notes() {
    let root = tempfile::tempdir().unwrap();
    vault::create(root.path(), "Ideas.md", b"Original").unwrap();
    let mut t = UiTest::open(root.path());
    t.key(Key::Comma, Modifiers::COMMAND);
    assert!(t.app.ai.is_some());
    t.type_text("fake-key");
    t.key(Key::Escape, Modifiers::NONE);
    assert!(t.app.ai.is_none());
    assert_eq!(t.app.editor.markdown(), "Original");
    t.key(Key::N, Modifiers::COMMAND);
    t.type_text("Draft");
    t.key(Key::Enter, Modifiers::NONE);
    t.type_text("/ai");
    t.key(Key::Enter, Modifiers::NONE);
    assert!(t.app.ai.is_some());
    t.type_text("fake-key");
    assert_eq!(t.app.editor.markdown(), "");
}

#[test]
fn generated_markdown_is_one_edit() {
    let mut e = Editor::new("# Plan\nNext");
    e.insert_generated(0, "- [ ] One\n- Two");
    assert_eq!(e.markdown(), "# Plan\n- [ ] One\n- Two\nNext");
    e.undo(false);
    assert_eq!(e.markdown(), "# Plan\nNext");
    let mut e = Editor::new("Root\nNext");
    e.zoom_in(0);
    e.insert_generated(0, "First\nSecond");
    assert_eq!(e.markdown(), "Root\n  First\n  Second\nNext");
    assert_eq!(e.visible_blocks(), 0..3);
    let mut e = Editor::new("  - ");
    e.insert_generated(0, "Idea");
    assert_eq!(e.markdown(), "  - Idea");
}

#[test]
fn markdown_tables_round_trip_without_touching_other_blocks() {
    use document::{Document, Kind};
    let text = "Before\r\n  City | Food | Price \r\n  :-- | :-: | ----:\r\n  Rīga | Tea \\| coffee | €2\r\n  Oslo | [[Food|Lunch]] | €8\r\nAfter\r\n";
    let doc = Document::new(text);
    assert_eq!(doc.markdown(), text);
    assert_eq!(doc.blocks.len(), 4);
    let b = &doc.blocks[1];
    assert_eq!(b.kind(), Kind::Table);
    assert_eq!(b.indent(), "  ");
    let t = b.table.as_ref().unwrap();
    assert_eq!(t.delimiters, [":--", ":-:", "----:"]);
    assert_eq!(t.rows[1], ["Rīga", "Tea | coffee", "€2"]);
    assert_eq!(t.rows[2][1], "[[Food|Lunch]]");
    let canonical = format!("  {}", t.markdown("  "));
    assert_eq!(Document::new(&canonical).blocks[0].table, b.table);
    assert_eq!(
        Document::new(&format!("{canonical}\n{canonical}"))
            .blocks
            .len(),
        2
    );
    for other in [
        "a | b\n---\ntext",
        "| a | b |\n| :--: | nope |",
        "| a | b |\n| -- |",
        "before [[A|alias]]\n---",
        "```md\n| a | b |\n| --- | --- |\n```",
    ] {
        let doc = Document::new(other);
        assert!(doc.blocks.iter().all(|b| b.kind() != Kind::Table));
        assert_eq!(doc.markdown(), other);
    }
    let mut t = table::Table::blank();
    t.rows[1] = vec![r"a\|b".into(), r"\\share".into(), "字 | ☀".into()];
    assert_eq!(
        *Document::new(&t.markdown("")).blocks[0]
            .table
            .as_ref()
            .unwrap()
            .as_ref(),
        t
    );
}

#[test]
fn table_command_keyboard_undo_exit_and_reopen() {
    let dir = tempfile::tempdir().unwrap();
    vault::create(dir.path(), "A.md", b"").unwrap();
    let mut t = UiTest::open(dir.path());
    t.type_text("/table");
    t.key(Key::Enter, Modifiers::NONE);
    assert_eq!(t.app.editor.doc.word_count(), 0);
    t.type_text("First ");
    t.type_text("name");
    t.key(Key::Tab, Modifiers::NONE);
    t.type_text("City");
    t.key(Key::Enter, Modifiers::NONE);
    t.type_text("Rīga");
    t.key(Key::Tab, Modifiers::SHIFT);
    t.type_text("Anna");
    t.key(Key::Enter, Modifiers::NONE);
    t.type_text("Tom | Tim");
    t.key(Key::Z, Modifiers::COMMAND);
    let table = t.app.editor.doc.blocks[0].table.as_ref().unwrap();
    assert_eq!(table.rows[0], ["First name", "City", ""]);
    assert_eq!(table.rows[1], ["Anna", "Rīga", ""]);
    assert_eq!(table.rows[2][0], "");
    t.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    t.key(Key::Tab, Modifiers::NONE);
    t.key(Key::Tab, Modifiers::NONE);
    t.key(Key::Tab, Modifiers::NONE);
    t.type_text("New row");
    t.key(Key::Enter, Modifiers::COMMAND);
    t.type_text("After");
    let expected = "| First name | City |  |\n| --- | --- | --- |\n| Anna | Rīga |  |\n| Tom \\| Tim |  |  |\n| New row |  |  |\nAfter";
    assert_eq!(t.app.editor.markdown(), expected);
    t.key(Key::S, Modifiers::COMMAND);
    let mut t = UiTest::open(dir.path());
    assert_eq!(t.app.editor.markdown(), expected);
    assert_eq!(t.app.editor.doc.blocks.len(), 2);
    assert_eq!(t.app.words, 11);
    t.key(Key::Slash, Modifiers::COMMAND);
    assert_eq!(t.app.editor.source.as_deref(), Some(expected));
    t.key(Key::Slash, Modifiers::COMMAND);
    assert_eq!(
        t.app.editor.doc.blocks[0].table.as_ref().unwrap().rows[2][0],
        "Tom | Tim"
    );
}

#[test]
fn table_paste_grows_cells_in_one_edit_and_preserves_links() {
    let dir = tempfile::tempdir().unwrap();
    vault::create(dir.path(), "A.md", b"").unwrap();
    vault::create(dir.path(), "B.md", b"Note").unwrap();
    let mut t = UiTest::open(dir.path());
    t.frame(vec![Event::Paste("Name\tCount\r\nTea\t2\r\n".into())]);
    t.frame(vec![]);
    let before = "| Name | Count |\n| --- | --- |\n| Tea | 2 |";
    assert_eq!(t.app.editor.markdown(), before);
    t.key(Key::Tab, Modifiers::NONE);
    t.key(Key::Enter, Modifiers::NONE);
    t.frame(vec![Event::Paste("4\t[[B|Source]]\n9\t✓".into())]);
    t.frame(vec![]);
    let expected =
        "| Name | Count |  |\n| --- | --- | --- |\n| Tea | 4 | [[B\\|Source]] |\n|  | 9 | ✓ |";
    assert_eq!(t.app.editor.markdown(), expected);
    t.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.app.editor.markdown(), before);
    t.key(Key::Z, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(t.app.editor.markdown(), expected);
    t.key(Key::S, Modifiers::COMMAND);
    assert_eq!(t.app.idx.backlinks("B.md").len(), 1);
    let mut t = UiTest::open(dir.path());
    t.click(pos2(780., 210.));
    assert_eq!(t.app.prefs.current, "B.md");
}

#[test]
fn table_mouse_edit_resize_and_menu() {
    let dir = tempfile::tempdir().unwrap();
    let source = "| Name | Cost |\n| --- | ---: |\n| Tea | 2 |";
    vault::create(dir.path(), "A.md", source.as_bytes()).unwrap();
    let mut t = UiTest::open(dir.path());
    t.click(pos2(324., 250.));
    t.type_text("Bread");
    t.click(pos2(401., 288.));
    t.type_text("Description");
    assert_eq!(
        t.app.editor.markdown(),
        "| Name | Cost | Description |\n| --- | ---: | --- |\n| Tea | 2 |  |\n| Bread |  |  |"
    );
    t.click(pos2(401., 209.));
    t.key(Key::A, Modifiers::COMMAND);
    t.type_text("Coffee");
    t.click(pos2(504., 209.));
    t.frame(vec![]);
    t.click(pos2(649., 245.));
    assert!(!Popup::is_any_open(&t.ctx));
    assert_eq!(
        t.app.editor.doc.blocks[0]
            .table
            .as_ref()
            .unwrap()
            .delimiters[0],
        ":---:"
    );
    t.click(pos2(504., 209.));
    t.frame(vec![]);
    t.click(pos2(608., 421.));
    assert!(!Popup::is_any_open(&t.ctx));
    assert!(!t.app.editor.markdown().contains("Coffee"));
    t.key(Key::Z, Modifiers::COMMAND);
    assert!(t.app.editor.markdown().contains("Coffee"));
}

#[test]
fn table_paste_and_neighboring_blocks() {
    let dir = tempfile::tempdir().unwrap();
    vault::create(dir.path(), "A.md", b"").unwrap();
    let mut t = UiTest::open(dir.path());
    let source = "Before\n| One |\n| --- |\n| A |\nAfter";
    t.frame(vec![Event::Paste(source.into())]);
    t.frame(vec![]);
    assert_eq!(t.app.editor.doc.blocks.len(), 3);
    t.key(Key::Home, Modifiers::NONE);
    t.key(Key::Backspace, Modifiers::NONE);
    assert_eq!(t.app.editor.markdown(), source);
    t.key(Key::ArrowUp, Modifiers::COMMAND | Modifiers::SHIFT);
    assert_eq!(
        t.app.editor.markdown(),
        "| One |\n| --- |\n| A |\nBefore\nAfter"
    );
    t.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.app.editor.markdown(), source);
    t.app.editor.zoom_in(1);
    t.frame(vec![]);
    assert_eq!(t.app.editor.visible_blocks(), 1..2);
}

#[test]
fn table_one_click_and_wide_keyboard_entry() {
    let dir = tempfile::tempdir().unwrap();
    vault::create(dir.path(), "A.md", b"").unwrap();
    let mut t = UiTest::open(dir.path());
    t.click(pos2(937., 151.));
    assert_eq!(t.app.editor.doc.blocks[0].kind(), document::Kind::Table);
    t.frame(vec![Event::Paste("A\tB\tC\tD\tE\tF\tG\tH\tI\tJ".into())]);
    t.frame(vec![]);
    for _ in 0..9 {
        t.key(Key::Tab, Modifiers::NONE);
    }
    let focused = t.ctx.memory(|m| m.focused()).unwrap();
    let last = t.ctx.read_response(focused).unwrap().rect;
    assert!(last.left() > 790. && last.right() <= 980., "{last:?}");
    t.frame(vec![
        Event::Text("Last".into()),
        Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Text("First".into()),
    ]);
    for _ in 0..4 {
        t.frame(vec![]);
    }
    let table = t.app.editor.doc.blocks[0].table.as_ref().unwrap();
    assert_eq!(table.rows[0][9], "Last");
    assert_eq!(table.rows[1][0], "First");
    t.click(pos2(350., 250.));
    t.type_text("Visible");
    assert_eq!(
        t.app.editor.doc.blocks[0].table.as_ref().unwrap().rows[2][0],
        "Visible"
    );
}

#[test]
fn table_from_block_menu_preserves_paragraph_and_undo() {
    let dir = tempfile::tempdir().unwrap();
    vault::create(dir.path(), "A.md", b"Before\nAfter").unwrap();
    let mut t = UiTest::open(dir.path());
    t.click(pos2(275., 152.));
    t.frame(vec![]);
    t.click(pos2(336., 429.));
    assert_eq!(t.app.editor.doc.blocks.len(), 3);
    assert_eq!(t.app.editor.doc.blocks[1].kind(), document::Kind::Table);
    t.type_text("Header");
    t.key(Key::Enter, Modifiers::COMMAND);
    t.type_text("New text");
    assert!(t.app.editor.markdown().starts_with("Before\n| Header |"));
    assert!(t.app.editor.markdown().ends_with("\nNew text\nAfter"));
    for _ in 0..4 {
        t.key(Key::Z, Modifiers::COMMAND);
    }
    assert_eq!(t.app.editor.markdown(), "Before\nAfter");
}

#[test]
fn table_right_click_column_removal_closes_menu() {
    let dir = tempfile::tempdir().unwrap();
    vault::create(
        dir.path(),
        "A.md",
        b"| A | B | C | D |\n| --- | --- | --- | --- |\n| a | b | c | d |\n| 1 | 2 | 3 | 4 |",
    )
    .unwrap();
    let mut t = UiTest::open(dir.path());
    let pos = pos2(888., 212.);
    t.frame(vec![Event::PointerMoved(pos)]);
    for pressed in [true, false] {
        t.frame(vec![Event::PointerButton {
            pos,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        }]);
    }
    t.frame(vec![]);
    assert!(Popup::is_any_open(&t.ctx));
    t.click(pos2(1050., 451.));
    assert_eq!(
        t.app.editor.doc.blocks[0].table.as_ref().unwrap().columns(),
        3
    );
    assert!(!Popup::is_any_open(&t.ctx));
    t.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(
        t.app.editor.doc.blocks[0].table.as_ref().unwrap().columns(),
        4
    );
}

#[test]
fn normal_editing_keeps_markup_out_of_the_text_field() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("A.md");
    fs::write(
        &path,
        "**Hi** [[Ideas|Lake]] ^ref\n---\n![Lake](missing.png)\nNext",
    )
    .unwrap();
    let mut t = UiTest::open(&path);
    t.click(pos2(550., 152.));
    assert_eq!(t.app.editor.caret.1, 7);
    t.type_text("!");
    assert_eq!(
        t.app.editor.doc.blocks[0].text,
        "**Hi** [[Ideas|Lake]]! ^ref"
    );
    t.key(Key::ArrowRight, Modifiers::NONE);
    assert_eq!(t.app.editor.caret.0, 3);
    t.key(Key::ArrowLeft, Modifiers::NONE);
    assert_eq!(t.app.editor.caret.0, 0);
    t.key(Key::B, Modifiers::COMMAND);
    t.type_text("a");
    t.type_text("b");
    assert_eq!(
        t.app.editor.doc.blocks[0].text,
        "**Hi** [[Ideas|Lake]]!**ab** ^ref"
    );
}

#[test]
fn tree_menu_targets_inactive_note_and_confirms_delete() {
    let root = tempfile::tempdir().unwrap();
    vault::create(root.path(), "A.md", b"Alpha").unwrap();
    vault::create(root.path(), "B.md", b"Beta").unwrap();
    let mut t = UiTest::open(root.path());
    let menu = |t: &mut UiTest, offset: f32| {
        let pos = pos2(92., 341.);
        t.frame(vec![Event::PointerMoved(pos)]);
        for pressed in [true, false] {
            t.frame(vec![Event::PointerButton {
                pos,
                button: PointerButton::Secondary,
                pressed,
                modifiers: Modifiers::NONE,
            }]);
        }
        t.frame(vec![]);
        t.click(pos + vec2(50., offset));
    };
    menu(&mut t, 55.);
    assert!(t.app.dialog == Some(Dialog::Rename));
    assert_eq!(t.app.query, "B");
    t.type_text("C");
    t.key(Key::Enter, Modifiers::NONE);
    assert_eq!(fs::read(root.path().join("C.md")).unwrap(), b"Beta");
    menu(&mut t, 88.);
    assert!(t.app.dialog == Some(Dialog::Delete));
    assert_eq!(t.app.target, "C.md");
    t.key(Key::Escape, Modifiers::NONE);
    assert!(root.path().join("C.md").exists());
    menu(&mut t, 88.);
    t.key(Key::Enter, Modifiers::NONE);
    assert!(!root.path().join("C.md").exists());
    assert_eq!(t.app.prefs.current, "A.md");
    assert_eq!(t.app.editor.markdown(), "Alpha");
}

#[test]
fn tree_folder_actions_preserve_unrelated_tabs() {
    let root = tempfile::tempdir().unwrap();
    for path in ["A.md", "Work/B.md", "Work/Sub/C.md", "Working/D.md"] {
        vault::create(root.path(), path, b"text").unwrap();
    }
    let mut t = UiTest::open(root.path());
    t.app.open("Work/B.md", true);
    t.app.open("Work/Sub/C.md", true);
    t.app.favorite();
    t.app.prompt(Dialog::Rename, "Work");
    t.app.query = "Working".into();
    assert!(!t.app.submit(&t.ctx));
    t.app.query = "New".into();
    assert!(t.app.submit(&t.ctx));
    assert_eq!(t.app.prefs.current, "New/Sub/C.md");
    assert!(t.app.parked.contains_key("New/B.md"));
    assert!(t.app.prefs.favorites.contains("New/Sub/C.md"));
    t.app.prompt(Dialog::Delete, "New");
    assert!(t.app.submit(&t.ctx));
    assert_eq!(t.app.prefs.tabs, ["A.md"]);
    assert_eq!(t.app.prefs.current, "A.md");
    assert!(t.app.idx.notes.contains_key("Working/D.md"));
    assert!(t.app.prefs.favorites.is_empty());
    let trash = fs::read_dir(root.path().join(".trash"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    assert!(trash.join("Sub/C.md").is_file());
}

#[test]
fn folder_prompts_ask_only_for_a_name_and_reveal_parent() {
    let root = tempfile::tempdir().unwrap();
    vault::create(root.path(), "Work/A.md", b"text").unwrap();
    let mut t = UiTest::open(root.path());
    t.app.prefs.collapsed.insert("Work".into());
    t.app.prompt(Dialog::Folder, "Work/");
    t.frame(vec![]);
    t.type_text("Plans");
    assert_eq!(t.app.query, "Plans");
    assert!(t.app.submit(&t.ctx));
    assert!(root.path().join("Work/Plans").is_dir());
    assert!(!t.app.prefs.collapsed.contains("Work"));
    t.app.prompt(Dialog::New, "Work/Plans/");
    t.frame(vec![]);
    assert!(!t.app.submit(&t.ctx)); // A name is required.
    t.type_text("Trip");
    assert_eq!(t.app.query, "Trip");
    assert!(t.app.submit(&t.ctx));
    assert_eq!(t.app.prefs.current, "Work/Plans/Trip.md");
}

#[test]
fn edit_query_cell_and_reopen() {
    let root = tempfile::tempdir().unwrap();
    vault::create(
        root.path(),
        "A.md",
        b"---\r\nstatus: Draft\r\n---\r\n# Body\r\n",
    )
    .unwrap();
    let mut t = UiTest::open(root.path());
    t.app.prompt(Dialog::Query, "Episodes");
    assert!(t.app.submit(&t.ctx));
    t.app.dialog = None;
    t.frame(vec![]);
    t.frame(vec![]);
    let rect = t
        .ctx
        .data_mut(|d| d.get_temp::<Rect>(Id::new(("query-cell", "A.md", "status"))))
        .unwrap();

    t.click(rect.center());
    t.key(Key::A, Modifiers::COMMAND);
    t.type_text("Published");
    t.key(Key::Enter, Modifiers::NONE);
    let raw = fs::read_to_string(root.path().join("A.md")).unwrap();
    assert_eq!(raw, "---\r\nstatus: \"Published\"\r\n---\r\n# Body\r\n");
    assert_eq!(t.app.editor.markdown(), raw);
    t.key(Key::W, Modifiers::COMMAND);
    assert!(t.app.active_query.is_none());
    let mut t = UiTest::open(root.path());
    assert!(t.app.idx.queries.contains("Episodes.query"));
    t.app.open_query("Episodes.query");
    assert!(t.app.active_query.is_some());
    t.app.prompt(Dialog::Rename, "Episodes.query");
    t.app.query = "Videos".into();
    assert!(t.app.submit(&t.ctx));
    assert_eq!(t.app.active_query.as_ref().unwrap().path, "Videos.query");
    t.app.prompt(Dialog::Delete, "Videos.query");
    assert!(t.app.submit(&t.ctx));
    assert!(t.app.active_query.is_none());
    assert_eq!(fs::read_to_string(root.path().join("A.md")).unwrap(), raw);
}

#[test]
fn frontmatter_roundtrip_and_line_offsets() {
    let raw = "---\n# notes\nstatus: 'Draft'\nviews: 42\n---\n# Hello\nBody";
    let mut d = document::Document::new(raw);
    assert_eq!(d.markdown(), raw);
    assert_eq!(d.block_at_line(6), Some(1));
    assert_eq!(d.blocks[0].text, "Hello");
    d.properties.set("views", Some("100"), false);
    assert_eq!(d.markdown(), raw.replace("42", "100"));
    let nested = "---\nmeta:\n  tags: [a, b]\n---\nBody";
    let mut d = document::Document::new(nested);
    assert!(d.properties.locked);
    d.properties.set("meta", Some("new"), false);
    assert_eq!(d.markdown(), nested);
}

#[test]
fn inline_property_entry_and_cancel() {
    let root = tempfile::tempdir().unwrap();
    vault::create(root.path(), "A.md", b"Keep this body").unwrap();
    let mut t = UiTest::open(root.path());
    let trigger = pos2(920., 103.);
    t.click(trigger);
    t.type_text("Status");
    t.key(Key::Tab, Modifiers::NONE);
    t.type_text("Ready");
    t.key(Key::Enter, Modifiers::NONE);
    assert_eq!(
        t.app.editor.markdown(),
        "---\nStatus: \"Ready\"\n---\nKeep this body"
    );
    t.click(trigger);
    t.type_text("Discard");
    t.key(Key::Escape, Modifiers::NONE);
    assert_eq!(
        t.app.editor.markdown(),
        "---\nStatus: \"Ready\"\n---\nKeep this body"
    );
}

#[test]
fn query_new_note_popup_takes_typing_immediately() {
    let root = tempfile::tempdir().unwrap();
    vault::create(root.path(), "A.md", b"Home").unwrap();
    let mut t = UiTest::open(root.path());
    t.app.prompt(Dialog::Query, "Episodes");
    assert!(t.app.submit(&t.ctx));
    t.app.dialog = None;
    t.frame(vec![]);
    t.frame(vec![]);
    t.click(pos2(1200., 87.)); // + New note
    t.frame(vec![]);
    t.type_text("Pilot");
    t.key(Key::Enter, Modifiers::NONE);
    assert!(root.path().join("Pilot.md").exists());
    assert!(t.app.active_query.is_some());
}

#[test]
fn add_and_remove_query_filters() {
    let root = tempfile::tempdir().unwrap();
    vault::create(root.path(), "A.md", b"---\nplace: Riga\n---\n").unwrap();
    // Saved before queries could hold more than one filter.
    let old = r#"{"columns":["place"],"folder":"","filter":"place","contains":"rig","sort":"","descending":false}"#;
    vault::create(root.path(), "Trips.query", old.as_bytes()).unwrap();
    let mut t = UiTest::open(root.path());
    t.app.open_query("Trips.query");
    assert!(t.app.active_query.is_some());
    t.frame(vec![]);
    let find = |t: &mut UiTest, label: &str| -> Vec<Pos2> {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 820.))),
            ..Default::default()
        };
        let out = t.ctx.run(raw, |ctx| {
            t.app.update(ctx, &mut eframe::Frame::_new_kittest())
        });
        out.shapes
            .iter()
            .filter_map(|s| match &s.shape {
                Shape::Text(s) if s.galley.text() == label => {
                    Some(s.visual_bounding_rect().center())
                }
                _ => None,
            })
            .collect()
    };
    let saved = || -> serde_json::Value {
        serde_json::from_slice(&fs::read(root.path().join("Trips.query")).unwrap()).unwrap()
    };
    assert_eq!(find(&mut t, "1 note").len(), 1);
    let add = find(&mut t, "+ Filter")[0];
    t.click(add);
    let hint = find(&mut t, "Contains…")[0];
    t.click(hint);
    t.type_text("oslo");
    assert_eq!(saved()["more"], serde_json::json!([["*", "oslo"]]));
    assert_eq!(find(&mut t, "0 notes").len(), 1);
    // Removing the first filter keeps the second one.
    let text = find(&mut t, "rig")[0];
    t.click(text + vec2(165., 0.)); // Close button at the end of the first box
    assert_eq!(saved()["filter"], "*");
    assert_eq!(saved()["contains"], "oslo");
    assert!(saved().get("more").is_none());
}

#[test]
fn panels_slide_and_the_note_wraps_once() {
    let root = tempfile::tempdir().unwrap();
    vault::create(root.path(), "A.md", b"Sliding text").unwrap();
    let mut t = UiTest::open(root.path());
    assert!(t.app.open("A.md", true));
    t.frame(vec![]);
    // Left edge and wrap width of the note text as painted.
    let paint = |t: &mut UiTest| {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(900., 820.))),
            ..Default::default()
        };
        let out = t.ctx.run(raw, |ctx| {
            t.app.update(ctx, &mut eframe::Frame::_new_kittest())
        });
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(s) if s.galley.text() == "Sliding text" => {
                    Some((s.pos.x, s.galley.job.wrap.max_width))
                }
                _ => None,
            })
            .unwrap()
    };
    let settle = |t: &mut UiTest, hide: bool| {
        let from = paint(t);
        t.app.prefs.hide_left = hide;
        let frames: Vec<_> = (0..30).map(|_| paint(t)).collect();
        (from, frames)
    };
    settle(&mut t, false);
    for hide in [true, false] {
        let (from, frames) = settle(&mut t, hide);
        let to = frames[29];
        assert_ne!(from, to);
        assert!(frames.iter().all(|f| f.1 == to.1), "{frames:?}");
        let steps = frames.windows(2).filter(|w| w[0].0 != w[1].0).count();
        assert!(steps > 5, "{frames:?}");
        assert!(
            frames
                .windows(2)
                .all(|w| (w[1].0 < w[0].0) == hide || w[0].0 == w[1].0)
        );
    }
}

#[test]
fn settings_switch_the_theme() {
    let root = tempfile::tempdir().unwrap();
    vault::create(root.path(), "A.md", b"Text").unwrap();
    let mut t = UiTest::open(root.path());
    t.app.ai = Some(ai::Panel::settings());
    t.frame(vec![]);
    let find = |t: &mut UiTest, label: &str| {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 820.))),
            ..Default::default()
        };
        let out = t.ctx.run(raw, |ctx| {
            t.app.update(ctx, &mut eframe::Frame::_new_kittest())
        });
        out.shapes
            .iter()
            .find_map(|s| match &s.shape {
                Shape::Text(s) if s.galley.text() == label => {
                    Some(s.visual_bounding_rect().center())
                }
                _ => None,
            })
            .unwrap()
    };
    let mut seen = vec![];
    for (label, light, theme) in [
        ("Light", Some(true), Theme::Light),
        ("Dark", Some(false), Theme::Dark),
        ("System", None, Theme::Dark), // The fallback without a system theme
    ] {
        let at = find(&mut t, label);
        t.click(at);
        assert_eq!(t.app.prefs.light, light);
        assert_eq!(t.ctx.theme(), theme);
        assert_eq!(t.ctx.style().visuals.panel_fill, color::bg());
        seen.push(color::bg());
    }
    assert_ne!(seen[0], seen[1]);
    assert_eq!(seen[1], seen[2]);
}

#[test]
fn live_movie_picker_settings_cache_and_undo() {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let mut t = UiTest::open(root.path());
    t.key(Key::N, Modifiers::COMMAND);
    t.type_text("Movies");
    t.key(Key::Enter, Modifiers::NONE);
    t.type_text("/live");
    t.key(Key::Enter, Modifiers::NONE);
    assert!(t.app.picker.is_none());
    t.key(Key::Enter, Modifiers::NONE);
    assert!(t.app.picker.is_some());
    assert!(t.app.ai.is_some());
    t.type_text("test-key");
    t.key(Key::Enter, Modifiers::NONE);
    assert!(t.app.live.configured());
    assert!(t.app.ai.is_none());
    assert_eq!(t.app.editor.markdown(), "/live");
    t.app.live.fixture(cache.path());
    t.type_text("matrix");
    t.key(Key::Enter, Modifiers::NONE);
    assert!(t.app.picker.is_none());
    let source = "![The Matrix](imdb:tt0133093)\n";
    assert_eq!(t.app.editor.markdown(), source);
    let start = Instant::now();
    while !t.app.live.loaded() {
        assert!(start.elapsed() < Duration::from_secs(2));
        t.frame(vec![]);
    }
    assert_eq!(t.app.editor.markdown(), source);
    t.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.app.editor.markdown(), "/live");
}

#[test]
fn live_menu_accepts_mouse_selection() {
    let root = tempfile::tempdir().unwrap();
    let mut t = UiTest::open(root.path());
    t.key(Key::N, Modifiers::COMMAND);
    t.type_text("Movies");
    t.key(Key::Enter, Modifiers::NONE);
    t.type_text("/live");
    for _ in 0..2 {
        t.frame(vec![]);
        let rect = t.ctx.memory(|m| m.area_rect("suggest")).unwrap();
        t.click(rect.center_top() + vec2(0., 21.));
    }
    assert!(t.app.picker.is_some());
}

#[test]
fn chess_result_insert_and_grow_card() {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let mut t = UiTest::open(root.path());
    t.app.live.standing_fixture(cache.path());
    t.key(Key::N, Modifiers::COMMAND);
    t.type_text("Results");
    t.key(Key::Enter, Modifiers::NONE);
    t.type_text("/chess");
    t.key(Key::Enter, Modifiers::NONE);
    t.type_text("Jane");
    t.key(Key::Enter, Modifiers::NONE);
    let start = Instant::now();
    while !t.app.live.loaded() {
        assert!(start.elapsed() < Duration::from_secs(2));
        t.frame(vec![]);
    }
    t.frame(vec![]);
    let source = "![Jane Doe · Riga Open](chess-results:1234567/12)\n";
    assert_eq!(t.app.editor.markdown(), source);
    t.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.app.editor.markdown(), "/chess");
}

#[test]
fn fide_without_movie_key_search_insert_render_and_undo() {
    let root = tempfile::tempdir().unwrap();
    let cache = tempfile::tempdir().unwrap();
    let mut t = UiTest::open(root.path());
    t.app.live.player_fixture(cache.path());
    t.key(Key::N, Modifiers::COMMAND);
    t.type_text("Players");
    t.key(Key::Enter, Modifiers::NONE);
    t.type_text("/fide");
    t.key(Key::Enter, Modifiers::NONE);
    assert!(t.app.ai.is_none());
    assert_eq!(
        t.app.picker.as_ref().unwrap().provider,
        live::Provider::Fide
    );
    t.type_text("Magnus");
    t.key(Key::Enter, Modifiers::NONE);
    let start = Instant::now();
    while !t.app.live.loaded() {
        assert!(start.elapsed() < Duration::from_secs(2));
        t.frame(vec![]);
    }
    assert_eq!(t.app.editor.markdown(), "![Magnus Carlsen](fide:1503014)\n");
    t.key(Key::Z, Modifiers::COMMAND);
    assert_eq!(t.app.editor.markdown(), "/fide");
}
