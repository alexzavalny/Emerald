import SwiftUI

/// A formatted note. Rust splits it into blocks and SwiftUI draws them.
struct MarkdownView: View {
    @Environment(Library.self) private var library
    let path: String
    let text: String
    let toggle: (UInt32) -> Void

    var body: some View {
        let note = render(text: text)
        ScrollView {
            LazyVStack(alignment: .leading, spacing: 8) {
                if !note.properties.isEmpty {
                    properties(note.properties)
                }
                ForEach(note.blocks, id: \.line) { block in
                    view(block).padding(.leading, CGFloat(block.indent) * 20)
                }
            }
            .frame(maxWidth: .infinity, alignment: .leading)
            .padding()
        }
    }

    private func properties(_ items: [Property]) -> some View {
        Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 16, verticalSpacing: 6) {
            ForEach(items, id: \.name) { item in
                GridRow {
                    Text(item.name).foregroundStyle(.secondary)
                    Text(item.value)
                }
            }
        }
        .font(.subheadline)
        .padding(.bottom, 8)
    }

    @ViewBuilder private func view(_ block: NoteBlock) -> some View {
        switch block.kind {
        case .text:
            if block.text.isEmpty { Color.clear.frame(height: 4) } else { inline(block.text) }
        case .heading(let level):
            inline(block.text)
                .font(level == 1 ? .title.bold() : level == 2 ? .title2.bold() : .title3.bold())
                .padding(.top, 8)
                .accessibilityAddTraits(.isHeader)
        case .bullet:
            item(block.text) { Text("•").accessibilityHidden(true) }
        case .number(let marker):
            item(block.text) { Text(marker).monospacedDigit() }
        case .task(let done):
            item(block.text, done: done) {
                Button { toggle(block.line) } label: {
                    Image(systemName: done ? "checkmark.circle.fill" : "circle")
                        .imageScale(.large)
                }
                .buttonStyle(.borderless)
                .accessibilityLabel(String(styled(block.text).characters))
                .accessibilityValue(done ? "Done" : "Not done")
            }
        case .quote:
            inline(block.text)
                .italic()
                .foregroundStyle(.secondary)
                .padding(.leading, 12)
                .overlay(alignment: .leading) { Capsule().fill(.tint).frame(width: 3) }
        case .code:
            ScrollView(.horizontal) {
                Text(block.text).font(.callout.monospaced()).textSelection(.enabled).padding(12)
            }
            .background(.quaternary.opacity(0.5), in: .rect(cornerRadius: 8))
        case .divider:
            Divider().padding(.vertical, 8)
        case .image(let target):
            picture(target)
        case .table(let rows):
            table(rows)
        }
    }

    private func item(_ text: String, done: Bool = false, @ViewBuilder marker: () -> some View) -> some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            marker()
            inline(text).strikethrough(done).foregroundStyle(done ? .secondary : .primary)
        }
    }

    @ViewBuilder private func picture(_ target: String) -> some View {
        if let file = library.vault?.imageFile(note: path, target: target) {
            AsyncImage(url: URL(filePath: file)) { image in
                image.resizable().scaledToFit().clipShape(.rect(cornerRadius: 8))
            } placeholder: {
                ProgressView().frame(maxWidth: .infinity, minHeight: 120)
            }
        } else {
            Label(target, systemImage: "photo").foregroundStyle(.secondary)
        }
    }

    private func table(_ rows: [[String]]) -> some View {
        ScrollView(.horizontal) {
            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 20, verticalSpacing: 8) {
                ForEach(rows.indices, id: \.self) { row in
                    GridRow {
                        ForEach(rows[row].indices, id: \.self) { column in
                            inline(rows[row][column]).fontWeight(row == 0 ? .semibold : nil)
                        }
                    }
                    Divider().gridCellUnsizedAxes(.horizontal)
                }
            }
        }
    }

    private func inline(_ text: String) -> Text { Text(styled(text)) }

    private func styled(_ text: String) -> AttributedString {
        let options = AttributedString.MarkdownParsingOptions(interpretedSyntax: .inlineOnlyPreservingWhitespace)
        return (try? AttributedString(markdown: text, options: options)) ?? AttributedString(text)
    }
}
