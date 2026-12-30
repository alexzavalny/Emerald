use super::{Result, VaultError};
use emerald_live_blocks::{Card, LiveBlockRef, Provider, Service};

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LiveReference {
    pub scheme: String,
    pub identifier: String,
    pub label: String,
    pub url: String,
}

impl From<LiveBlockRef<'_>> for LiveReference {
    fn from(r: LiveBlockRef) -> Self {
        let id = r.id;
        let url = match r.provider {
            Provider::Imdb => format!("https://www.imdb.com/title/{id}/"),
            Provider::Fide => format!("https://ratings.fide.com/profile/{id}"),
            Provider::ChessResults => {
                let (t, n) = id.split_once('/').unwrap();
                format!("https://chess-results.com/tnr{t}.aspx?lan=1&art=9&snr={n}")
            }
        };
        Self {
            scheme: r.provider.scheme().into(),
            identifier: id.into(),
            label: r.label.into(),
            url,
        }
    }
}

#[derive(uniffi::Record)]
pub struct LiveHit {
    title: String,
    subtitle: String,
    markdown: String,
}

#[derive(uniffi::Record)]
pub struct LiveRound {
    round: Option<u16>,
    color: Option<String>,
    opponent: String,
    rating: Option<u16>,
    result: Option<String>,
}

#[derive(Default, uniffi::Record)]
pub struct LiveDetails {
    title: String,
    subtitle: String,
    summary: String,
    credit: String,
    metrics: Vec<String>,
    games: Vec<LiveRound>,
    artwork: String,
}

fn join(parts: &[&str]) -> String {
    parts
        .iter()
        .copied()
        .filter(|v| !v.is_empty())
        .collect::<Vec<_>>()
        .join(" · ")
}

fn number(n: Option<u16>) -> String {
    n.filter(|n| *n > 0)
        .map(|v| v.to_string())
        .unwrap_or_default()
}

impl From<Card> for LiveDetails {
    fn from(card: Card) -> Self {
        match card {
            Card::Movie(m) => Self {
                title: m.title,
                subtitle: join(&[&m.year, &m.runtime, &m.genre]),
                summary: m.plot,
                credit: join(&[&m.director, &m.actors]),
                metrics: vec![m.rating],
                artwork: m.poster,
                ..Default::default()
            },
            Card::Player(p) => Self {
                title: p.display_name(),
                subtitle: join(&[
                    p.title.as_deref().unwrap_or_default(),
                    p.federation.as_deref().unwrap_or_default(),
                    &number(p.year),
                    &format!("ID {}", p.id),
                ]),
                metrics: vec![number(p.standard), number(p.rapid), number(p.blitz)],
                credit: p
                    .photo
                    .as_ref()
                    .and_then(|v| v.credit.clone())
                    .unwrap_or_default(),
                artwork: p.photo.map(|v| v.medium).unwrap_or_default(),
                ..Default::default()
            },
            Card::Standing(s) => {
                let p = s.player.as_ref();
                Self {
                    title: s.name(),
                    subtitle: s
                        .tournament
                        .as_ref()
                        .map(|t| t.name.clone())
                        .unwrap_or_default(),
                    summary: join(&[
                        p.and_then(|p| p.title.as_deref()).unwrap_or_default(),
                        p.and_then(|p| p.federation.as_deref()).unwrap_or_default(),
                    ]),
                    metrics: vec![
                        s.score().unwrap_or_default(),
                        s.rank().map(|v| v.to_string()).unwrap_or_default(),
                        number(p.and_then(|p| p.performance_rating)),
                    ],
                    games: s
                        .games()
                        .iter()
                        .map(|g| LiveRound {
                            round: g.round,
                            color: g.color.clone(),
                            opponent: g.opponent_name.clone(),
                            rating: g.opponent_rating.filter(|v| *v > 0),
                            result: g.result.clone(),
                        })
                        .collect(),
                    ..Default::default()
                }
            }
        }
    }
}

#[uniffi::export(callback_interface)]
pub trait LiveListener: Send + Sync {
    fn publish(&self, details: LiveDetails, ttl: u64);
}

#[derive(uniffi::Object)]
pub struct LiveService(Service);

fn provider(scheme: &str) -> Result<Provider> {
    [Provider::Imdb, Provider::Fide, Provider::ChessResults]
        .into_iter()
        .find(|p| p.scheme() == scheme)
        .ok_or_else(|| VaultError::Failed("Unknown provider.".into()))
}

#[uniffi::export]
impl LiveService {
    #[uniffi::constructor]
    pub fn new(directory: String, key: String, server: String) -> Self {
        Self(Service::new(
            directory.into(),
            key.trim().into(),
            server.trim().trim_end_matches('/').into(),
        ))
    }

    pub fn search(&self, scheme: String, query: String) -> Result<Vec<LiveHit>> {
        let provider = provider(&scheme)?;
        let hits = self
            .0
            .search(provider, query.trim())
            .map_err(|e| VaultError::Failed(e.into()))?;
        Ok(hits
            .into_iter()
            .filter(|h| provider.valid(&h.id))
            .map(|h| LiveHit {
                markdown: LiveBlockRef {
                    provider,
                    id: &h.id,
                    label: &h.title,
                }
                .markdown(),
                title: h.title,
                subtitle: h.subtitle,
            })
            .collect())
    }

    pub fn resolve(
        &self,
        reference: LiveReference,
        force: bool,
        listener: Box<dyn LiveListener>,
    ) -> Result<Option<Vec<u8>>> {
        let provider = provider(&reference.scheme)?;
        let id = &reference.identifier;
        let mut artwork = String::new();
        let result = self.0.resolve(provider, id, force, |card, ttl| {
            let details = LiveDetails::from(card);
            artwork.clone_from(&details.artwork);
            listener.publish(details, ttl.as_secs().max(1));
        });
        result.map_err(|e| VaultError::Failed(e.into()))?;
        Ok(self.0.artwork(provider, id, &artwork, force))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BlockKind, style_note};
    use std::sync::mpsc;

    struct Listener(mpsc::Sender<LiveDetails>);
    impl LiveListener for Listener {
        fn publish(&self, details: LiveDetails, ttl: u64) {
            assert!(ttl > 0);
            self.0.send(details).unwrap();
        }
    }

    #[test]
    fn formatted_cards_use_shared_cache_and_preserve_markdown() {
        let dir = tempfile::tempdir().unwrap();
        let service = LiveService::new(
            dir.path().display().to_string(),
            String::new(),
            String::new(),
        );
        for (scheme, id, json, expected) in [
            (
                "imdb",
                "tt0133093",
                r#"{"Title":"The Matrix","imdbID":"tt0133093","imdbRating":"8.7"}"#,
                "8.7",
            ),
            (
                "fide",
                "1503014",
                r#"{"id":1503014,"name":"Carlsen, Magnus","standard":2800}"#,
                "2800",
            ),
            (
                "chess-results",
                "123/4",
                r#"{"results":{"tournament_id":"123","start_number":"4","player":{"name":"Jane","points":0.5},"games":[{"opponent_name":"Tom","result":"0.5"}]}}"#,
                "0.5 / 1",
            ),
        ] {
            let folder = dir.path().join(scheme);
            std::fs::create_dir(&folder).unwrap();
            std::fs::write(folder.join(format!("{}.json", id.replace('/', "-"))), json).unwrap();
            let markdown = format!("![Шахматы ♟️]({scheme}:{id})");
            let block = style_note(markdown.clone()).remove(0);
            assert_eq!(block.length as usize, markdown.encode_utf16().count());
            assert_eq!(block.hidden[0].length, block.length + 1);
            let BlockKind::Live { reference } = block.kind else {
                panic!()
            };
            assert_eq!(reference.label, "Шахматы ♟️");
            assert!(reference.url.starts_with("https://"));
            let (tx, rx) = mpsc::channel();
            service
                .resolve(reference, false, Box::new(Listener(tx)))
                .unwrap();
            let data = rx.try_recv().unwrap();
            assert_eq!(data.metrics[0], expected);
            if scheme == "fide" {
                assert_eq!(data.title, "Magnus Carlsen");
            }
            if scheme == "chess-results" {
                assert_eq!(data.games[0].opponent, "Tom");
            }
        }
        assert!(matches!(
            style_note("![x](fide:../42)".into())[0].kind,
            BlockKind::Image { .. }
        ));
    }
}
