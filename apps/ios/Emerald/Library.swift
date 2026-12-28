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
    var text: String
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
        unsaved = [:]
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
            return Draft(path: path, original: text, text: text)
        } catch {
            message = "Cannot open this note. \(reason(error))"
            return nil
        }
    }

    /// Returns the draft to keep editing. Its path changes if the text had to go to a new note.
    // shortcut: no NSFileCoordinator, add it if iCloud reports conflicts while both apps are open.
    func save(_ draft: Draft) -> Draft {
        guard draft.text != draft.original, let vault else { return draft }
        do {
            let path = try vault.save(path: draft.path, original: draft.original, text: draft.text)
            unsaved[draft.path] = nil
            revision += 1
            if path != draft.path {
                message = "This note was changed somewhere else. Your version is saved as “\(path)”."
            }
            return Draft(path: path, original: draft.text, text: draft.text)
        } catch {
            unsaved[draft.path] = draft
            message = "Could not save. Your text is kept while Emerald stays open. \(reason(error))"
            return draft
        }
    }
}
