import SwiftUI

struct NoteView: View {
    @Environment(Library.self) private var library
    @Environment(\.scenePhase) private var phase
    let path: String
    @Binding var route: [Route]
    @State private var draft: Draft?
    @State private var editing = false

    var body: some View {
        Group {
            if let draft, !editing {
                MarkdownView(path: draft.path, text: draft.text) { line in
                    self.draft?.text = toggleTask(text: draft.text, line: line)
                }
                .environment(\.openURL, OpenURLAction(handler: follow))
            } else if draft != nil {
                MarkdownEditor(text: Binding(
                    get: { draft?.text ?? "" },
                    set: { draft?.text = $0 }
                ))
                .ignoresSafeArea(.container, edges: .bottom)
            } else {
                Color.clear
            }
        }
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .toolbar {
            if draft != nil {
                Button(editing ? "Done" : "Edit") { editing.toggle() }
            }
        }
        .task {
            guard draft == nil else { return }
            draft = await library.load(path)
            // There is nothing to read in an empty note.
            editing = draft?.text.isEmpty ?? false
        }
        // Restarts on every edit, so it saves once typing pauses.
        .task(id: draft?.text) {
            try? await Task.sleep(for: .seconds(1))
            if !Task.isCancelled { save() }
        }
        .onDisappear(perform: save)
        .onChange(of: phase) {
            if phase != .active { save() }
        }
        // Covers rescans and edits to the same note further up the stack.
        .onChange(of: library.revision) { Task { await reload() } }
    }

    private var title: String {
        let file = (draft?.path ?? path).components(separatedBy: "/").last ?? path
        return file.hasSuffix(".md") ? String(file.dropLast(3)) : file
    }

    /// Opens links to notes here and leaves web addresses to the system.
    private func follow(_ url: URL) -> OpenURLAction.Result {
        guard url.scheme == nil || url.scheme == "emerald" else { return .systemAction }
        let link = url.absoluteString.replacing(/^emerald:/, with: "")
        let name = link.removingPercentEncoding ?? link
        if let note = library.vault?.resolve(from: draft?.path ?? path, link: name) {
            // The link may lead back to this note, which is read from disk.
            save()
            route.append(.note(note))
        } else {
            library.message = "There is no note named “\(name)”."
        }
        return .handled
    }

    private func save() {
        if let draft { self.draft = library.save(draft) }
    }

    /// Picks up changes made elsewhere, unless there are edits here.
    private func reload() async {
        guard let before = draft, before.text == before.original,
              let fresh = await library.load(before.path),
              draft?.text == before.text
        else { return }
        draft = fresh
    }
}

/// SwiftUI's editor cannot turn off smart punctuation, which would rewrite `---` and quotes.
struct MarkdownEditor: UIViewRepresentable {
    @Binding var text: String

    func makeUIView(context: Context) -> UITextView {
        let view = UITextView()
        view.delegate = context.coordinator
        view.font = .preferredFont(forTextStyle: .body)
        view.adjustsFontForContentSizeCategory = true
        view.smartDashesType = .no
        view.smartQuotesType = .no
        view.smartInsertDeleteType = .no
        view.keyboardDismissMode = .interactive
        view.alwaysBounceVertical = true
        view.textContainerInset = UIEdgeInsets(top: 12, left: 12, bottom: 24, right: 12)
        view.accessibilityLabel = "Note text"
        view.text = text
        if text.isEmpty { DispatchQueue.main.async { view.becomeFirstResponder() } }
        return view
    }

    func updateUIView(_ view: UITextView, context: Context) {
        context.coordinator.text = $text
        if view.text != text { view.text = text }
    }

    func makeCoordinator() -> Coordinator { Coordinator(text: $text) }

    final class Coordinator: NSObject, UITextViewDelegate {
        var text: Binding<String>
        init(text: Binding<String>) { self.text = text }
        func textViewDidChange(_ view: UITextView) { text.wrappedValue = view.text }
    }
}
