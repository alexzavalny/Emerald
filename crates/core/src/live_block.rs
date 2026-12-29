/// Only registered, validated schemes are live. Ordinary image targets stay local.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Provider {
    Imdb,
    Fide,
    ChessResults,
}

impl Provider {
    pub fn scheme(self) -> &'static str {
        match self {
            Self::Imdb => "imdb",
            Self::Fide => "fide",
            Self::ChessResults => "chess-results",
        }
    }
    pub fn valid(self, id: &str) -> bool {
        let number = |id: &str| {
            (1..=9).contains(&id.len())
                && !id.starts_with('0')
                && id.bytes().all(|b| b.is_ascii_digit())
        };
        match self {
            Self::Fide => number(id),
            // Tournament, then the player's starting number in it.
            Self::ChessResults => id
                .split_once('/')
                .is_some_and(|(tournament, player)| number(tournament) && number(player)),
            Self::Imdb => id.strip_prefix("tt").is_some_and(|n| {
                (7..=10).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit())
            }),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveBlockRef<'a> {
    pub provider: Provider,
    pub id: &'a str,
    pub label: &'a str,
}

impl<'a> LiveBlockRef<'a> {
    pub fn parse(line: &'a str) -> Option<Self> {
        let (label, target) = line
            .strip_prefix("![")?
            .strip_suffix(')')?
            .split_once("](")?;
        let (scheme, id) = target.split_once(':')?;
        let provider = match scheme {
            "imdb" => Provider::Imdb,
            "fide" => Provider::Fide,
            "chess-results" => Provider::ChessResults,
            _ => return None,
        };
        provider.valid(id).then_some(Self {
            provider,
            id,
            label,
        })
    }
    pub fn key(self) -> String {
        format!("{}:{}", self.provider.scheme(), self.id)
    }
    pub fn markdown(self) -> String {
        let label = self.label.replace(['\n', '\r'], " ").replace("](", "] (");
        format!("![{label}]({}:{})", self.provider.scheme(), self.id)
    }
}

#[test]
fn only_complete_references_are_live() {
    use crate::block::{Block, Kind};
    let player = "![Magnus Carlsen](fide:1503014)";
    assert_eq!(Block::parse(player).kind(), Kind::Live);
    assert_eq!(LiveBlockRef::parse(player).unwrap().markdown(), player);
    assert!(LiveBlockRef::parse("![x](fide:../123)").is_none());
    let result = "![Jane Doe · Riga Open](chess-results:1234567/12)";
    assert_eq!(LiveBlockRef::parse(result).unwrap().markdown(), result);
    for id in ["1234567", "1234567/", "1/2/3", "../1"] {
        assert!(LiveBlockRef::parse(&format!("![x](chess-results:{id})")).is_none());
    }
    let line = "![Матрица](imdb:tt0133093)";
    assert_eq!(LiveBlockRef::parse(line).unwrap().markdown(), line);
    assert_eq!(Block::parse(line).kind(), Kind::Live);
    for line in [
        "![cover](photo.jpg)",
        "![x](https://example.org)",
        "![x](imdb:../../secret)",
        "![x](imdb:tt123)",
    ] {
        assert_eq!(Block::parse(line).kind(), Kind::Image);
    }
    assert_eq!(Block::parse(&format!("see {line}")).kind(), Kind::Text);
}
