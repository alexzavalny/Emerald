use super::*;
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Deserialize)]
pub struct Standing {
    #[serde(default)]
    pub tournament: Option<Tournament>,
    #[serde(default)]
    pub player: Option<Participant>,
    results: Results,
}

#[derive(Deserialize)]
pub struct Tournament {
    pub name: String,
}

#[derive(Deserialize)]
pub struct Participant {
    pub title: Option<String>,
    pub federation: Option<String>,
    pub performance_rating: Option<u16>,
}

#[derive(Deserialize)]
struct Results {
    tournament_id: String,
    start_number: String,
    player: Summary,
    games: Vec<Game>,
}

#[derive(Deserialize)]
struct Summary {
    name: String,
    points: Option<f64>,
    rank: Option<u32>,
}

#[derive(Deserialize)]
pub struct Game {
    pub round: Option<u16>,
    pub color: Option<String>,
    pub opponent_name: String,
    pub opponent_rating: Option<u16>,
    pub result: Option<String>,
}

impl Standing {
    pub fn name(&self) -> String {
        display_name(&self.results.player.name)
    }
    pub fn games(&self) -> &[Game] {
        &self.results.games
    }
    pub fn rank(&self) -> Option<u32> {
        self.results.player.rank
    }
    /// Points out of the rounds that have a result, such as "5.5 / 9".
    pub fn score(&self) -> Option<String> {
        let played = self.games().iter().filter(|g| g.result.is_some()).count();
        Some(format!("{} / {played}", self.results.player.points?))
    }
}

#[derive(Deserialize)]
struct Found {
    data: Vec<FoundPlayer>,
}

#[derive(Deserialize)]
struct FoundPlayer {
    name: String,
    federation: Option<String>,
    #[serde(default)]
    appearances: Vec<Appearance>,
}

#[derive(Deserialize)]
struct Appearance {
    tournament_id: String,
    #[serde(default)]
    tournament_name: String,
    start_number: String,
    ends_on: Option<String>,
}

fn hit(id: String, name: &str, tournament: &str, details: &[Option<&str>]) -> Hit {
    Hit {
        id,
        title: [name, tournament]
            .into_iter()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · "),
        subtitle: details
            .iter()
            .flatten()
            .copied()
            .collect::<Vec<_>>()
            .join("  ·  "),
    }
}

fn result_id(query: &str) -> Option<String> {
    let id = if let Some((_, tail)) = query.split_once("chess-results.com/tnr") {
        let (tournament, params) = tail.split_once(".aspx?")?;
        let number = params.split(['&', '#']).find_map(|p| {
            let (key, value) = p.split_once('=')?;
            key.eq_ignore_ascii_case("snr").then_some(value)
        })?;
        format!("{tournament}/{number}")
    } else {
        query.to_owned()
    };
    Provider::ChessResults.valid(&id).then_some(id)
}

pub fn parse_standing(bytes: &[u8], id: &str) -> Result<Standing> {
    let s: Standing = serde_json::from_slice(bytes).map_err(|_| "Invalid tournament results.")?;
    if format!("{}/{}", s.results.tournament_id, s.results.start_number) != id {
        return Err("Invalid tournament results.");
    }
    Ok(s)
}

impl Service {
    fn chess(&self, path: &str, params: &[(&str, &str)]) -> Result<Vec<u8>> {
        if self.chess_api.is_empty() {
            return Err("Add your API address to chess-results.url. See the Emerald guide.");
        }
        let url = format!("{}/api/v1/{path}", self.chess_api);
        // The tunnel reports 404 when it is down, so its status codes cannot be trusted.
        self.get(&url, params, 2 * 1024 * 1024)
            .map_err(|_| "Tournament results are unavailable right now.")
    }
    /// The API splits one card over three responses. Keep them together as one cached document.
    pub(super) fn standing(&self, id: &str, force: bool) -> Result<Vec<u8>> {
        let (tournament, number) = id.split_once('/').ok_or("Invalid reference.")?;
        let params: &[_] = if force { &[("refresh", "true")] } else { &[] };
        let data = |path: &str| -> Result<Value> {
            let bytes = self.chess(path, params)?;
            let mut value: Value =
                serde_json::from_slice(&bytes).map_err(|_| "Invalid tournament results.")?;
            Ok(value["data"].take())
        };
        let player = format!("tournaments/{tournament}/players/{number}");
        let results = data(&format!("{player}/results"))?;
        // Only the results are essential. Names, titles and performance are extras.
        Ok(json!({
            "results": results,
            "player": data(&player).ok(),
            "tournament": data(&format!("tournaments/{tournament}")).ok(),
        })
        .to_string()
        .into_bytes())
    }
    pub(super) fn search_results(&self, q: &str) -> Result<Vec<Hit>> {
        if let Some(id) = result_id(q) {
            let bytes = self.standing(&id, false)?;
            let s = parse_standing(&bytes, &id)?;
            self.cache(Provider::ChessResults)
                .write(&file_name(&id, "json"), &bytes);
            let tournament = s.tournament.as_ref().map_or("", |t| &t.name);
            let details = [s.player.as_ref().and_then(|p| p.federation.as_deref())];
            return Ok(vec![hit(id, &s.name(), tournament, &details)]);
        }
        if q.contains("chess-results.com") || q.bytes().any(|b| b.is_ascii_digit()) {
            return Err("Paste a player’s link from Chess-Results, or search by name.");
        }
        if q.chars().count() < 3 {
            return Err("Type at least three letters.");
        }
        found(&self.chess("players", &[("q", q), ("limit", "20")])?)
    }
}

fn found(bytes: &[u8]) -> Result<Vec<Hit>> {
    let found: Found = serde_json::from_slice(bytes).map_err(|_| "Invalid player list.")?;
    let mut rows: Vec<_> = found
        .data
        .iter()
        .flat_map(|p| p.appearances.iter().map(move |a| (p, a)))
        .collect();
    rows.sort_by(|a, b| b.1.ends_on.cmp(&a.1.ends_on));
    Ok(rows
        .into_iter()
        .map(|(p, a)| {
            hit(
                format!("{}/{}", a.tournament_id, a.start_number),
                &display_name(&p.name),
                &a.tournament_name,
                &[a.ends_on.as_deref(), p.federation.as_deref()],
            )
        })
        .filter(|h| Provider::ChessResults.valid(&h.id))
        .take(100)
        .collect())
}

#[test]
fn result_links_scores_and_search() {
    for s in [
        "1234567/12",
        "https://chess-results.com/tnr1234567.aspx?lan=1&art=9&snr=12",
        "s3.chess-results.com/tnr1234567.aspx?SNR=12&art=9",
    ] {
        assert_eq!(result_id(s).as_deref(), Some("1234567/12"));
    }
    for s in [
        "1234567",
        "1234567/",
        "1234567/../1",
        "https://chess-results.com/tnr1234567.aspx?lan=1",
    ] {
        assert!(result_id(s).is_none());
    }
    // Title and tournament requests may fail without losing the results.
    let raw = r#"{"tournament":null,"player":null,"results":{"tournament_id":"1234567","start_number":"12",
        "player":{"name":"Doe, Jane","points":1.5,"rank":3},"games":[
        {"round":1,"color":"white","opponent_name":"A","opponent_rating":0,"result":"1"},
        {"round":2,"color":"black","opponent_name":"B","opponent_rating":1500,"result":"0.5"},
        {"round":3,"color":null,"opponent_name":"C","opponent_rating":null,"result":null}]}}"#;
    let s = parse_standing(raw.as_bytes(), "1234567/12").unwrap();
    assert_eq!(s.name(), "Jane Doe");
    assert_eq!(s.score().as_deref(), Some("1.5 / 2"));
    assert!(parse_standing(raw.as_bytes(), "1234567/13").is_err());
    let hits = found(
        br#"{"data":[{"name":"Doe, Jane","federation":"LAT","appearances":[
        {"tournament_id":"1","tournament_name":"Old","start_number":"2","ends_on":"2025-01-01"},
        {"tournament_id":"3","tournament_name":"New","start_number":"4","ends_on":"2026-01-01"},
        {"tournament_id":"../x","start_number":"4"}]},{"name":"No events","federation":null}]}"#,
    )
    .unwrap();
    assert_eq!(hits.len(), 2);
    assert_eq!((&*hits[0].id, &*hits[0].title), ("3/4", "Jane Doe · New"));
}
