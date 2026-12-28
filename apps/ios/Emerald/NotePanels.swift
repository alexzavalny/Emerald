import SwiftUI

struct NotePicker: View {
    @Environment(Library.self) private var library
    @State private var query = ""
    let select: (String) -> Void

    var body: some View {
        List {
            if query.isEmpty {
                Section("Recent") {
                    ForEach(library.notes(library.recent), id: \.path) { item in
                        row(item.name, item.path, "")
                    }
                }
            } else {
                ForEach(library.search(query), id: \.path) { hit in
                    row(hit.name, hit.path, hit.preview)
                }
            }
        }
        .searchable(text: $query, placement: .navigationBarDrawer(displayMode: .always), prompt: "Search vault")
    }

    private func row(_ name: String, _ path: String, _ preview: String) -> some View {
        Button { select(path) } label: {
            NoteLabel(name: name, path: path, detail: preview)
        }.foregroundStyle(.primary)
    }
}

struct NoteInspector: View {
    let path: String
    let blocks: [PlacedBlock]
    let backlinks: [Match]
    let jump: (Int) -> Void
    let open: (String) -> Void

    var body: some View {
        List {
            Section("Outline") {
                ForEach(blocks, id: \.start) { item in
                    if case .heading(let level) = item.block.kind {
                        Button {
                            jump(item.start)
                        } label: {
                            Text(String(item.text.dropFirst(Int(item.block.prefix))))
                                .fontWeight(level == 1 ? .semibold : .regular)
                                .padding(.leading, CGFloat(level - 1) * 12)
                        }.foregroundStyle(.primary)
                    }
                }
                if !blocks.contains(where: { if case .heading = $0.block.kind { return true }; return false }) {
                    Text("No headings").foregroundStyle(.secondary)
                }
            }
            Section("Backlinks") {
                ForEach(backlinks, id: \.path) { hit in
                    Button { open(hit.path) } label: {
                        NoteLabel(name: hit.name, path: hit.path, detail: hit.preview)
                    }.foregroundStyle(.primary)
                }
                if backlinks.isEmpty { Text("No incoming links").foregroundStyle(.secondary) }
            }
            Section("File") { Text(path).textSelection(.enabled) }
        }
    }
}

struct PropertyPanel: View {
    let text: String
    let apply: (String) -> Void
    @State private var key = ""
    @State private var value = ""
    @State private var invalid = false

    var body: some View {
        Form {
            if let values = fields(text: text) {
                Section("Properties") {
                    ForEach(values.keys.sorted(), id: \.self) { name in
                        Button {
                            key = name
                            value = values[name] ?? ""
                        } label: {
                            LabeledContent(name, value: values[name] ?? "")
                        }.swipeActions {
                            Button("Remove", role: .destructive) {
                                if let result = editField(text: text, key: name, value: nil) { apply(result) }
                            }
                        }
                    }
                }
                Section {
                    TextField("Name", text: $key).textInputAutocapitalization(.never)
                    TextField("Value", text: $value)
                    Button(values[key] == nil ? "Add property" : "Update property") {
                        if let result = editField(text: text, key: key, value: value) { apply(result) }
                        else { invalid = true }
                    }.disabled(key.isEmpty)
                    if invalid { Text("Use a plain name with letters, numbers, spaces, dashes or underscores.").foregroundStyle(.secondary) }
                }
            } else {
                Text("Edit nested or multiline properties in Markdown source.")
            }
        }
    }
}

struct TablePanel: View {
    @State var rows: [[String]]
    let apply: ([[String]]) -> Void

    var body: some View {
        ScrollView([.horizontal, .vertical]) {
            Grid(horizontalSpacing: 1, verticalSpacing: 1) {
                ForEach(rows.indices, id: \.self) { r in
                    GridRow {
                        ForEach(rows[r].indices, id: \.self) { c in
                            TextField("Cell", text: $rows[r][c])
                                .accessibilityLabel("Row \(r+1), column \(c+1)")
                                .fontWeight(r == 0 ? .semibold : .regular)
                                .padding(12).frame(width: 156)
                                .background(r == 0 ? Color.accentColor.opacity(0.1) : Color(uiColor: .systemBackground))
                                .border(Color.secondary.opacity(0.2))
                        }
                    }
                }
            }.padding()
        }
        .safeAreaInset(edge: .bottom) {
            HStack(spacing: 24) {
                Button("Add row", systemImage: "plus") {
                    rows.append(Array(repeating: "", count: rows[0].count))
                }
                Button("Add column", systemImage: "plus") {
                    for i in rows.indices { rows[i].append("") }
                }
            }.padding()
        }
        .toolbar {
            ToolbarItem(placement: .confirmationAction) { Button("Save") { apply(rows) } }
        }
    }
}
