mod cache;
mod chess_results;
mod fide;
mod imdb;
pub use chess_results::Standing;
pub use fide::Player;
const RATE_LIMIT: &str = "Request limit reached.";

pub use emerald_core::live_block::{LiveBlockRef, Provider};
pub use imdb::Movie;
use reqwest::blocking::Client;
use std::{io::Read, path::PathBuf, time::Duration};

pub type Result<T> = std::result::Result<T, &'static str>;

#[derive(Clone)]
pub struct Hit {
    pub id: String,
    pub title: String,
    pub subtitle: String,
}

pub enum Card {
    Movie(Box<Movie>),
    Player(Player),
    Standing(Standing),
}

pub struct Service {
    dir: PathBuf,
    lichess_retry: std::sync::Mutex<Option<std::time::Instant>>,
    key: String,
    chess_api: String,
    client: std::sync::OnceLock<Result<Client>>,
}

/// Chess sites list players as "Last, First".
fn display_name(name: &str) -> String {
    match name.split_once(',') {
        Some((last, first)) => format!("{} {}", first.trim(), last.trim())
            .trim()
            .to_owned(),
        None => name.trim().to_owned(),
    }
}

/// IDs may hold a slash. `Cache::trim` turns the dash back to validate the name.
fn file_name(id: &str, ext: &str) -> String {
    format!("{}.{ext}", id.replace('/', "-"))
}

impl Service {
    pub fn new(dir: PathBuf, key: String, chess_api: String) -> Self {
        Self {
            dir,
            lichess_retry: Default::default(),
            key,
            chess_api,
            client: Default::default(),
        }
    }

    fn cache(&self, provider: Provider) -> cache::Cache {
        cache::Cache(self.dir.join(provider.scheme()), provider)
    }
    pub fn configured(&self) -> bool {
        !self.key.is_empty()
    }

    // Only call from background workers. Never expose reqwest errors (URLs contain keys).
    fn get(&self, url: &str, params: &[(&str, &str)], limit: u64) -> Result<Vec<u8>> {
        let client = self
            .client
            .get_or_init(|| {
                Client::builder()
                    .user_agent("Emerald/0.1 (macOS notes)")
                    .timeout(Duration::from_secs(12))
                    .redirect(reqwest::redirect::Policy::none())
                    .build()
                    .map_err(|_| "Couldn’t start a connection.")
            })
            .as_ref()
            .map_err(|e| *e)?;
        let response = client
            .get(url)
            .query(params)
            .send()
            .map_err(|_| "Offline or service unavailable.")?;
        match response.status().as_u16() {
            200 => (),
            401 | 403 if url.starts_with("https://www.omdbapi.com/") => {
                return Err("Check your OMDb key in Settings.");
            }
            404 => return Err("No matching record found."),
            429 => return Err(RATE_LIMIT),
            _ => return Err("Service unavailable."),
        }
        let mut bytes = Vec::new();
        response
            .take(limit + 1)
            .read_to_end(&mut bytes)
            .map_err(|_| "Incomplete response.")?;
        if bytes.len() as u64 > limit {
            return Err("Response too large.");
        }
        Ok(bytes)
    }

    pub fn search(&self, provider: Provider, query: &str) -> Result<Vec<Hit>> {
        match provider {
            Provider::Imdb => self.search_movies(query),
            Provider::Fide => self.search_players(query),
            Provider::ChessResults => self.search_results(query),
        }
    }

    /// Publish cached data before a potentially slow revalidation, including when offline.
    pub fn resolve(
        &self,
        provider: Provider,
        id: &str,
        force: bool,
        mut publish: impl FnMut(Card, Duration),
    ) -> Result<()> {
        if !provider.valid(id) {
            return Err("Invalid reference.");
        }
        let cache = self.cache(provider);
        let ttl = Duration::from_secs(match provider {
            Provider::Imdb => 7 * 86400,
            Provider::Fide => 86400,
            // Results change between rounds. The API keeps its own cache for finished events.
            Provider::ChessResults => 3600,
        });
        let parse = |bytes: &[u8]| match provider {
            Provider::Imdb => imdb::parse_movie(bytes, id).map(|m| Card::Movie(Box::new(m))),
            Provider::Fide => fide::parse_player(bytes, id).map(Card::Player),
            Provider::ChessResults => chess_results::parse_standing(bytes, id).map(Card::Standing),
        };
        let name = file_name(id, "json");
        if let Some((bytes, age)) = cache.read(&name)
            && let Ok(card) = parse(&bytes)
        {
            publish(card, ttl.saturating_sub(age));
            if !force && age < ttl {
                return Ok(());
            }
        }
        let bytes = match provider {
            Provider::Imdb => self.omdb("i", id)?,
            Provider::Fide => self.player(id)?,
            Provider::ChessResults => self.standing(id, force)?,
        };
        let card = parse(&bytes)?;
        cache.write(&name, &bytes);
        publish(card, ttl);
        Ok(())
    }

    /// `force` skips a fresh cached picture, but still falls back to it if the download fails.
    pub fn artwork(&self, provider: Provider, id: &str, url: &str, force: bool) -> Option<Vec<u8>> {
        let (prefix, ext) = match provider {
            Provider::Imdb => ("https://m.media-amazon.com/images/", "jpg"),
            Provider::Fide => ("https://image.lichess.org/display?", "webp"),
            Provider::ChessResults => return None,
        };
        if !provider.valid(id) || !url.starts_with(prefix) {
            return None;
        }
        let cache = self.cache(provider);
        let name = format!("{id}.{ext}");
        let cached = cache.read(&name);
        if !force
            && cached
                .as_ref()
                .is_some_and(|(_, age)| age.as_secs() < 30 * 86400)
        {
            return cached.map(|c| c.0);
        }
        if (provider == Provider::Fide || self.configured())
            && let Ok(bytes) = self.get(url, &[], 4 * 1024 * 1024)
            && (bytes.starts_with(&[0xff, 0xd8])
                || bytes.get(8..12) == Some(b"WEBP")
                || bytes.starts_with(b"\x89PNG"))
        {
            cache.write(&name, &bytes);
            return Some(bytes);
        }
        cached.map(|c| c.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cached_card_survives_failed_refresh() {
        let dir = tempfile::tempdir().unwrap();
        let s = Service::new(dir.path().into(), String::new(), String::new());
        s.cache(Provider::Imdb).write(
            "tt0133093.json",
            br#"{"Title":"The Matrix","imdbID":"tt0133093","Year":"1999","Actors":"N/A"}"#,
        );
        for force in [false, true] {
            let mut seen = false;
            let result = s.resolve(Provider::Imdb, "tt0133093", force, |card, _| {
                let Card::Movie(movie) = card else { panic!() };
                assert_eq!(movie.title, "The Matrix");
                assert!(movie.actors.is_empty());
                seen = true;
            });
            assert!(seen);
            assert_eq!(result.is_err(), force);
        }
        s.cache(Provider::Imdb).write("tt0133093.jpg", b"poster");
        let url = "https://m.media-amazon.com/images/poster.jpg";
        for force in [false, true] {
            let poster = s.artwork(Provider::Imdb, "tt0133093", url, force);
            assert_eq!(poster.as_deref(), Some(&b"poster"[..]));
        }
        assert!(
            s.resolve(Provider::Imdb, "../secret", false, |_, _| panic!())
                .is_err()
        );
    }
}
