import SwiftUI

enum Route: Hashable {
    case folder(String)
    case note(String)
    case query(String)
}

struct RootView: View {
    @Environment(Library.self) private var library
    @Environment(\.scenePhase) private var phase
    @State private var route: [Route] = []

    var body: some View {
        @Bindable var library = library
        NavigationStack(path: $route) {
            FolderView(folder: "", route: $route)
                .navigationDestination(for: Route.self) { destination in
                    switch destination {
                    case .folder(let path): FolderView(folder: path, route: $route)
                    case .query(let path): QueryView(path: path)
                    case .note(let path): NoteView(path: path, route: $route)
                    }
                }
        }
        .task { await library.open() }
        .onChange(of: phase) {
            if phase == .active { Task { await library.refresh() } }
        }
        .alert("Emerald", isPresented: Binding(
            get: { library.message != nil },
            set: { if !$0 { library.message = nil } }
        )) {
            Button("OK") {}
        } message: {
            Text(library.message ?? "")
        }
    }
}

private enum CollectionFilter: String, CaseIterable {
    case files = "Files", recent = "Recent", favorites = "Favorites"
}

struct FolderView: View {
    @Environment(Library.self) private var library
    let folder: String
    @Binding var route: [Route]
    @State private var query = ""
    @State private var filter = CollectionFilter.files
    @State private var choosing = false
    @State private var liveSettings = false
    private enum Prompt: String {
        case note = "New note", folder = "New folder", rename = "Rename or move"
    }
    @State private var prompt = Prompt.note
    @State private var naming = false
    @State private var name = ""
    @State private var parent = ""
    @State private var selected: Item?
    @State private var deleting = false

    private var isRoot: Bool { folder.isEmpty }
    private var searching: Bool { !query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty }

    var body: some View {
        browser
        .navigationTitle(isRoot ? library.name : (folder as NSString).lastPathComponent)
        .toolbar { controls }
        .sheet(isPresented: $liveSettings) {
            NavigationStack { LiveSettings() }
        }
        .alert(prompt.rawValue, isPresented: $naming) {
            promptButtons
        } message: {
            if selected != nil { Text("Enter a vault-relative path. Links to it are updated.") }
        }
        .alert("Move “\(selected?.name ?? "")” to Trash?", isPresented: $deleting) {
            Button("Cancel", role: .cancel) {}
            Button("Move to Trash", role: .destructive) {
                if let selected { library.move(selected, to: nil) }
            }
        } message: { Text("The item and its contents will move to the vault’s .trash folder.") }
        .fileImporter(isPresented: $choosing, allowedContentTypes: [.folder]) { result in
            switch result {
            case .success(let url): Task { await library.choose(url) }
            case .failure(let error): library.message = error.localizedDescription
            }
        }
    }

    private var browser: some View {
        List {
            if searching {
                let hits = library.search(query)
                if hits.isEmpty { ContentUnavailableView.search(text: query) }
                ForEach(hits, id: \.path) { hit in
                    NavigationLink(value: Route.note(hit.path)) {
                        NoteLabel(name: hit.name, path: hit.path, detail: hit.preview)
                    }
                }
            } else {
                if isRoot {
                    Picker("Show", selection: $filter) {
                        ForEach(CollectionFilter.allCases, id: \.self) { Text($0.rawValue) }
                    }
                    .pickerStyle(.segmented)
                    .listRowSeparator(.hidden)
                    .padding(.bottom, 6)
                }
                if library.vault != nil { contents }
                else if library.message == nil { ProgressView() }
            }
        }
        .listStyle(.plain)
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Search vault")
        .refreshable { await library.refresh() }
    }

    @ToolbarContentBuilder private var controls: some ToolbarContent {
            if isRoot {
                ToolbarItem(placement: .topBarLeading) {
                    Menu("Vault", systemImage: "ellipsis.circle") {
                        Button("Live Block Settings", systemImage: "rectangle.stack") { liveSettings = true }
                        Button("Choose vault folder…", systemImage: "folder") { choosing = true }
                        if library.isExternal || library.vault == nil {
                            Button("Use on-device vault", systemImage: "iphone") {
                                Task { await library.useDeviceFolder() }
                            }
                        }
                    }
                }
            }
            ToolbarItemGroup(placement: .topBarTrailing) {
                Group {
                Button("Today", systemImage: "calendar") {
                    if let path = library.today() { route.append(.note(path)) }
                }.keyboardShortcut("t")
                Button("New folder", systemImage: "folder.badge.plus") { ask(.folder, in: folder) }
                    .keyboardShortcut("n", modifiers: [.command, .shift])
                Button("New note", systemImage: "square.and.pencil") { ask(.note, in: folder) }
                    .keyboardShortcut("n")
                }.disabled(library.vault == nil)
            }
    }

    @ViewBuilder private var promptButtons: some View {
            TextField("Name", text: $name)
            Button("Cancel", role: .cancel) {}
            Button(selected == nil ? "Create" : "Save") { submit() }
                .disabled(name.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)

    }

    private var items: [Item] {
        switch filter {
        case .files: library.list(folder)
        case .recent: library.notes(library.recent)
        case .favorites: library.notes(library.favorites)
        }
    }

    @ViewBuilder private var contents: some View {
        let entries = items
        let queries = isRoot && filter == .files ? library.vault?.queries() ?? [] : []
        if !queries.isEmpty {
            DisclosureGroup("Queries") {
                ForEach(queries, id: \.self) { path in
                    NavigationLink(value: Route.query(path)) {
                        Label((path as NSString).deletingPathExtension, systemImage: "tablecells")
                    }
                }
            }.font(.body.weight(.medium))
        }
        if entries.isEmpty && queries.isEmpty {
            switch filter {
            case .files:
                ContentUnavailableView {
                    Label("No notes yet", systemImage: "doc.text")
                } description: {
                    Text(isRoot ? "Start writing or open a folder from Files." : "Create the first note in this folder.")
                } actions: {
                    Button("Create a note") { ask(.note, in: folder) }.buttonStyle(.borderedProminent)
                    if isRoot { Button("Open vault") { choosing = true }.buttonStyle(.borderless) }
                }
            case .recent: ContentUnavailableView("No recent notes", systemImage: "clock")
            case .favorites:
                ContentUnavailableView("No favorites", systemImage: "star", description: Text("Swipe right on a note to add it here."))
            }
        }
        ForEach(entries, id: \.path) { item in
            let starred = library.favorites.contains(item.path)
            NavigationLink(value: item.isFolder ? Route.folder(item.path) : .note(item.path)) {
                if item.isFolder {
                    Label(item.name, systemImage: "folder.fill").font(.body.weight(.medium))
                        .padding(.vertical, 6)
                } else {
                    NoteLabel(name: item.name, path: filter == .files ? "" : item.path,
                              detail: library.vault?.summary(path: item.path) ?? "", starred: starred)
                }
            }
            .contextMenu {
                if item.isFolder {
                    Button("New note", systemImage: "square.and.pencil") { ask(.note, in: item.path) }
                    Button("New subfolder", systemImage: "folder.badge.plus") { ask(.folder, in: item.path) }
                } else { favoriteButton(item, starred) }
                actions(item)
            }
            .swipeActions(edge: .leading) { if !item.isFolder { favoriteButton(item, starred) } }
            .swipeActions(allowsFullSwipe: false) { actions(item) }
        }
    }

    private func favoriteButton(_ item: Item, _ starred: Bool) -> some View {
        Button(starred ? "Unfavorite" : "Favorite", systemImage: starred ? "star.slash" : "star") {
            library.favorite(item.path)
        }.tint(.orange)
    }

    @ViewBuilder private func actions(_ item: Item) -> some View {
        Button("Rename or move", systemImage: "pencil") {
            ask(.rename, in: "", item: item)
        }
        Button("Delete", systemImage: "trash", role: .destructive) {
            selected = item
            deleting = true
        }
    }

    private func ask(_ title: Prompt, in folder: String, item: Item? = nil) {
        selected = item
        name = item.map { $0.isFolder ? $0.path : $0.path.deletingSuffixMD } ?? ""
        parent = folder
        prompt = title
        naming = true
    }

    private func submit() {
        let value = name.trimmingCharacters(in: .whitespacesAndNewlines)
        if let selected {
            let path = selected.isFolder ? value : value.deletingSuffixMD + ".md"
            if path != selected.path { library.move(selected, to: path) }
        } else if prompt == .folder {
            library.newFolder(parent.isEmpty ? value : parent + "/" + value)
            filter = .files
            query = ""
        } else if let path = library.create(in: parent, name: value) {
            route.append(.note(path))
        }
    }
}

struct NoteLabel: View {
    let name: String
    let path: String
    let detail: String
    var starred = false

    var body: some View {
        VStack(alignment: .leading, spacing: 4) {
            HStack(spacing: 6) {
                if starred { Image(systemName: "star.fill").font(.caption).foregroundStyle(.tint) }
                Text(name).font(.headline).lineLimit(1)
            }
            if !detail.isEmpty { Text(detail).font(.subheadline).foregroundStyle(.secondary).lineLimit(2) }
            if path.contains("/") {
                Label((path as NSString).deletingLastPathComponent, systemImage: "folder")
                    .font(.caption).foregroundStyle(.secondary).lineLimit(1)
            }
        }.padding(.vertical, 5)
    }
}
