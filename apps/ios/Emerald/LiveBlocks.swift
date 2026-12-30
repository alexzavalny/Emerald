import SwiftUI

enum LiveProvider: String, CaseIterable {
    case imdb, fide, results = "chess-results"

    var name: String {
        switch self {
        case .imdb: "IMDb"
        case .fide: "FIDE"
        case .results: "Chess-Results"
        }
    }

    var prompt: String {
        switch self {
        case .imdb: "Title, IMDb link or ID"
        case .fide: "Player name, FIDE link or ID"
        case .results: "Player name, player link or event/number"
        }
    }

    var missing: String? {
        switch self {
        case .imdb where LiveSettings.key.isEmpty: "Add your OMDb key in Live Block Settings."
        case .results where LiveSettings.server.isEmpty: "Add your API address in Live Block Settings."
        default: nil
        }
    }
}

extension LiveReference {
    var provider: LiveProvider { LiveProvider(rawValue: scheme)! }
    var cacheKey: String { scheme + ":" + identifier }
}

struct LiveSettings: View {
    static var key: String { UserDefaults.standard.string(forKey: "omdbKey") ?? "" }
    static var server: String { UserDefaults.standard.string(forKey: "chessServer") ?? "" }
    @State private var keyText = Self.key
    @State private var address = Self.server
    @Environment(\.dismiss) private var dismiss

    var body: some View {
        Form {
            Section("IMDb") {
                SecureField("OMDb API key", text: $keyText)
                Link("Get an OMDb key", destination: URL(string: "https://www.omdbapi.com/apikey.aspx")!)
            }
            Section("Chess-Results") {
                TextField("API base URL", text: $address).keyboardType(.URL)
            }
            Section {
                Text("FIDE ratings come from Lichess and need no key. Settings stay on this device, outside your vault.")
            }
        }
        .textInputAutocapitalization(.never).autocorrectionDisabled()
        .navigationTitle("Live Block Settings")
        .toolbar {
            Button("Save") {
                UserDefaults.standard.set(keyText.trimmingCharacters(in: .whitespacesAndNewlines), forKey: "omdbKey")
                UserDefaults.standard.set(address.trimmingCharacters(in: .whitespacesAndNewlines), forKey: "chessServer")
                LiveStore.shared.reset()
                dismiss()
            }
        }
    }
}

private final class Listener: LiveListener {
    let receive: @Sendable (LiveDetails, UInt64) -> Void
    init(_ receive: @escaping @Sendable (LiveDetails, UInt64) -> Void) { self.receive = receive }
    func publish(details: LiveDetails, ttl: UInt64) { receive(details, ttl) }
}

@MainActor @Observable final class LiveStore {
    static let shared = LiveStore()
    private(set) var version = 0
    @ObservationIgnored private lazy var service = makeService()
    private let workers: OperationQueue = {
        let queue = OperationQueue()
        queue.maxConcurrentOperationCount = 3
        queue.qualityOfService = .userInitiated
        return queue
    }()
    private var searches: [String: (Date, [LiveHit])] = [:]

    private func makeService() -> LiveService {
        LiveService(directory: URL.cachesDirectory.appending(path: "LiveBlocks").path,
                    key: LiveSettings.key, server: LiveSettings.server)
    }

    func reset() {
        service = makeService()
        searches.removeAll()
        version += 1
    }

    func search(_ provider: LiveProvider, query: String) async throws -> [LiveHit] {
        let key = provider.rawValue + ":" + query
        if let (date, hits) = searches[key], date.timeIntervalSinceNow > -3600 { return hits }
        let client = service
        let hits = try await Task.detached {
            try client.search(scheme: provider.rawValue, query: query)
        }.value
        try Task.checkCancellation()
        guard client === service else { throw CancellationError() }
        if searches.count >= 32 { searches.removeAll() }
        searches[key] = (Date(), hits)
        return hits
    }

    func load(_ ref: LiveReference, into entry: LiveEntry, force: Bool = false) {
        guard !entry.loading, force || entry.expires < Date() else { return }
        entry.loading = true
        entry.error = nil
        let listener = Listener { [weak entry] details, ttl in
            DispatchQueue.main.async {
                entry?.details = details
                entry?.expires = Date().addingTimeInterval(Double(ttl))
                entry?.changed()
            }
        }
        workers.addOperation { [service, weak entry] in
            guard entry != nil else { return }
            do {
                let bytes = try service.resolve(reference: ref, force: force, listener: listener)
                let image = bytes.flatMap { UIImage(data: $0)?.preparingThumbnail(of: CGSize(width: 240, height: 360)) }
                DispatchQueue.main.async {
                    entry?.image = image
                    entry?.loading = false
                    entry?.changed()
                }
            } catch {
                DispatchQueue.main.async {
                    entry?.error = ref.provider.missing ?? reason(error)
                    entry?.expires = Date().addingTimeInterval(300)
                    entry?.loading = false
                    entry?.changed()
                }
            }
        }
    }
}

@MainActor @Observable final class LiveEntry {
    var details: LiveDetails?
    var image: UIImage?
    var error: String?
    var loading = false
    var expires = Date.distantPast
    var changed: () -> Void = {}
}

struct LivePicker: View {
    @State var provider: LiveProvider
    let insert: (String) -> Void
    @State private var query = ""
    @State private var hits: [LiveHit] = []
    @State private var status = ""
    @FocusState private var focused: Bool

    var body: some View {
        List {
            Picker("Provider", selection: $provider) {
                ForEach(LiveProvider.allCases, id: \.self) { Text($0.name).tag($0) }
            }.pickerStyle(.segmented).listRowInsets(EdgeInsets())
            if let message = provider.missing {
                Text(message)
            } else {
                TextField(provider.prompt, text: $query).focused($focused)
                    .autocorrectionDisabled().textInputAutocapitalization(.never)
                if !status.isEmpty { Text(status).foregroundStyle(.secondary) }
                ForEach(hits, id: \.markdown) { hit in
                    Button { insert(hit.markdown) } label: {
                        VStack(alignment: .leading, spacing: 4) {
                            Text(hit.title).font(.headline).foregroundStyle(.primary)
                            Text(hit.subtitle).font(.caption).foregroundStyle(.secondary)
                        }
                    }.buttonStyle(.plain)
                }
            }
            NavigationLink("Live Block Settings") { LiveSettings() }
        }
        .onAppear { focused = true }
        .onChange(of: provider) { query = ""; focused = true }
        .task(id: "\(LiveStore.shared.version):\(provider.rawValue):\(query)") {
            hits = []
            status = ""
            let q = query.trimmingCharacters(in: .whitespacesAndNewlines)
            guard !q.isEmpty, provider.missing == nil else { return }
            do {
                try await Task.sleep(for: .milliseconds(380))
                status = "Searching…"
                hits = try await LiveStore.shared.search(provider, query: q)
                status = hits.isEmpty ? "No matches" : ""
            } catch {
                if !Task.isCancelled { status = reason(error) }
            }
        }
    }
}
