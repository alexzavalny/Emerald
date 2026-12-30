import SwiftUI

struct LiveCard: View {
    let ref: LiveReference
    let entry: LiveEntry
    var expanded = false

    var body: some View {
        VStack(alignment: .leading, spacing: 9) {
            HStack {
                Text(ref.provider.name).fontWeight(.bold).foregroundStyle(Color.accentColor)
                if ref.provider != .results {
                    Text(ref.provider == .imdb ? "via OMDb" : "via Lichess").foregroundStyle(.secondary)
                }
                Spacer()
                if let score = entry.details?.metrics.first, ref.provider == .imdb, !score.isEmpty {
                    Label(score, systemImage: "star.fill").fontWeight(.semibold)
                }
                Image(systemName: "arrow.up.right").foregroundStyle(.secondary)
            }.font(.caption)
            HStack(alignment: .top, spacing: 12) {
                if let image = entry.image {
                    let movie = ref.provider == .imdb
                    Image(uiImage: image).resizable().scaledToFill()
                        .frame(width: movie ? 78 : 58, height: movie ? 117 : 64)
                        .clipShape(RoundedRectangle(cornerRadius: 7))
                }
                VStack(alignment: .leading, spacing: 4) {
                    Text(entry.details?.title ?? (ref.label.isEmpty ? ref.identifier : ref.label))
                        .font(.headline).lineLimit(expanded ? nil : 2)
                    if let data = entry.details {
                        if !data.subtitle.isEmpty {
                            Text(data.subtitle).font(.subheadline).foregroundStyle(.secondary).lineLimit(expanded ? nil : 2)
                        }
                        if !data.summary.isEmpty {
                            Text(data.summary).font(.footnote).lineLimit(expanded ? nil : 3)
                        }
                        if !data.credit.isEmpty {
                            Text(data.credit).font(.caption).foregroundStyle(.secondary).lineLimit(expanded ? nil : 2)
                        }
                    }
                }
            }
            if let data = entry.details, ref.provider != .imdb {
                let labels = ref.provider == .fide ? ["Classical", "Rapid", "Blitz"] : ["Score", "Rank", "Performance"]
                HStack(spacing: 0) {
                    ForEach(labels.indices, id: \.self) { i in
                        VStack(spacing: 3) {
                            Text(labels[i]).font(.caption).foregroundStyle(.secondary)
                            Text(data.metrics[i].isEmpty ? "—" : data.metrics[i]).font(.headline)
                        }.lineLimit(1).minimumScaleFactor(0.7).frame(maxWidth: .infinity)
                    }
                }.monospacedDigit().padding(.vertical, 4)
                ForEach(data.games.indices.prefix(expanded ? data.games.count : 12), id: \.self) { i in
                    let game = data.games[i]
                    Divider()
                    HStack {
                        Text(game.round.map { String($0) } ?? "–").foregroundStyle(.secondary).frame(width: 20)
                        if let side = game.color {
                            Circle().fill(side == "white" ? Color.white : .black)
                                .overlay(Circle().stroke(.gray)).frame(width: 9, height: 9)
                        }
                        Text(game.opponent).lineLimit(expanded ? nil : 1)
                        Spacer()
                        if let rating = game.rating { Text(String(rating)).foregroundStyle(.secondary) }
                        Text(game.result == "0.5" ? "½" : game.result ?? "–").bold().frame(width: 22)
                    }.font(.footnote).monospacedDigit()
                }
                if !expanded && data.games.count > 12 { Text("All \(data.games.count) rounds…").font(.caption) }
            }
            if let error = entry.error {
                Text(error).font(.caption).foregroundStyle(.secondary)
            } else if entry.details == nil {
                Text("Loading…").font(.caption).foregroundStyle(.secondary)
            }
        }
        .padding(14).frame(maxWidth: .infinity, alignment: .leading)
        .background(Color(uiColor: .secondarySystemBackground), in: RoundedRectangle(cornerRadius: 14))
    }

    @MainActor func render(width: CGFloat, traits: UITraitCollection) -> UIImage? {
        let renderer = ImageRenderer(content: self.frame(width: width)
            .environment(\.colorScheme, traits.userInterfaceStyle == .dark ? .dark : .light)
            .environment(\.dynamicTypeSize, DynamicTypeSize(traits.preferredContentSizeCategory) ?? .large))
        renderer.scale = min(2, traits.displayScale)
        return renderer.uiImage
    }
}
