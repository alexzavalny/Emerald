import SwiftUI
import PhotosUI

private enum Panel: String, Identifiable {
    case inspector = "Outline & backlinks"
    case properties = "Properties"
    case table = "Edit table"
    case picker = "Live Blocks"
    case card = "Live Block"
    case image = "Photo"
    case switcher = "Switch note"
    case link = "Link note"
    var id: String { rawValue }
}

private struct FocusSection {
    let before: String
    let after: String

    func body(_ text: String) -> String {
        let start = before.utf16.count
        let length = text.utf16.count - start - after.utf16.count
        guard length >= 0 else { return text }
        return (text as NSString).substring(with: NSRange(location: start, length: length))
    }
}

struct NoteView: View {
    @Environment(Library.self) private var library
    @Environment(\.scenePhase) private var phase
    @Environment(\.openURL) private var openURL
    let path: String
    @Binding var route: [Route]
    @State private var draft: Draft?
    @State private var editing = false

    @State private var tools = EditorTools()
    @State private var source = false
    @State private var provider = LiveProvider.imdb
    @State private var slash = false
    @State private var panel: Panel?
    @State private var attachment: PlacedBlock?
    @State private var selectedRange = NSRange()
    @State private var panelText = ""
    @State private var photo: PhotosPickerItem?
    @State private var choosingPhoto = false
    @State private var section: FocusSection?
    @State private var password = ""
    @State private var confirmation = ""
    @State private var encrypting = false

    private var visibleText: Binding<String> {
        Binding(get: {
            let text = draft?.text ?? ""
            return section?.body(text) ?? text
        }, set: { value in
            draft?.text = (section?.before ?? "") + value + (section?.after ?? "")
        })
    }

    var body: some View {
        VStack(spacing: 0) {
            if let draft, draft.isLocked {
                lockScreen
            } else if let draft {
                if section != nil {
                    Button("Full note", systemImage: "chevron.left") { leaveSection() }
                        .frame(maxWidth: .infinity, alignment: .leading).padding(.horizontal)
                }
                MarkdownEditor(
                    text: visibleText, focused: $editing, tools: tools, source: source,
                    liveVersion: LiveStore.shared.version,
                    pickLive: { provider = $0; slash = true; show(.picker) },
                    inspect: inspect, follow: follow,
                    imageFile: { library.vault?.imageFile(note: draft.path, target: $0) }
                )
                .frame(maxWidth: 820)
                if editing && !source {
                    WritingBar(tools: tools, photo: { choosingPhoto = true },
                               live: { provider = .imdb; slash = false; show(.picker) },
                               link: { show(.link) }, zoom: focusBlock)
                }
            } else { ProgressView() }
        }
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar { controls }
        .sheet(item: $panel) { item in
            NavigationStack {
                panelContent(item)
                    .navigationTitle(item.rawValue)
                    .navigationBarTitleDisplayMode(.inline)
                    .toolbar {
                        ToolbarItem(placement: .cancellationAction) { Button("Close") { panel = nil } }
                    }
            }.presentationDetents([.medium, .large])
        }
        .alert("Encrypt note", isPresented: $encrypting) {
            SecureField("Password", text: $password)
            SecureField("Repeat password", text: $confirmation)
            Button("Encrypt", action: encrypt)
            Button("Cancel", role: .cancel) { password = ""; confirmation = "" }
        } message: {
            Text("A forgotten password cannot be recovered. The title and properties stay readable.")
        }
        .photosPicker(isPresented: $choosingPhoto, selection: $photo, matching: .images)
        .task(id: photo) {
            guard let photo, let draft, let vault = library.vault else { return }
            defer { self.photo = nil }
            do {
                guard let data = try await photo.loadTransferable(type: Data.self),
                      let png = UIImage(data: data)?.pngData() else {
                    library.message = "Cannot read this photo."
                    return
                }
                try Task.checkCancellation()
                let markdown = try vault.attach(path: draft.path, png: png)
                tools.editor?.insertBelow(markdown)
            } catch {
                if !Task.isCancelled { library.message = reason(error) }
            }
        }
        .task {
            if draft == nil { draft = await library.load(path) }
            if let draft { library.visit(draft.path) }
        }
        // Restarts on every edit, so it saves once typing pauses. The pause is as short as on
        // the Mac because `onDisappear` only runs after the closing animation.
        .task(id: draft?.text) {
            try? await Task.sleep(for: .milliseconds(330))
            if !Task.isCancelled { save() }
        }
        .onDisappear(perform: save)
        .onChange(of: phase) {
            if phase != .active { save() }
            // Also hides the text from the app switcher.
            if phase == .background { lock() }
        }
        // Covers rescans and edits to the same note further up the stack.
        .onChange(of: library.revision) { Task { await reload() } }
    }

    @ToolbarContentBuilder private var controls: some ToolbarContent {
        if let draft {
            ToolbarItemGroup(placement: .topBarTrailing) {
                if editing {
                    Button("Done") { editing = false }
                } else if !draft.isLocked {
                    Button("Switch note", systemImage: "square.on.square") { show(.switcher) }
                        .keyboardShortcut("k")
                }
                Menu("Note options", systemImage: "ellipsis.circle") {
                    let starred = library.favorites.contains(draft.path)
                    Button(starred ? "Unfavorite" : "Favorite", systemImage: starred ? "star.fill" : "star") {
                        library.favorite(draft.path)
                    }.keyboardShortcut("d")
                    if !draft.isLocked {
                        if !source {
                            Button("Outline & backlinks", systemImage: "list.bullet.indent") { show(.inspector) }
                        }
                        if section == nil {
                            Button("Properties", systemImage: "slider.horizontal.3") { show(.properties) }
                        }
                        Button(source ? "Formatted text" : "Markdown source", systemImage: "chevron.left.forwardslash.chevron.right") {
                            leaveSection()
                            source.toggle()
                        }.keyboardShortcut("/")
                        ShareLink(item: draft.text)
                        if draft.secret == nil {
                            Button("Encrypt with password…", systemImage: "lock") { leaveSection(); encrypting = true }
                        } else {
                            Button("Lock", systemImage: "lock") { save(); lock() }
                            Button("Remove password", systemImage: "lock.open") {
                                leaveSection()
                                self.draft?.removePassword()
                                save()
                            }
                        }
                    }
                }
            }
        }
    }

    private func show(_ item: Panel) {
        selectedRange = tools.editor?.view.selectedRange ?? NSRange()
        panelText = visibleText.wrappedValue
        editing = false
        panel = item
    }

    private func inspect(_ block: PlacedBlock) {
        attachment = block
        switch block.block.kind {
        case .table: show(.table)
        case .live: show(.card)
        default: show(.image)
        }
    }

    @ViewBuilder private func panelContent(_ item: Panel) -> some View {
        if let draft, let editor = tools.editor {
            switch item {
            case .switcher, .link:
                NotePicker { target in
                    panel = nil
                    if item == .link {
                        guard panelText == editor.view.text, NSMaxRange(selectedRange) <= editor.view.textStorage.length else {
                            library.message = "This note changed. Select the link location again."
                            return
                        }
                        editor.replace(selectedRange, with: "[[\(target.deletingSuffixMD)]]")
                    } else { open(target) }
                }
            case .inspector:
                NoteInspector(path: draft.path, blocks: editor.blocks,
                              backlinks: library.vault?.backlinks(path: draft.path) ?? [],
                              jump: { offset in panel = nil; editor.jump(offset) }, open: open)
            case .properties:
                PropertyPanel(text: panelText) { result in
                    panel = nil
                    guard panelText == self.draft?.text else {
                        library.message = "This note changed. Reopen properties before editing."
                        return
                    }
                    self.draft?.text = result
                }
            case .picker:
                LivePicker(provider: provider) { markdown in
                    panel = nil
                    guard panelText == editor.view.text,
                          let block = editor.blocks.last(where: { $0.start <= selectedRange.location }) else {
                        library.message = "This note changed. Select the location again."
                        return
                    }
                    if slash {
                        editor.replace(block.range, with: markdown + "\n")
                        editor.jump(block.start + markdown.utf16.count + 1)
                    } else {
                        editor.view.selectedRange = selectedRange
                        editor.insertBelow(markdown)
                    }
                }
            case .card:
                if let attachment, case .live(let ref) = attachment.block.kind {
                    let entry = editor.entry(for: ref)
                    List {
                        LiveCard(ref: ref, entry: entry, expanded: true).listRowInsets(EdgeInsets())
                        if let url = URL(string: ref.url) {
                            Link("Open on " + ref.provider.name, destination: url)
                            Button("Copy link") { UIPasteboard.general.url = url; panel = nil }
                        }
                        Button("Copy Markdown") { UIPasteboard.general.string = attachment.text; panel = nil }
                        NavigationLink("Change…") {
                            LivePicker(provider: ref.provider) { markdown in
                                panel = nil
                                guard panelText == editor.view.text else {
                                    library.message = "This note changed. Reopen the block."
                                    return
                                }
                                editor.replace(attachment.range, with: markdown)
                            }
                        }
                        Button("Refresh") {
                            LiveStore.shared.load(ref, into: entry, force: true)
                        }.disabled(entry.loading)
                        NavigationLink("Live Block Settings") { LiveSettings() }
                        Button("Remove block", role: .destructive) {
                            panel = nil
                            guard panelText == editor.view.text else {
                                library.message = "This note changed. Reopen the block."
                                return
                            }
                            var range = attachment.range
                            if NSMaxRange(range) < editor.view.textStorage.length { range.length += 1 }
                            editor.replace(range, with: "")
                        }
                    }
                }
            case .image:
                if let picture = attachment?.picture {
                    Image(uiImage: picture).resizable().scaledToFit()
                }
            case .table:
                if let attachment, case .table(let rows) = attachment.block.kind {
                    TablePanel(rows: rows.map { $0.map(\.text) }) { values in
                        panel = nil
                        guard rows.map({ $0.map(\.text) }) != values else { return }
                        guard editor.blocks.contains(where: { $0.start == attachment.start && $0.text == attachment.text }),
                              let result = editTable(original: attachment.text, rows: values) else {
                            library.message = "Table changed. Reopen it before editing."
                            return
                        }
                        editor.replace(attachment.range, with: result)
                    }
                }
            }
        }
    }

    private func open(_ target: String) {
        panel = nil
        save()
        route.append(.note(target))
    }

    private func focusBlock() {
        guard let editor = tools.editor,
              let index = editor.blocks.lastIndex(where: { $0.start <= editor.view.selectedRange.location }) else { return }
        let root = editor.blocks[index]
        guard root.block.kind != .properties else { return }
        var end = NSMaxRange(root.range)
        for child in editor.blocks.dropFirst(index + 1) {
            if case .heading(let level) = root.block.kind {
                if case .heading(let other) = child.block.kind, other <= level { break }
            } else if child.block.indent <= root.block.indent { break }
            end = NSMaxRange(child.range)
        }
        let text = editor.view.text as NSString
        section = FocusSection(before: (section?.before ?? "") + text.substring(to: root.start),
                               after: text.substring(from: end) + (section?.after ?? ""))
        editor.view.undoManager?.removeAllActions()
        editor.jump(0)
    }

    private func leaveSection() {
        guard let section else { return }
        self.section = nil
        tools.editor?.view.undoManager?.removeAllActions()
        DispatchQueue.main.async { tools.editor?.jump(section.before.utf16.count) }
    }

    private var title: String {
        let file = (draft?.path ?? path).components(separatedBy: "/").last ?? path
        return file.hasSuffix(".md") ? String(file.dropLast(3)) : file
    }

    /// Opens links to notes here and leaves web addresses to the system.
    private func follow(_ link: String) {
        if let url = URL(string: link), ["http", "https", "mailto"].contains(url.scheme?.lowercased()) {
            openURL(url)
            return
        }
        let name = link.removingPercentEncoding ?? link
        if let note = library.vault?.resolve(from: draft?.path ?? path, link: name) {
            // The link may lead back to this note, which is read from disk.
            save()
            route.append(.note(note))
        } else {
            library.message = "There is no note named “\(name)”."
        }
    }

    private var lockScreen: some View {
        VStack(spacing: 16) {
            Label("This note is encrypted", systemImage: "lock").font(.headline)
            SecureField("Password", text: $password)
                .textFieldStyle(.roundedBorder).submitLabel(.go).onSubmit(unlock)
            Button("Unlock", action: unlock).buttonStyle(.borderedProminent).disabled(password.isEmpty)
        }
        .frame(maxWidth: 300, maxHeight: .infinity).padding()
    }

    private func unlock() {
        defer { password = "" }
        do { draft = try draft?.unlocked(password: password) } catch { library.message = reason(error) }
    }

    private func encrypt() {
        defer { password = ""; confirmation = "" }
        guard password == confirmation else {
            library.message = "The passwords don’t match."
            return
        }
        do {
            try draft?.encrypt(password: password)
            save()
        } catch { library.message = reason(error) }
    }

    /// Forgets the text of a secret note. Edits that could not be saved stay open.
    private func lock() {
        guard let draft, draft.secret != nil, !draft.isEdited else { return }
        editing = false
        panel = nil
        section = nil
        tools.editor?.view.undoManager?.removeAllActions()
        self.draft = Draft(path: draft.path, original: draft.original)
    }

    private func save() {
        if let draft { self.draft = library.save(draft) }
    }

    /// Picks up changes made elsewhere, unless there are edits here.
    private func reload() async {
        guard let before = draft, !before.isEdited,
              let fresh = await library.load(before.path),
              draft?.text == before.text
        else { return }
        if before.original != fresh.original {
            section = nil
            tools.editor?.view.undoManager?.removeAllActions()
            draft = fresh
        }
    }
}
