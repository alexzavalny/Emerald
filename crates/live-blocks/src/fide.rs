use super::*;
use serde::Deserialize;

const API: &str = "https://lichess.org/api/fide/player";

#[derive(Deserialize)]
pub struct Player {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub federation: Option<String>,
    pub title: Option<String>,
    pub year: Option<u16>,
    pub standard: Option<u16>,
    pub rapid: Option<u16>,
    pub blitz: Option<u16>,
    pub photo: Option<Photo>,
}

#[derive(Deserialize)]
pub struct Photo {
    pub medium: String,
    pub credit: Option<String>,
}

impl Player {
    pub fn display_name(&self) -> String {
        display_name(&self.name)
    }

    fn hit(self) -> Hit {
        let mut details = vec![];
        if let Some(title) = &self.title {
            details.push(title.clone())
        }
        if let Some(fed) = &self.federation {
            details.push(fed.clone())
        }
        if let Some(year) = self.year.filter(|v| *v > 0) {
            details.push(year.to_string())
        }
        if let Some(rating) = self.standard.filter(|v| *v > 0) {
            details.push(format!("{rating} classical"))
        }
        details.push(format!("ID {}", self.id));
        Hit {
            id: self.id.to_string(),
            title: self.display_name(),
            subtitle: details.join("  ·  "),
        }
    }
}

fn player_id(query: &str) -> Option<&str> {
    let s = query
        .trim_start_matches("https://")
        .trim_start_matches("http://");
    let id = s
        .strip_prefix("ratings.fide.com/profile/")
        .or_else(|| s.strip_prefix("lichess.org/fide/"))
        .or_else(|| s.strip_prefix("ratings.fide.com/card.phtml?event="))
        .map_or(query, |tail| {
            tail.split(['/', '?', '#', '&']).next().unwrap_or_default()
        });
    Provider::Fide.valid(id).then_some(id)
}

pub fn parse_player(bytes: &[u8], id: &str) -> Result<Player> {
    let p: Player = serde_json::from_slice(bytes).map_err(|_| "Invalid player details.")?;
    if p.id.to_string() != id || p.name.trim().is_empty() {
        return Err("Invalid player details.");
    }
    Ok(p)
}

impl Service {
    // Lichess asks clients to make one request at a time and pause for a minute on 429.
    fn lichess(&self, url: &str, params: &[(&str, &str)]) -> Result<Vec<u8>> {
        let mut retry = self
            .lichess_retry
            .lock()
            .map_err(|_| "Lichess unavailable.")?;
        if retry.is_some_and(|time| time > std::time::Instant::now()) {
            return Err("Lichess is busy. Retry in a minute.");
        }
        let result = self.get(url, params, 512 * 1024);
        if matches!(result, Err(RATE_LIMIT)) {
            *retry = Some(std::time::Instant::now() + Duration::from_secs(60));
            return Err("Lichess is busy. Retry in a minute.");
        }
        result
    }
    pub(super) fn player(&self, id: &str) -> Result<Vec<u8>> {
        self.lichess(&format!("{API}/{id}"), &[])
    }
    pub(super) fn search_players(&self, q: &str) -> Result<Vec<Hit>> {
        if let Some(id) = player_id(q) {
            let bytes = self.player(id)?;
            let player = parse_player(&bytes, id)?;
            self.cache(Provider::Fide)
                .write(&format!("{id}.json"), &bytes);
            return Ok(vec![player.hit()]);
        }
        if q.contains("://")
            || q.starts_with("ratings.fide.com/")
            || q.bytes().all(|c| c.is_ascii_digit())
        {
            return Err("Enter a FIDE profile link or numeric ID.");
        }
        if q.chars().count() < 3 {
            return Err("Type at least three letters.");
        }
        let bytes = self.lichess(API, &[("q", q)])?;
        let players: Vec<Player> =
            serde_json::from_slice(&bytes).map_err(|_| "Invalid Lichess response.")?;
        Ok(players
            .into_iter()
            .filter(|p| Provider::Fide.valid(&p.id.to_string()) && !p.name.trim().is_empty())
            .map(Player::hit)
            .collect())
    }
}

#[test]
fn profile_links_and_partial_players() {
    for s in [
        "1503014",
        "https://ratings.fide.com/profile/1503014/",
        "https://lichess.org/fide/1503014/magnus-carlsen",
        "ratings.fide.com/card.phtml?event=1503014",
    ] {
        assert_eq!(player_id(s), Some("1503014"))
    }
    assert!(player_id("https://example.com/profile/1503014").is_none());
    let json = br#"{"id":8700761,"name":"Hampus, Sorensen","federation":"ZAM","year":null}"#;
    let p = parse_player(json, "8700761").unwrap();
    assert_eq!(p.display_name(), "Sorensen Hampus");
    assert!(p.standard.is_none());
    assert!(parse_player(json, "1503014").is_err());
}
