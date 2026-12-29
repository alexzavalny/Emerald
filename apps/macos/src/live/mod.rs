mod card;
mod picker;
mod player;
mod standing;

use super::*;
pub use card::Command;
use emerald_live_blocks::{Card, Hit, Service};
pub use emerald_live_blocks::{LiveBlockRef, Provider};
pub use picker::Picker;
use std::{io::Write, sync::Arc};

struct Entry {
    card: Option<Card>,
    artwork: Option<TextureHandle>,
    error: Option<&'static str>,
    expires: Instant,
    seen: Instant,
    loading: bool,
    force: bool,
}

enum Message {
    Data(String, Box<Card>, Duration),
    Artwork(String, TextureHandle),
    Done(String, Option<&'static str>),
    Results(String, emerald_live_blocks::Result<Vec<Hit>>),
}

pub struct Live {
    service: Arc<Service>,
    entries: HashMap<String, Entry>,
    searches: HashMap<String, (Instant, Vec<Hit>)>,
    searching: Option<String>,
    search_error: Option<(String, &'static str)>,
    tx: mpsc::Sender<Message>,
    rx: mpsc::Receiver<Message>,
    running: usize,
}

impl Live {
    pub fn new() -> Self {
        let key = if cfg!(test) {
            String::new()
        } else {
            fs::read_to_string(config().join("omdb.key")).unwrap_or_default()
        };
        Self::with_key(key)
    }
    fn with_key(key: String) -> Self {
        let (tx, rx) = mpsc::channel();
        let dir = dirs::cache_dir()
            .unwrap_or_else(config)
            .join("Emerald/LiveBlocks");
        Self {
            service: Arc::new(Service::new(dir, key, chess_api())),
            entries: Default::default(),
            searches: Default::default(),
            searching: None,
            search_error: None,
            tx,
            rx,
            running: 0,
        }
    }
    pub fn ready(&self, provider: Provider) -> bool {
        provider != Provider::Imdb || self.configured()
    }
    pub fn configured(&self) -> bool {
        self.service.configured()
    }
    pub fn set_key(&mut self, key: &str) -> std::io::Result<()> {
        if !cfg!(test) {
            save_key(&config(), key)?
        }
        *self = Self::with_key(key.into());
        Ok(())
    }
    pub fn poll(&mut self) {
        while let Ok(message) = self.rx.try_recv() {
            match message {
                Message::Data(id, card, ttl) => {
                    let entry = self.entries.get_mut(&id).unwrap();
                    entry.card = Some(*card);
                    entry.expires = Instant::now() + ttl;
                }
                Message::Artwork(id, artwork) => {
                    self.entries.get_mut(&id).unwrap().artwork = Some(artwork)
                }
                Message::Done(id, error) => {
                    self.running -= 1;
                    let entry = self.entries.get_mut(&id).unwrap();
                    entry.loading = false;
                    entry.error = error;
                    if error.is_some() {
                        entry.expires = Instant::now() + Duration::from_secs(300);
                    }
                }
                Message::Results(query, result) => {
                    self.searching = None;
                    match result {
                        Ok(hits) => {
                            if self.searches.len() >= 32 {
                                self.searches.clear()
                            }
                            self.searches.insert(query, (Instant::now(), hits));
                        }
                        Err(e) => self.search_error = Some((query, e)),
                    }
                }
            }
        }
    }

    /// Download details and artwork again. The old card stays until new data arrives.
    pub fn reload(&mut self, ctx: &Context, reference: LiveBlockRef) {
        if let Some(entry) = self.entries.get_mut(&reference.key()) {
            entry.force = true;
            ctx.request_repaint();
        }
    }

    fn request(&mut self, ctx: &Context, reference: LiveBlockRef) -> &Entry {
        let key = reference.key();
        let now = Instant::now();
        if self.entries.len() >= 64
            && !self.entries.contains_key(&key)
            && let Some(old) = self
                .entries
                .iter()
                .filter(|(_, e)| !e.loading)
                .min_by_key(|(_, e)| e.seen)
                .map(|(id, _)| id.clone())
        {
            self.entries.remove(&old);
        }
        let entry = self.entries.entry(key.clone()).or_insert_with(|| Entry {
            card: None,
            artwork: None,
            error: None,
            expires: now,
            seen: now,
            loading: false,
            force: false,
        });
        entry.seen = now;
        if !entry.loading && self.running < 3 && (entry.force || entry.expires <= now) {
            self.running += 1;
            entry.loading = true;
            entry.error = None;
            let force = std::mem::take(&mut entry.force);
            let service = self.service.clone();
            let tx = self.tx.clone();
            let ctx = ctx.clone();
            let id = reference.id.to_owned();
            let key = key.clone();
            let provider = reference.provider;
            std::thread::spawn(move || {
                let mut url = String::new();
                let result = service.resolve(provider, &id, force, |card, ttl| {
                    url = match &card {
                        Card::Movie(movie) => movie.poster.clone(),
                        Card::Player(player) => player
                            .photo
                            .as_ref()
                            .map(|p| p.medium.clone())
                            .unwrap_or_default(),
                        Card::Standing(_) => String::new(),
                    };
                    let _ = tx.send(Message::Data(key.clone(), Box::new(card), ttl));
                    ctx.request_repaint();
                });
                if let Some(bytes) = service.artwork(provider, &id, &url, force)
                    && let Some(texture) = artwork_texture(&ctx, &id, bytes)
                {
                    let _ = tx.send(Message::Artwork(key.clone(), texture));
                }
                let _ = tx.send(Message::Done(key, result.err()));
                ctx.request_repaint();
            });
        }
        entry
    }
}

// shortcut: the address is edited by hand, add a Settings field if it changes often.
fn chess_api() -> String {
    if cfg!(test) {
        return String::new();
    }
    let url = fs::read_to_string(config().join("chess-results.url")).unwrap_or_default();
    url.trim().trim_end_matches('/').to_owned()
}

fn save_key(dir: &std::path::Path, key: &str) -> std::io::Result<()> {
    let path = dir.join("omdb.key");
    if key.is_empty() {
        return match fs::remove_file(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            result => result,
        };
    }
    fs::create_dir_all(dir)?;
    // NamedTempFile creates a private (0600) file on macOS. Replace atomically.
    let mut file = tempfile::NamedTempFile::new_in(dir)?;
    file.write_all(key.as_bytes())?;
    file.persist(path)?;
    Ok(())
}

fn artwork_texture(ctx: &Context, id: &str, bytes: Vec<u8>) -> Option<TextureHandle> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(64 * 1024 * 1024);
    reader.limits(limits);
    let image = reader.decode().ok()?.thumbnail(240, 360).into_rgba8();
    let data = ColorImage::from_rgba_unmultiplied(
        [image.width() as usize, image.height() as usize],
        image.as_raw(),
    );
    Some(ctx.load_texture(id, data, TextureOptions::LINEAR))
}

#[test]
fn private_local_key() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("omdb.key");
    for key in ["sample", "replacement"] {
        save_key(dir.path(), key).unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), key);
        assert_eq!(fs::metadata(&path).unwrap().permissions().mode() & 0o077, 0);
    }
    save_key(dir.path(), "").unwrap();
    assert!(!path.exists());
}

#[cfg(test)]
impl Live {
    pub fn fixture(&mut self, dir: &std::path::Path) {
        self.service = Arc::new(Service::new(dir.into(), "fixture".into(), String::new()));
        fs::create_dir_all(dir.join("imdb")).unwrap();
        fs::write(dir.join("imdb/tt0133093.json"),br#"{"Title":"The Matrix","imdbID":"tt0133093","Year":"1999","Plot":"A computer hacker discovers the truth.","imdbRating":"8.7","Director":"Wachowskis","Actors":"Keanu Reeves"}"#).unwrap();
        self.searches.insert(
            "imdb:matrix".into(),
            (
                Instant::now(),
                vec![Hit {
                    id: "tt0133093".into(),
                    title: "The Matrix".into(),
                    subtitle: "1999 · movie".into(),
                }],
            ),
        );
    }
    pub fn player_fixture(&mut self, dir: &std::path::Path) {
        self.service = Arc::new(Service::new(dir.into(), String::new(), String::new()));
        fs::create_dir_all(dir.join("fide")).unwrap();
        fs::write(dir.join("fide/1503014.json"),br#"{"id":1503014,"name":"Carlsen, Magnus","federation":"NOR","title":"GM","year":1990,"standard":2800,"rapid":2801,"blitz":2802}"#).unwrap();
        self.searches.insert(
            "fide:Magnus".into(),
            (
                Instant::now(),
                vec![Hit {
                    id: "1503014".into(),
                    title: "Magnus Carlsen".into(),
                    subtitle: "GM · NOR".into(),
                }],
            ),
        );
    }
    pub fn standing_fixture(&mut self, dir: &std::path::Path) {
        self.service = Arc::new(Service::new(dir.into(), String::new(), String::new()));
        fs::create_dir_all(dir.join("chess-results")).unwrap();
        fs::write(dir.join("chess-results/1234567-12.json"), r#"{"tournament":{"name":"Riga Open"},"player":{"title":"WFM","federation":"LAT","performance_rating":2105},"results":{"tournament_id":"1234567","start_number":"12","player":{"name":"Doe, Jane","points":1.5,"rank":14},"games":[{"round":1,"color":"black","opponent_name":"Roe, Richard","opponent_rating":1984,"result":"1"},{"round":2,"color":"white","opponent_name":"Poe, Anna","opponent_rating":0,"result":"0.5"},{"round":3,"color":"black","opponent_name":"Low, Max","opponent_rating":2210,"result":null}]}}"#).unwrap();
        self.searches.insert(
            "chess-results:Jane".into(),
            (
                Instant::now(),
                vec![Hit {
                    id: "1234567/12".into(),
                    title: "Jane Doe · Riga Open".into(),
                    subtitle: "2026-12-29  ·  LAT".into(),
                }],
            ),
        );
    }
    pub fn loaded(&self) -> bool {
        self.entries.values().any(|e| e.card.is_some())
    }
}
