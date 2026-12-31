import Foundation
import Observation

/// The generated error type has no readable description of its own.
func reason(_ error: Error) -> String {
    if case VaultError.Failed(let message) = error { return message }
    return error.localizedDescription
}

/// Text being edited, and the file contents it is based on.
struct Draft {
    var path: String
    var original: String
    /// Uses plain line breaks, also when the file has Windows ones.
    var text: String
    /// Set while an encrypted note is unlocked.
    private(set) var secret: Secret?
    /// `original` before encryption.
    private let plain: String
    /// Set when the password was added or removed, which also has to be saved.
    private var resealed = false
    let isLocked: Bool

    init(path: String, original: String) {
        self.init(path: path, original: original, plain: original, secret: nil)
    }

    init(path: String, original: String, plain: String, secret: Secret?) {
        self.path = path
        self.original = original
        self.plain = plain
        self.secret = secret
        isLocked = secret == nil && secretPayload(text: original) != nil
        text = Self.usesCRLF(plain) ? plain.replacingOccurrences(of: "\r\n", with: "\n") : plain
    }

    /// The whole text with the line breaks of the file.
    var contents: String {
        Self.usesCRLF(plain) ? text.replacingOccurrences(of: "\n", with: "\r\n") : text
    }
    var isEdited: Bool { resealed || contents != plain }

    func unlocked(password: String) throws -> Draft {
        let (secret, plain) = try Secret.open(original, password: password)
        return Draft(path: path, original: original, plain: plain, secret: secret)
    }

    mutating func encrypt(password: String) throws {
        guard fields(text: text) != nil else {
            throw SecretError("This note has complex properties. Simplify them in Markdown source first.")
        }
        secret = try Secret(password: password)
        resealed = true
    }

    mutating func removePassword() {
        secret = nil
        text = editField(text: text, key: "encrypted", value: nil) ?? text
        resealed = true
    }

    private static func usesCRLF(_ text: String) -> Bool {
        text.contains("\r\n") && !text.replacingOccurrences(of: "\r\n", with: "").contains("\n")
    }
}

/// The open vault. Rust owns the files and the index; this keeps the views up to date.
@MainActor @Observable
final class Library {
    private(set) var vault: Vault?
    /// Changes whenever the index does, so lists that read it are redrawn.
    private(set) var revision = 0
    private(set) var isExternal = false
    private(set) var name = ""
    var message: String?
    /// Edits that could not be saved, kept until their note is opened again.
    private var unsaved: [String: Draft] = [:]
    private var scoped: URL?

    private var preferences = ""
    private(set) var favorites: [String] = []
    private(set) var recent: [String] = []

    func visit(_ path: String) {
        recent = [path] + recent.filter { $0 != path }.prefix(29)
        UserDefaults.standard.set(recent, forKey: preferences + ".recent")
    }

    func favorite(_ path: String) {
        if favorites.contains(path) { favorites.removeAll { $0 == path } }
        else { favorites.append(path) }
        UserDefaults.standard.set(favorites, forKey: preferences + ".favorites")
    }

    func notes(_ paths: [String]) -> [Item] {
        _ = revision
        return paths.compactMap { path in
            guard vault?.summary(path: path) != nil else { return nil }
            return Item(path: path, name: (path as NSString).lastPathComponent.deletingSuffixMD, isFolder: false)
        }
    }

    func today() -> String? {
        let date = DateFormatter()
        date.locale = Locale(identifier: "en_US_POSIX")
        date.dateFormat = "yyyy-MM-dd"
        let day = date.string(from: Date())
        let path = "Journal/\(day).md"
        return vault?.summary(path: path) != nil ? path : create(in: "Journal", name: day)
    }

    func newFolder(_ path: String) {
        do {
            try vault?.createFolder(path: path)
            revision += 1
        } catch { message = reason(error) }
    }

    func move(_ item: Item, to target: String?) {
        func matches(_ path: String) -> Bool {
            path == item.path || (item.isFolder && path.hasPrefix(item.path + "/"))
        }
        guard !unsaved.keys.contains(where: matches) else {
            message = "Save your edits before moving this item."
            return
        }
        func updated(_ path: String) -> String? {
            guard matches(path) else { return path }
            return target.map { $0 + path.dropFirst(item.path.count) }
        }
        do {
            let skipped = try vault?.relocate(path: item.path, destination: target, directory: item.isFolder) ?? 0
            if skipped > 0 { message = "Links in \(skipped) notes were not updated because the files changed elsewhere." }
            favorites = favorites.compactMap(updated)
            recent = recent.compactMap(updated)
            UserDefaults.standard.set(favorites, forKey: preferences + ".favorites")
            UserDefaults.standard.set(recent, forKey: preferences + ".recent")
            revision += 1
        } catch { message = reason(error) }
    }

    private static let bookmarkKey = "vaultBookmark"

    func open() async {
        guard let data = UserDefaults.standard.data(forKey: Self.bookmarkKey) else {
            await open(.documentsDirectory, external: false)
            return
        }
        do {
            var stale = false
            let url = try URL(resolvingBookmarkData: data, bookmarkDataIsStale: &stale)
            await open(url, external: true)
            if stale, vault != nil { try remember(url) }
        } catch {
            message = "Cannot open your vault folder. Choose it again from the menu. \(reason(error))"
        }
    }

    /// Opens a folder picked in Files and remembers it for the next launch.
    func choose(_ url: URL) async {
        if await open(url, external: true) {
            do { try remember(url) } catch { message = reason(error) }
        }
    }

    func useDeviceFolder() async {
        if await open(.documentsDirectory, external: false) {
            UserDefaults.standard.removeObject(forKey: Self.bookmarkKey)
        }
    }

    private func remember(_ url: URL) throws {
        UserDefaults.standard.set(try url.bookmarkData(), forKey: Self.bookmarkKey)
    }

    @discardableResult
    private func open(_ url: URL, external: Bool) async -> Bool {
        guard unsaved.isEmpty else {
            message = "Save your edits before switching vaults."
            return false
        }
        let access = external && url.startAccessingSecurityScopedResource()
        do {
            let path = url.path(percentEncoded: false)
            vault = try await Task.detached { try Vault(root: path) }.value
        } catch {
            if access { url.stopAccessingSecurityScopedResource() }
            message = "Cannot open \(url.lastPathComponent). \(reason(error))"
            return false
        }
        scoped?.stopAccessingSecurityScopedResource()
        scoped = access ? url : nil
        isExternal = external
        name = external ? url.lastPathComponent : "Emerald"
        preferences = external ? url.standardizedFileURL.path : "device"
        favorites = UserDefaults.standard.stringArray(forKey: preferences + ".favorites") ?? []
        recent = UserDefaults.standard.stringArray(forKey: preferences + ".recent") ?? []
        revision += 1
        return true
    }

    func refresh() async {
        guard let vault else { return }
        let errors = await Task.detached { vault.refresh() }.value
        revision += 1
        if errors > 0 { message = "Skipped \(errors) unreadable files or folders." }
    }

    func list(_ folder: String) -> [Item] {
        _ = revision
        return vault?.list(parent: folder) ?? []
    }

    func search(_ query: String) -> [Match] {
        _ = revision
        return vault?.search(query: query) ?? []
    }

    func create(in folder: String, name: String) -> String? {
        do {
            let path = try vault?.create(parent: folder, name: name)
            revision += 1
            return path
        } catch {
            message = reason(error)
            return nil
        }
    }

    func load(_ path: String) async -> Draft? {
        if let draft = unsaved[path] { return draft }
        guard let vault else { return nil }
        do {
            let text = try await Task.detached { try vault.read(path: path) }.value
            return Draft(path: path, original: text)
        } catch {
            message = "Cannot open this note. \(reason(error))"
            return nil
        }
    }

    /// Returns the draft to keep editing. Its path changes if the text had to go to a new note.
    // shortcut: no NSFileCoordinator, add it if iCloud reports conflicts while both apps are open.
    func save(_ draft: Draft) -> Draft {
        guard draft.isEdited, let vault else { return draft }
        do {
            let plain = draft.contents
            let file = try draft.secret?.seal(plain) ?? plain
            let path = try vault.save(path: draft.path, original: draft.original, text: file)
            unsaved[draft.path] = nil
            revision += 1
            if path != draft.path {
                message = "This note was changed somewhere else. Your version is saved as “\(path)”."
            }
            return Draft(path: path, original: file, plain: plain, secret: draft.secret)
        } catch {
            unsaved[draft.path] = draft
            message = "Could not save. Your text is kept while Emerald stays open. \(reason(error))"
            return draft
        }
    }
}

extension String {
    var deletingSuffixMD: String { hasSuffix(".md") ? String(dropLast(3)) : self }
}
