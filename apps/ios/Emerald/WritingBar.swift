import SwiftUI

@MainActor final class EditorTools {
    weak var editor: EditorCoordinator?
}

struct WritingBar: View {
    let tools: EditorTools
    let photo: () -> Void
    let live: () -> Void
    let link: () -> Void
    let zoom: () -> Void
    private var editor: EditorCoordinator? { tools.editor }

    var body: some View {
        ScrollView(.horizontal, showsIndicators: false) {
            HStack(spacing: 0) {
                Menu {
                    Button("Text") { editor?.format("") }
                    Button("Heading 1") { editor?.format("# ") }
                    Button("Heading 2") { editor?.format("## ") }
                    Button("Heading 3") { editor?.format("### ") }
                    Button("Quote", systemImage: "text.quote") { editor?.format("> ") }
                    Button("Numbered list", systemImage: "list.number") { editor?.format("1. ") }
                    Button("Divider") { editor?.insertBelow("---") }
                    Button("Code block") { editor?.insertBelow(EditorCoordinator.fence) }
                } label: { icon("textformat", "Block style") }
                action("checklist", "Task") { editor?.format("- [ ] ") }
                action("list.bullet", "Bullet list") { editor?.format("- ") }
                action("bold", "Bold") { editor?.wrap("**") }.keyboardShortcut("b")
                action("italic", "Italic") { editor?.wrap("*") }.keyboardShortcut("i")
                action("link", "Link note", link)
                action("rectangle.stack", "Live Blocks", live)
                action("photo", "Insert photo", photo)
                action("tablecells", "Insert table") { editor?.insertBelow(EditorCoordinator.grid) }
                action("increase.indent", "Indent") { editor?.indent(true) }
                action("decrease.indent", "Outdent") { editor?.indent(false) }
                action("arrow.up", "Move block up") { editor?.moveBlock(-1) }
                action("arrow.down", "Move block down") { editor?.moveBlock(1) }
                action("arrow.up.left.and.arrow.down.right", "Focus block", zoom)
                action("arrow.uturn.backward", "Undo") { editor?.view.undoManager?.undo() }
                action("arrow.uturn.forward", "Redo") { editor?.view.undoManager?.redo() }
            }.padding(.horizontal, 6)
        }
        .background(.bar)
        .overlay(alignment: .top) { Divider() }
    }

    private func icon(_ symbol: String, _ label: String) -> some View {
        Image(systemName: symbol).frame(width: 44, height: 44).contentShape(Rectangle()).accessibilityLabel(label)
    }

    private func action(_ symbol: String, _ label: String, _ run: @escaping () -> Void) -> some View {
        Button(action: run) { icon(symbol, label) }.foregroundStyle(.primary)
    }
}
