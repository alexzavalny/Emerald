import SwiftUI

struct QueryView: View {
    @Environment(Library.self) private var library
    let path: String
    @State private var result: QueryResult?
    @State private var sort: String?
    @State private var descending = false
    @State private var error: String?

    var body: some View {
        Group {
            if let error {
                ContentUnavailableView("Cannot open query", systemImage: "tablecells", description: Text(error))
            } else if let result {
                if result.paths.isEmpty {
                    ContentUnavailableView("No matching notes", systemImage: "tablecells")
                } else {
                    table(result)
                }
            } else { ProgressView() }
        }
        .navigationTitle(((path as NSString).lastPathComponent as NSString).deletingPathExtension)
        .navigationBarTitleDisplayMode(.inline)
        .task(id: library.revision) { load() }
    }

    private func load() {
        do {
            result = try library.vault?.runQuery(path: path, sort: sort, descending: descending)
            error = nil
        } catch { self.error = reason(error) }
    }

    private func table(_ result: QueryResult) -> some View {
        ScrollView([.horizontal, .vertical]) {
            LazyVStack(alignment: .leading, spacing: 0, pinnedViews: .sectionHeaders) {
                Section {
                    ForEach(result.paths.indices, id: \.self) { row in
                        let file = result.paths[row]
                        HStack(spacing: 0) {
                            NavigationLink(value: Route.note(file)) {
                                Text((file as NSString).lastPathComponent.deletingSuffixMD)
                                    .fontWeight(.medium).frame(width: 162, alignment: .leading)
                            }
                            ForEach(result.columns.indices, id: \.self) { col in
                                Text(result.cells[row][col]).frame(width: 140, alignment: .leading)
                            }
                        }.lineLimit(2).padding(.vertical, 12)
                        Divider()
                    }
                } header: {
                    HStack(spacing: 0) {
                        header("")
                        ForEach(result.columns.indices, id: \.self) { header(result.columns[$0]) }
                    }.background(.background)
                }
            }.padding(.horizontal)
        }
    }

    private func header(_ key: String) -> some View {
        Button {
            descending = sort == key && !descending
            sort = key
            load()
        } label: {
            HStack {
                Text(key.isEmpty ? "Name" : key)
                if sort == key { Image(systemName: descending ? "chevron.down" : "chevron.up") }
            }
            .font(.subheadline.bold()).foregroundStyle(.secondary)
            .frame(width: key.isEmpty ? 162 : 140, height: 44, alignment: .leading)
        }
    }
}
