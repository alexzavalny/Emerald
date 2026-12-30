import UIKit

enum Fonts {
    static var body: UIFont { .preferredFont(forTextStyle: .body) }
    static var code: UIFont {
        UIFontMetrics(forTextStyle: .body).scaledFont(for: .monospacedSystemFont(ofSize: 15, weight: .regular))
    }
    static func heading(_ level: UInt8) -> UIFont {
        let style: UIFont.TextStyle = level == 1 ? .title1 : level == 2 ? .title2 : .title3
        return .preferredFont(forTextStyle: style).adding(.traitBold)
    }
}

extension UIColor {
    static var accent: UIColor { UIColor(named: "AccentColor") ?? .tintColor }
}

extension UIFont {
    func adding(_ trait: UIFontDescriptor.SymbolicTraits) -> UIFont {
        let traits = fontDescriptor.symbolicTraits.union(trait)
        return fontDescriptor.withSymbolicTraits(traits).map { UIFont(descriptor: $0, size: 0) } ?? self
    }
}

extension NSMutableAttributedString {
    func apply(_ style: TextStyle, font: UIFont, range: NSRange) {
        switch style {
        case .bold: addAttribute(.font, value: font.adding(.traitBold), range: range)
        case .italic: addAttribute(.font, value: font.adding(.traitItalic), range: range)
        case .strike: addAttribute(.strikethroughStyle, value: NSUnderlineStyle.single.rawValue, range: range)
        case .code:
            addAttributes([.font: Fonts.code, .backgroundColor: UIColor.secondarySystemFill], range: range)
        case .link, .tag: addAttribute(.foregroundColor, value: UIColor.accent, range: range)
        case .propertyName: addAttribute(.foregroundColor, value: UIColor.secondaryLabel, range: range)
        }
    }

    /// Keeps the characters but gives them no visible size.
    func hide(_ range: NSRange) {
        addAttributes([.font: UIFont.systemFont(ofSize: 0.01), .foregroundColor: UIColor.clear], range: range)
        removeAttribute(.strikethroughStyle, range: range)
    }
}

/// Draws what hidden Markdown stands for: bullets, checkboxes, quote bars and pictures.
final class BlockLayoutManager: NSLayoutManager {
    var blocks: [PlacedBlock] = []
    var showLive: ((LiveReference) -> Void)?

    /// Space to the left of the text.
    static func gutter(_ block: StyledBlock) -> CGFloat {
        let indent = CGFloat(block.indent) * 22
        switch block.kind {
        case .bullet, .number: return indent + 22
        case .task: return indent + 32
        case .quote: return indent + 16
        case .code: return 12
        default: return indent
        }
    }

    /// Where the bullet or checkbox goes, next to the first line.
    func markerRect(_ placed: PlacedBlock) -> CGRect? {
        guard placed.start < (textStorage?.length ?? 0) else { return nil }
        let line = lineFragmentRect(forGlyphAt: glyphIndexForCharacter(at: placed.start), effectiveRange: nil)
        let left = CGFloat(placed.block.indent) * 22
        return CGRect(x: left, y: line.minY, width: Self.gutter(placed.block) - left, height: Fonts.body.lineHeight)
    }

    override func setExtraLineFragmentRect(_ rect: CGRect, usedRect: CGRect, textContainer: NSTextContainer) {
        var rect = rect, used = usedRect
        rect.size.height = max(rect.height, Fonts.body.lineHeight)
        used.size.height = max(used.height, Fonts.body.lineHeight)
        super.setExtraLineFragmentRect(rect, usedRect: used, textContainer: textContainer)
    }

    override func drawBackground(forGlyphRange glyphs: NSRange, at origin: CGPoint) {
        let shown = characterRange(forGlyphRange: glyphs, actualGlyphRange: nil)
        for placed in blocks where NSIntersectionRange(placed.range, shown).length > 0 {
            if case .live(let ref) = placed.block.kind { showLive?(ref) }
            draw(placed, at: origin)
        }
        super.drawBackground(forGlyphRange: glyphs, at: origin)
    }

    private func draw(_ placed: PlacedBlock, at origin: CGPoint) {
        guard let container = textContainers.first else { return }
        let area = boundingRect(
            forGlyphRange: glyphRange(forCharacterRange: placed.range, actualCharacterRange: nil),
            in: container
        ).offsetBy(dx: origin.x, dy: origin.y)
        let width = container.size.width
        if case .code = placed.block.kind {
            UIColor.secondarySystemFill.setFill()
            let box = CGRect(x: origin.x, y: area.minY - 3, width: width, height: area.height + 6)
            UIBezierPath(roundedRect: box, cornerRadius: 6).fill()
            return
        }
        if case .quote = placed.block.kind {
            UIColor.accent.setFill()
            let left = origin.x + CGFloat(placed.block.indent) * 22
            UIBezierPath(roundedRect: CGRect(x: left, y: area.minY, width: 3, height: area.height), cornerRadius: 1.5).fill()
            return
        }
        guard !placed.active, let marker = markerRect(placed)?.offsetBy(dx: origin.x, dy: origin.y) else { return }
        switch placed.block.kind {
        case .bullet:
            UIColor.secondaryLabel.setFill()
            UIBezierPath(ovalIn: CGRect(x: marker.minX + 6, y: marker.midY - 2.5, width: 5, height: 5)).fill()
        case .task(let done):
            let icon = UIImage(systemName: done ? "checkmark.circle.fill" : "circle", withConfiguration: UIImage.SymbolConfiguration(font: Fonts.body, scale: .large))
            guard let icon = icon?.withTintColor(.accent, renderingMode: .alwaysOriginal) else { return }
            icon.draw(at: CGPoint(x: marker.minX, y: marker.midY - icon.size.height / 2))
        case .divider:
            UIColor.separator.setFill()
            UIRectFill(CGRect(x: origin.x, y: marker.midY, width: width, height: 1))
        default:
            guard let picture = placed.picture, let context = UIGraphicsGetCurrentContext() else { return }
            let frame = CGRect(origin: CGPoint(x: origin.x, y: marker.minY), size: picture.size)
            context.saveGState()
            if case .image = placed.block.kind { UIBezierPath(roundedRect: frame, cornerRadius: 8).addClip() }
            picture.draw(in: frame)
            context.restoreGState()
        }
    }
}

/// Lays out a table within `width`. Wide columns wrap.
func drawTable(_ rows: [[TableCell]], width: CGFloat, traits: UITraitCollection) -> UIImage {
    let gap: CGFloat = 16, pad: CGFloat = 7
    let cells = rows.enumerated().map { index, row in
        row.map { cell in
            let font = index == 0 && rows.count > 1 ? Fonts.body.adding(.traitBold) : Fonts.body
            let text = NSMutableAttributedString(string: cell.text, attributes: [.font: font, .foregroundColor: UIColor.label])
            for item in cell.styles {
                text.apply(item.style, font: font, range: NSRange(location: Int(item.range.start), length: Int(item.range.length)))
            }
            for range in cell.hidden.reversed() {
                text.deleteCharacters(in: NSRange(location: Int(range.start), length: Int(range.length)))
            }
            return text
        }
    }
    func size(_ text: NSAttributedString, _ width: CGFloat) -> CGSize {
        let limit = CGSize(width: width, height: .greatestFiniteMagnitude)
        let box = text.boundingRect(with: limit, options: [.usesLineFragmentOrigin, .usesFontLeading], context: nil)
        return CGSize(width: ceil(box.width), height: ceil(box.height))
    }
    let count = rows.first?.count ?? 0
    var columns = (0..<count).map { column in cells.map { size($0[column], .greatestFiniteMagnitude).width }.max() ?? 0 }
    // Narrow columns keep their size and the others share what is left.
    let room = max(width - gap * CGFloat(max(count - 1, 0)), CGFloat(count))
    if columns.reduce(0, +) > room {
        var left = room
        for (done, column) in columns.indices.sorted(by: { columns[$0] < columns[$1] }).enumerated() {
            columns[column] = floor(min(columns[column], left / CGFloat(count - done)))
            left -= columns[column]
        }
    }
    let line = Fonts.body.lineHeight
    let heights = cells.map { row in
        zip(row, columns).map { size($0, $1).height }.reduce(line, max) + pad * 2
    }
    let format = UIGraphicsImageRendererFormat(for: traits)
    return UIGraphicsImageRenderer(size: CGSize(width: width, height: max(heights.reduce(0, +), 1)), format: format).image { _ in
        traits.performAsCurrent {
            var y: CGFloat = 0
            for (row, height) in zip(cells, heights) {
                var x: CGFloat = 0
                for (text, column) in zip(row, columns) {
                    text.draw(with: CGRect(x: x, y: y + pad, width: column, height: height), options: [.usesLineFragmentOrigin, .usesFontLeading], context: nil)
                    x += column + gap
                }
                y += height
                if rows.count > 1 {
                    UIColor.separator.setFill()
                    UIRectFill(CGRect(x: 0, y: y - 1, width: min(x - gap, width), height: 1))
                }
            }
        }
    }
}
