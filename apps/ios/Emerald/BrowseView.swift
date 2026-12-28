import SwiftUI

enum Route: Hashable {
    case folder(String)
    case note(String)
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

struct FolderView: View {
    @Environment(Library.self) private var library
    let folder: String
    @Binding var route: [Route]
    @State private var query = ""
    @State private var naming = false
    @State private var newName = ""
    @State private var choosing = false

    private var isRoot: Bool { folder.isEmpty }

    var body: some View {
        if isRoot {
            list.searchable(text: $query, prompt: "Search notes")
        } else {
            list
        }
    }

    private var list: some View {
        List {
            if query.trimmingCharacters(in: .whitespaces).isEmpty {
                ForEach(library.list(folder), id: \.path) { item in
                    NavigationLink(value: item.isFolder ? Route.folder(item.path) : .note(item.path)) {
                        Label(item.name, systemImage: item.isFolder ? "folder" : "doc.text")
                    }
                }
            } else {
                ForEach(library.search(query), id: \.path) { hit in
                    NavigationLink(value: Route.note(hit.path)) {
                        VStack(alignment: .leading, spacing: 2) {
                            Text(hit.name)
                            Text(hit.preview)
                                .font(.subheadline)
                                .foregroundStyle(.secondary)
                                .lineLimit(2)
                        }
                    }
                }
            }
        }
        .overlay { emptyState }
        .refreshable { await library.refresh() }
        .navigationTitle(isRoot ? library.name : folder.components(separatedBy: "/").last ?? folder)
        .toolbar {
            if isRoot {
                ToolbarItem(placement: .topBarLeading) {
                    Menu("Vault", systemImage: "ellipsis.circle") {
                        Button("Choose vault folder…", systemImage: "folder") { choosing = true }
                        if library.isExternal {
                            Button("Use the folder on this device", systemImage: "iphone") {
                                Task { await library.useDeviceFolder() }
                            }
                        }
                    }
                }
            }
            ToolbarItem(placement: .primaryAction) {
                Button("New note", systemImage: "square.and.pencil") {
                    newName = ""
                    naming = true
                }
                .disabled(library.vault == nil)
            }
        }
        .alert("New note", isPresented: $naming) {
            TextField("Note name", text: $newName)
            Button("Cancel", role: .cancel) {}
            Button("Create") {
                if let path = library.create(in: folder, name: newName) { route.append(.note(path)) }
            }
        }
        .fileImporter(isPresented: $choosing, allowedContentTypes: [.folder]) { result in
            switch result {
            case .success(let url): Task { await library.choose(url) }
            case .failure(let error): library.message = error.localizedDescription
            }
        }
    }

    @ViewBuilder private var emptyState: some View {
        if library.vault == nil {
            if library.message == nil { ProgressView() }
        } else if !query.trimmingCharacters(in: .whitespaces).isEmpty {
            if library.search(query).isEmpty { ContentUnavailableView.search(text: query) }
        } else if library.list(folder).isEmpty {
            ContentUnavailableView(
                "No notes yet",
                systemImage: "doc.text",
                description: Text(isRoot
                    ? "Create a note, or choose your vault folder from the menu."
                    : "Create a note in this folder.")
            )
        }
    }
}
