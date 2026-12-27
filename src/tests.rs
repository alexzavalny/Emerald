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
    assert_eq!(t.app.results, ["Ideas.md"]);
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
    let mut test = UiTest::open(temp.path());
    let start = Instant::now();
    for _ in 0..60 {
        test.frame(vec![])
    }
    println!(
        "10,000 notes: scan {scan:?}, search {search:?}, idle UI layout {:?} per frame",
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
    t.app.editor.doc.move_to(2, 1);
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
    let png = include_bytes!("../assets/Alpine.png");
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
    assert!(t.ctx.wants_keyboard_input());
    let out = t.ctx.run(RawInput::default(), |ctx| {
        t.app.update(ctx, &mut eframe::Frame::_new_kittest())
    });
    let meshes = t.ctx.tessellate(out.shapes, out.pixels_per_point);
    let ui_textures = [TextureId::default(), t.app.logo.id()];
    assert!(meshes.iter().any(|p| {
        matches!(&p.primitive, epaint::Primitive::Mesh(m) if !ui_textures.contains(&m.texture_id))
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
                    if let Some(a) = editor.show(ui, dir.path(), "Test.md", &Index::default()) {
                        action = Some(a);
                    }
                });
            },
        );
    }
    assert!(matches!(action,Some(Action::PickImage(range)) if range== (0..1)));
    assert_eq!(editor.markdown(), "/image");
}
