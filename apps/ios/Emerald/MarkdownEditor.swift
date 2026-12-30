import SwiftUI

/// Edits a note as formatted text. Rust decides what each part of the text is. The Markdown
/// syntax stays in the text and is only hidden, except in the block with the cursor.
struct MarkdownEditor: UIViewRepresentable {
    @Binding var text: String
    @Binding var focused: Bool
    let tools: EditorTools
    let source: Bool
    let liveVersion: Int
    let pickLive: (LiveProvider) -> Void
    let inspect: (PlacedBlock) -> Void
    let follow: (String) -> Void
    let imageFile: (String) -> String?

    func makeUIView(context: Context) -> UITextView {
        let editor = context.coordinator
        tools.editor = editor
        editor.parent = self
        editor.load(text)
        // There is nothing to read in an empty note.
        if text.isEmpty { DispatchQueue.main.async { editor.view.becomeFirstResponder() } }
        return editor.view
    }

    func updateUIView(_ view: UITextView, context: Context) {
        let changed = context.coordinator.parent?.source != source
        if context.coordinator.parent?.liveVersion != liveVersion {
            context.coordinator.resetLive()
        }
        context.coordinator.parent = self
        if changed { context.coordinator.restyle() }
        if view.text != text { context.coordinator.load(text) }
        if !focused, view.isFirstResponder, context.coordinator.wasFocused { view.resignFirstResponder() }
    }

    func makeCoordinator() -> EditorCoordinator { EditorCoordinator() }
}

/// A block with its place in the note. Equal blocks need no new styling.
struct PlacedBlock {
    var block: StyledBlock
    var text: String
    var active: Bool
    var start: Int
    /// Drawn in place of a table or picture.
    var picture: UIImage?

    var range: NSRange { NSRange(location: start, length: Int(block.length)) }

    func looksLike(_ other: PlacedBlock) -> Bool {
        active == other.active && picture === other.picture && text == other.text && block == other.block
    }
}

@MainActor
final class EditorCoordinator: NSObject, UITextViewDelegate, UIGestureRecognizerDelegate {
    var parent: MarkdownEditor?
    let view: EditorTextView
    private(set) var wasFocused = false
    private let layout = BlockLayoutManager()
    private var images: [String: UIImage] = [:]
    private var loading: Set<String> = []
    private var tables: [String: UIImage] = [:]

    private var entries: [String: LiveEntry] = [:]
    private var cards: [LiveReference: UIImage] = [:]

    func resetLive() {
        entries.removeAll()
        restyle()
    }

    func entry(for ref: LiveReference) -> LiveEntry {
        if let entry = entries[ref.cacheKey] { return entry }
        let entry = LiveEntry()
        entries[ref.cacheKey] = entry
        entry.changed = { [weak self] in
            guard let self else { return }
            cards = cards.filter { $0.key.cacheKey != ref.cacheKey }
            update()
        }
        return entry
    }

    private enum Target {
        case attachment(PlacedBlock)
        case task(PlacedBlock)
        case link(String)
    }

    override init() {
        let storage = NSTextStorage()
        let container = NSTextContainer(size: CGSize(width: 0, height: CGFloat.greatestFiniteMagnitude))
        container.widthTracksTextView = true
        container.lineFragmentPadding = 0
        layout.addTextContainer(container)
        storage.addLayoutManager(layout)
        view = EditorTextView(frame: .zero, textContainer: container)
        super.init()
        layout.showLive = { [weak self] ref in
            guard let self else { return }
            LiveStore.shared.load(ref, into: entry(for: ref))
        }
        view.delegate = self
        view.smartDashesType = .no
        view.smartQuotesType = .no
        view.smartInsertDeleteType = .no
        view.keyboardDismissMode = .interactive
        view.alwaysBounceVertical = true
        view.textContainerInset = UIEdgeInsets(top: 12, left: 16, bottom: 32, right: 16)
        view.accessibilityLabel = "Note text"
        view.accessibilityCustomActions = [
            UIAccessibilityCustomAction(name: "Toggle task at cursor") { [weak self] _ in self?.toggleAtCursor() ?? false },
            UIAccessibilityCustomAction(name: "Open link at cursor") { [weak self] _ in self?.followAtCursor() ?? false },
        ]
        view.onResize = { [weak self] in self?.restyle() }
        view.registerForTraitChanges([UITraitPreferredContentSizeCategory.self, UITraitUserInterfaceStyle.self]) {
            [weak self] (_: EditorTextView, _) in self?.restyle()
        }
        let tap = UITapGestureRecognizer(target: self, action: #selector(tapped))
        tap.delegate = self
        view.addGestureRecognizer(tap)
    }

    // MARK: Styling

    func load(_ text: String) {
        let selection = view.selectedRange
        view.undoManager?.removeAllActions()
        view.text = text
        let length = view.textStorage.length
        let start = min(selection.location, length)
        view.selectedRange = NSRange(location: start, length: min(selection.length, length - start))
        restyle()
    }

    func restyle() {
        layout.blocks = []
        tables = [:]
        cards.removeAll()
        update()
    }

    private func update() {
        // Styling would end the composition of accented or East Asian characters.
        guard view.markedTextRange == nil else { return }
        let source = view.text ?? ""
        if parent?.source == true {
            layout.blocks = []
            let attributes: [NSAttributedString.Key: Any] = [.font: Fonts.code, .foregroundColor: UIColor.label]
            view.textStorage.setAttributes(attributes, range: NSRange(location: 0, length: view.textStorage.length))
            view.typingAttributes = attributes
            view.setNeedsDisplay()
            return
        }
        let whole = source as NSString
        let cursor = view.isFirstResponder ? view.selectedRange : nil
        var start = 0
        let new = styleNote(text: source).map { block in
            defer { start += Int(block.length) + 1 }
            let end = start + Int(block.length)
            var placed = PlacedBlock(
                block: block,
                text: whole.substring(with: NSRange(location: start, length: Int(block.length))),
                active: cursor.map { $0.location <= end && NSMaxRange($0) >= start } ?? false,
                start: start
            )
            switch block.kind {
            case .live, .image, .table: placed.active = false
            default: break
            }
            if !placed.active { placed.picture = picture(for: placed) }
            return placed
        }
        // Only the blocks between the unchanged ones at both ends need work.
        if !entries.isEmpty {
            let references = Set(new.compactMap { placed -> LiveReference? in
                if case .live(let ref) = placed.block.kind { return ref }
                return nil
            })
            let keys = Set(references.map(\.cacheKey))
            entries = entries.filter { keys.contains($0.key) }
            cards = cards.filter { references.contains($0.key) }
        }
        let old = layout.blocks
        let common = min(old.count, new.count)
        var head = 0
        while head < common, new[head].looksLike(old[head]) { head += 1 }
        var tail = 0
        while tail < common - head, new[new.count - 1 - tail].looksLike(old[old.count - 1 - tail]) { tail += 1 }
        layout.blocks = new
        let storage = view.textStorage
        storage.beginEditing()
        for placed in new[head..<(new.count - tail)] { style(placed, in: storage) }
        storage.endEditing()
        view.setNeedsDisplay()
        view.typingAttributes = [.font: Fonts.body, .foregroundColor: UIColor.label]
    }

    private func style(_ placed: PlacedBlock, in storage: NSTextStorage) {
        let block = placed.block
        let total = storage.length
        func absolute(_ range: TextRange) -> NSRange {
            NSIntersectionRange(
                NSRange(location: placed.start + Int(range.start), length: Int(range.length)),
                NSRange(location: 0, length: total)
            )
        }
        let all = absolute(TextRange(start: 0, length: block.length + 1))
        guard all.length > 0 else { return }

        var font = Fonts.body
        var color = UIColor.label
        let paragraph = NSMutableParagraphStyle()
        paragraph.paragraphSpacing = 6
        var extra: [NSAttributedString.Key: Any] = [:]
        switch block.kind {
        case .heading(let level):
            font = Fonts.heading(level)
            paragraph.paragraphSpacingBefore = placed.start == 0 ? 0 : 10
        case .task(done: true):
            color = .secondaryLabel
            extra[.strikethroughStyle] = NSUnderlineStyle.single.rawValue
        case .quote:
            font = font.adding(.traitItalic)
            color = .secondaryLabel
        case .code:
            font = Fonts.code
            paragraph.paragraphSpacing = 0
        case .properties:
            font = .preferredFont(forTextStyle: .subheadline)
            paragraph.paragraphSpacing = 2
        case .table where placed.active:
            font = Fonts.code
            paragraph.paragraphSpacing = 0
        default: break
        }

        // Keeps lines whose text is all hidden, such as dividers and empty tasks.
        if ![.code, .properties].contains(block.kind) { paragraph.minimumLineHeight = font.lineHeight }
        let gutter = BlockLayoutManager.gutter(block)
        if gutter > 0 {
            paragraph.headIndent = gutter
            // The marker hangs in the gutter, so the text stays put when it is shown or hidden.
            var marker = (placed.text as NSString).substring(to: Int(block.prefix))
            if !placed.active { marker = block.kind == .number ? marker.trimmingCharacters(in: .whitespaces) + " " : "" }
            let width = (marker as NSString).size(withAttributes: [.font: font]).width
            paragraph.firstLineHeadIndent = max(0, gutter - width)
        }
        storage.setAttributes(
            extra.merging([.font: font, .foregroundColor: color, .paragraphStyle: paragraph]) { $1 },
            range: all
        )
        for item in block.styles { storage.apply(item.style, font: font, range: absolute(item.range)) }
        for range in block.hidden {
            let range = absolute(range)
            if placed.active {
                // The source of a table or picture is all there is to read while editing it.
                let isSource = range.length >= placed.range.length && block.kind != .divider
                storage.addAttribute(.foregroundColor, value: isSource ? UIColor.label : .tertiaryLabel, range: range)
            } else {
                storage.hide(range)
            }
        }
        // Hidden lines still take their paragraph spacing.
        if !placed.active, [.code, .properties].contains(block.kind) {
            let flat = paragraph.mutableCopy() as! NSMutableParagraphStyle
            flat.paragraphSpacing = 0
            for range in block.hidden { storage.addAttribute(.paragraphStyle, value: flat, range: absolute(range)) }
        }
        if let picture = placed.picture {
            // The first line makes room for the picture and the others collapse.
            let flat = NSMutableParagraphStyle()
            storage.addAttribute(.paragraphStyle, value: flat, range: all)
            let room = NSMutableParagraphStyle()
            room.minimumLineHeight = picture.size.height
            room.paragraphSpacing = 10
            room.lineBreakMode = .byClipping
            storage.addAttribute(.paragraphStyle, value: room, range: (storage.string as NSString).paragraphRange(for: NSRange(location: placed.start, length: 0)))
        }
    }

    // MARK: Tables and pictures

    private func picture(for placed: PlacedBlock) -> UIImage? {
        let width = view.textContainer.size.width
        guard width > 0 else { return nil }
        switch placed.block.kind {
        case .live(let ref):
            if let picture = cards[ref] { return picture }
            let image = LiveCard(ref: ref, entry: entry(for: ref)).render(width: width, traits: view.traitCollection)
            cards[ref] = image
            return image
        case .table(let rows):
            if let image = tables[placed.text] { return image }
            let image = drawTable(rows, width: width, traits: view.traitCollection)
            tables[placed.text] = image
            return image
        case .image(let target):
            guard let file = parent?.imageFile(target) else {
                return label("Picture not found: \(target)", width: width)
            }
            guard let image = images[file] else {
                loadImage(file)
                return label("Loading picture…", width: width)
            }
            let scale = min(1, width / image.size.width)
            let key = "\(file)\n\(width)"
            if let sized = images[key] { return sized }
            let sized = image.preparingThumbnail(of: CGSize(width: image.size.width * scale, height: image.size.height * scale)) ?? image
            images[key] = sized
            return sized
        default: return nil
        }
    }

    private func loadImage(_ file: String) {
        guard loading.insert(file).inserted else { return }
        Task {
            let image = await Task.detached { UIImage(contentsOfFile: file)?.preparingForDisplay() }.value
            images[file] = image ?? label("Cannot show this picture", width: 240)
            restyle()
        }
    }

    private func label(_ text: String, width: CGFloat) -> UIImage {
        if let image = tables[text] { return image }
        let cell = TableCell(text: text, hidden: [], styles: [])
        let image = drawTable([[cell]], width: width, traits: view.traitCollection)
        tables[text] = image
        return image
    }

    var blocks: [PlacedBlock] { layout.blocks }

    func jump(_ offset: Int) {
        let selection = NSRange(location: min(offset, view.textStorage.length), length: 0)
        view.selectedRange = selection
        view.scrollRangeToVisible(selection)
        view.flashScrollIndicators()
    }

    func wrap(_ marker: String, closing: String? = nil) {
        let range = view.selectedRange
        let content = view.textStorage.attributedSubstring(from: range).string
        replace(range, with: marker + content + (closing ?? marker))
        view.selectedRange = NSRange(location: range.location + marker.utf16.count, length: range.length)
    }

    static let grid = "| A | B |\n| --- | --- |\n|   |   |"
    static let fence = "```\n\n```"

    func insertBelow(_ value: String) {
        guard let block = block(at: view.selectedRange.location) else { return }
        let at = NSMaxRange(block.range)
        let insert = (block.text.isEmpty ? "" : "\n") + value + "\n"
        replace(NSRange(location: at, length: 0), with: insert)
        jump(at + insert.utf16.count - (value == Self.fence ? 5 : 0))
    }

    func format(_ marker: String) {
        guard let block = block(at: view.selectedRange.location) else { return }
        switch block.block.kind {
        case .live, .image, .table, .code, .properties, .divider: return
        default: break
        }
        let prefix = String(block.text.prefix { $0 == " " || $0 == "\t" }) + marker
        let length = Int(block.block.prefix)
        let offset = max(0, view.selectedRange.location - block.start - length)
        replace(NSRange(location: block.start, length: length), with: prefix)
        jump(block.start + prefix.utf16.count + offset)
    }

    func moveBlock(_ delta: Int) {
        guard let i = blocks.lastIndex(where: { $0.start <= view.selectedRange.location }),
              blocks.indices.contains(i + delta) else { return }
        let a = blocks[min(i, i + delta)], b = blocks[max(i, i + delta)]
        guard a.block.kind != .properties else { return }
        replace(NSRange(location: a.start, length: NSMaxRange(b.range) - a.start), with: b.text + "\n" + a.text)
        jump(delta < 0 ? a.start : a.start + b.text.utf16.count + 1)
    }

    func indent(_ increase: Bool) {
        guard let block = block(at: view.selectedRange.location), block.block.kind != .properties else { return }
        let count = increase ? 0 : block.text.hasPrefix("  ") ? 2 : block.text.hasPrefix("\t") ? 1 : 0
        let offset = max(block.start, view.selectedRange.location + (increase ? 2 : -count))
        replace(NSRange(location: block.start, length: count), with: increase ? "  " : "")
        jump(offset)
    }

    // MARK: Editing

    func textViewDidChange(_ textView: UITextView) {
        update()
        parent?.text = view.text
    }

    func textViewDidChangeSelection(_ textView: UITextView) { update() }

    func textViewDidBeginEditing(_ textView: UITextView) { focus(true) }

    func textViewDidEndEditing(_ textView: UITextView) { focus(false) }

    private func focus(_ on: Bool) {
        update()
        // Done resigns first responder during updateUIView. The binding is already
        // false in that callback, so only propagate focus changes initiated by UIKit.
        if parent?.focused != on { parent?.focused = on }
        // SwiftUI delivers the new value later. Until then `focused` still holds the old one.
        DispatchQueue.main.async { self.wasFocused = on }
    }

    func textView(_ textView: UITextView, shouldChangeTextIn range: NSRange, replacementText text: String) -> Bool {
        guard parent?.source != true else { return true }
        // Treat each hidden reference as one attachment, including when pasting or
        // deleting the newline separating it from ordinary text.
        if !entries.isEmpty {
            for item in blocks {
                guard case .live = item.block.kind else { continue }
                let end = NSMaxRange(item.range)
                if range.location > item.start && range.location < end ||
                    NSMaxRange(range) > item.start && NSMaxRange(range) < end { return false }
                if range.location == end && !text.hasPrefix("\n") {
                    if !text.isEmpty { replace(range, with: "\n" + text) }
                    return false
                }
                if NSMaxRange(range) == item.start && !text.hasSuffix("\n") {
                    if !text.isEmpty { replace(range, with: text + "\n") }
                    return false
                }
            }
        }
        guard text == "\n", let placed = block(at: range.location) else { return true }
        if range.length == 0, range.location == NSMaxRange(placed.range), placed.text.hasPrefix("/") {
            let command = placed.text.lowercased()
            let providers: [String: LiveProvider] = ["/": .imdb, "/live": .imdb, "/imdb": .imdb,
                                                     "/fide": .fide, "/chess": .results, "/chess-results": .results]
            if let provider = providers[command] {
                parent?.pickLive(provider)
                return false
            }
            let commands = [
                "/h1": "# ", "/h2": "## ", "/h3": "### ", "/task": "- [ ] ", "/bullet": "- ",
                "/number": "1. ", "/quote": "> ", "/divider": "---\n", "/code": Self.fence,
                "/table": Self.grid + "\n"
            ]
            if let value = commands[placed.text.lowercased()] {
                replace(placed.range, with: value)
                jump(placed.start + (value == Self.fence ? 4 : value.utf16.count))
                return false
            }
        }
        guard placed.block.prefix > 0,
              range.location >= placed.start + Int(placed.block.prefix)
        else { return true }
        if case .heading = placed.block.kind { return true }
        if let marker = nextMarker(line: placed.text) {
            replace(range, with: "\n" + marker)
        } else {
            replace(placed.range, with: "")
        }
        return false
    }

    /// Replaces text as if it was typed, so it can be undone.
    func replace(_ range: NSRange, with text: String) {
        guard let start = view.position(from: view.beginningOfDocument, offset: range.location),
              let end = view.position(from: start, offset: range.length),
              let target = view.textRange(from: start, to: end)
        else { return }
        view.replace(target, withText: text)
        textViewDidChange(view)
    }

    private func block(at location: Int) -> PlacedBlock? {
        layout.blocks.last { $0.start <= location }
    }

    private func toggle(_ placed: PlacedBlock) {
        let selection = view.selectedRange
        replace(placed.range, with: toggleTask(line: placed.text))
        // Checked and unchecked tasks have the same length.
        view.selectedRange = selection
    }

    private func toggleAtCursor() -> Bool {
        guard let placed = block(at: view.selectedRange.location), case .task = placed.block.kind else { return false }
        toggle(placed)
        return true
    }

    private func followAtCursor() -> Bool {
        guard let link = link(at: view.selectedRange.location) else { return false }
        parent?.follow(link)
        return true
    }

    private func link(at location: Int) -> String? {
        guard let placed = block(at: location) else { return nil }
        for item in placed.block.styles {
            if case .link(let target) = item.style,
               NSLocationInRange(location - placed.start, NSRange(location: Int(item.range.start), length: Int(item.range.length))) {
                return target
            }
        }
        return nil
    }

    // MARK: Taps on checkboxes and links

    private func target(at point: CGPoint) -> Target? {
        let point = CGPoint(x: point.x - view.textContainerInset.left, y: point.y - view.textContainerInset.top)
        guard view.textStorage.length > 0 else { return nil }
        for block in layout.blocks where block.picture != nil {
            if let picture = block.picture, let marker = layout.markerRect(block),
               CGRect(origin: marker.origin, size: picture.size).contains(point) { return .attachment(block) }
        }
        let glyph = layout.glyphIndex(for: point, in: view.textContainer)
        let location = layout.characterIndexForGlyph(at: glyph)
        // Where the cursor is, a tap moves it.
        guard let placed = block(at: location), !placed.active else { return nil }
        if case .task = placed.block.kind, let box = layout.markerRect(placed),
           box.insetBy(dx: -8, dy: -4).contains(point) {
            return .task(placed)
        }
        let bounds = layout.boundingRect(forGlyphRange: NSRange(location: glyph, length: 1), in: view.textContainer)
        if bounds.insetBy(dx: -2, dy: -2).contains(point), let link = link(at: location) { return .link(link) }
        return nil
    }

    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldReceive touch: UITouch) -> Bool {
        target(at: touch.location(in: view)) != nil
    }

    func gestureRecognizer(_ recognizer: UIGestureRecognizer, shouldBeRequiredToFailBy other: UIGestureRecognizer) -> Bool {
        other is UITapGestureRecognizer
    }

    @objc private func tapped(_ recognizer: UITapGestureRecognizer) {
        switch target(at: recognizer.location(in: view)) {
        case .attachment(let placed): parent?.inspect(placed)
        case .task(let placed): toggle(placed)
        case .link(let link): parent?.follow(link)
        case nil: break
        }
    }
}

final class EditorTextView: UITextView {
    var onResize: (() -> Void)?
    private var width: CGFloat = 0

    /// The empty last line has no text of its own, so it would copy the size of a hidden line.
    override func caretRect(for position: UITextPosition) -> CGRect {
        var caret = super.caretRect(for: position)
        caret.size.height = max(caret.height, Fonts.body.lineHeight)
        return caret
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        if bounds.width != width {
            width = bounds.width
            onResize?()
        }
    }
}
