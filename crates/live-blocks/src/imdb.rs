use super::*;
use serde::Deserialize;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
pub struct Movie {
    #[serde(rename = "imdbID")]
    id: String,
    pub title: String,
    pub year: String,
    pub runtime: String,
    pub genre: String,
    pub director: String,
    pub actors: String,
    pub plot: String,
    pub poster: String,
    #[serde(rename = "imdbRating")]
    pub rating: String,
    #[serde(rename = "Type")]
    category: String,
}

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct Response {
    search: Vec<Movie>,
    error: String,
}

fn decode(bytes: &[u8]) -> Result<Response> {
    let response: Response = serde_json::from_slice(bytes).map_err(|_| "Invalid OMDb response.")?;
    match response.error.as_str() {
        "" => Ok(response),
        "Invalid API key!" => Err("Check your OMDb key in Settings."),
        "Request limit reached!" => Err("OMDb request limit reached."),
        "Too many results." => Err("Try a more specific title."),
        _ => Err("No matching title found."),
    }
}

pub fn parse_movie(bytes: &[u8], id: &str) -> Result<Movie> {
    decode(bytes)?;
    let mut m: Movie = serde_json::from_slice(bytes).map_err(|_| "Invalid movie details.")?;
    if m.id != id || m.title.trim().is_empty() {
        return Err("Invalid movie details.");
    }
    for value in [
        &mut m.year,
        &mut m.runtime,
        &mut m.genre,
        &mut m.director,
        &mut m.actors,
        &mut m.plot,
        &mut m.poster,
        &mut m.rating,
    ] {
        if value == "N/A" {
            value.clear()
        }
    }
    Ok(m)
}

fn title_id(query: &str) -> Option<&str> {
    let id = if let Some((host, path)) = query.trim_start_matches("https://").split_once("/title/")
    {
        if !matches!(host, "www.imdb.com" | "imdb.com" | "m.imdb.com") {
            return None;
        }
        path.split(['/', '?', '#']).next()?
    } else {
        query
    };
    Provider::Imdb.valid(id).then_some(id)
}

impl Service {
    pub(super) fn omdb(&self, param: &str, value: &str) -> Result<Vec<u8>> {
        if !self.configured() {
            return Err("Add your OMDb key in Settings.");
        }
        self.get(
            "https://www.omdbapi.com/",
            &[("apikey", &self.key), (param, value)],
            512 * 1024,
        )
    }
    pub(super) fn search_movies(&self, query: &str) -> Result<Vec<Hit>> {
        let movies = if let Some(id) = title_id(query) {
            let bytes = self.omdb("i", id)?;
            let m = parse_movie(&bytes, id)?;
            self.cache(Provider::Imdb)
                .write(&format!("{id}.json"), &bytes);
            vec![m]
        } else {
            decode(&self.omdb("s", query)?)?.search
        };
        Ok(movies
            .into_iter()
            .filter(|m| Provider::Imdb.valid(&m.id) && !m.title.trim().is_empty())
            .map(|m| Hit {
                id: m.id,
                title: m.title,
                subtitle: format!("{}  ·  {}", m.year, m.category),
            })
            .collect())
    }
}

#[test]
fn accepts_imdb_links_and_ids() {
    for input in [
        "tt0133093",
        "https://www.imdb.com/title/tt0133093/?ref_=abc",
        "imdb.com/title/tt0133093",
    ] {
        assert_eq!(title_id(input), Some("tt0133093"));
    }
    assert_eq!(title_id("https://other.com/title/tt0133093"), None);
    assert!(
        parse_movie(
            br#"{"Response":"False","Error":"Invalid API key!"}"#,
            "tt0133093"
        )
        .is_err()
    );
}
