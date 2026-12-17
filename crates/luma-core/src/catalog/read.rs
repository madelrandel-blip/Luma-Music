//! Lectura de las respuestas del catálogo.

use crate::model::*;
use serde_json::Value;

/// Contenedores que la app muestra como una estantería.
const SHELVES: [&str; 6] = [
    "musicShelfRenderer",
    "musicPlaylistShelfRenderer",
    "musicCarouselShelfRenderer",
    "gridRenderer",
    // Las mismas, al continuar una página.
    "musicShelfContinuation",
    "musicPlaylistShelfContinuation",
];
const ROW: &str = "musicResponsiveListItemRenderer";
const TILE: &str = "musicTwoRowItemRenderer";

pub fn page(response: &Value) -> Page {
    let header = header(response);
    let mut shelves: Vec<Shelf> = Vec::new();
    visit(response, &mut |key, value| {
        if SHELVES.contains(&key) {
            shelves.push(shelf(value));
            return false;
        }
        if key == "appendContinuationItemsAction" {
            let items = items(&value["continuationItems"]);
            shelves.push(Shelf {
                items,
                ..Shelf::default()
            });
            return false;
        }
        // Los menús contienen enlaces que no forman parte de la página.
        key != "menu" && key != "header"
    });
    shelves.retain(|shelf| !shelf.items.is_empty());

    // En un álbum las filas no repiten carátula ni artista: salen de la cabecera.
    if let Some(header) = &header {
        for item in shelves.iter_mut().flat_map(|s| &mut s.items) {
            if let Item::Track(track) = item {
                if track.artists.is_empty() {
                    track.artists = header.artists.clone();
                }
                if track.artwork.is_none() {
                    track.artwork = header.artwork.clone();
                }
            }
        }
    }
    Page {
        header,
        shelves,
        more: continuation(response),
    }
}

pub fn search(response: &Value) -> SearchResults {
    let mut results = SearchResults::default();
    visit(response, &mut |key, value| match key {
        "musicCardShelfRenderer" => {
            results.top = top_result(value);
            let mut items = items(&value["contents"]);
            // Bajo la tarjeta de un artista, sus canciones no repiten su nombre.
            if let Some(Item::Card(card)) = &results.top
                && card.kind == CardKind::Artist
            {
                let artist = Link {
                    name: card.title.clone(),
                    id: Some(card.id.clone()),
                };
                for item in &mut items {
                    if let Item::Track(track) = item
                        && track.artists.is_empty()
                    {
                        track.artists.push(artist.clone());
                    }
                }
            }
            results.items.extend(items);
            false
        }
        "musicShelfRenderer" | "itemSectionRenderer" => {
            results.items.extend(items(&value["contents"]));
            false
        }
        "chipCloudChipRenderer" => {
            let token = value["navigationEndpoint"]["searchEndpoint"]["params"].as_str();
            let label = text(&value["text"]);
            if let Some(token) = token.filter(|_| !label.is_empty()) {
                results.filters.push(Filter {
                    label,
                    token: token.into(),
                });
            }
            false
        }
        _ => true,
    });
    results
}

pub fn suggestions(response: &Value) -> Suggestions {
    let mut found = Suggestions::default();
    visit(response, &mut |key, value| {
        if key == "searchSuggestionRenderer" {
            let query = value["navigationEndpoint"]["searchEndpoint"]["query"].as_str();
            found.queries.extend(query.map(str::to_owned));
            return false;
        }
        if key == ROW {
            found.items.extend(row(value));
            return false;
        }
        true
    });
    found
}

pub fn radio(response: &Value) -> Vec<Track> {
    let mut tracks = Vec::new();
    visit(response, &mut |key, value| {
        if key != "playlistPanelVideoRenderer" {
            return true;
        }
        if let Some(id) = value["videoId"].as_str() {
            let details: Vec<&Value> = runs(&value["longBylineText"]).collect();
            let seconds = parse_clock(&text(&value["lengthText"]));
            let (title, art) = (text(&value["title"]), artwork(&value["thumbnail"]));
            tracks.push(track(value, id.into(), title, &details, seconds, art));
        }
        false
    });
    tracks
}

fn shelf(value: &Value) -> Shelf {
    let title = [
        &value["title"],
        &value["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"],
        &value["header"]["gridHeaderRenderer"]["title"],
    ]
    .into_iter()
    .map(text)
    .find(|title| !title.is_empty())
    .unwrap_or_default();
    let list = if value["contents"].is_array() {
        &value["contents"]
    } else {
        &value["items"]
    };
    let link = runs(&value["title"])
        .find_map(|run| destination(&run["navigationEndpoint"]))
        .filter(|(kind, _)| *kind == CardKind::Playlist)
        .map(|(_, id)| id);
    Shelf {
        title,
        items: items(list),
        link,
    }
}

fn items(list: &Value) -> Vec<Item> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(|entry| {
            entry
                .get(ROW)
                .and_then(row)
                .or_else(|| entry.get(TILE).and_then(tile))
        })
        .collect()
}

/// Fila de lista: normalmente una canción, a veces un álbum o un artista.
fn row(value: &Value) -> Option<Item> {
    let columns: Vec<&Value> = value["flexColumns"]
        .as_array()?
        .iter()
        .map(|c| &c["musicResponsiveListItemFlexColumnRenderer"]["text"])
        .collect();
    let title = text(columns.first()?);
    if title.is_empty() {
        return None;
    }
    let artwork = artwork(&value["thumbnail"]);

    if let Some((kind, id)) = destination(&value["navigationEndpoint"]) {
        let subtitle = columns.get(1).map(|c| text(c)).unwrap_or_default();
        return Some(Item::Card(Card {
            kind,
            id,
            title,
            subtitle,
            artwork,
        }));
    }

    let id = value["playlistItemData"]["videoId"]
        .as_str()
        .or_else(|| runs(columns[0]).find_map(video_id))?
        .to_owned();
    let details: Vec<&Value> = columns[1..].iter().flat_map(|c| runs(c)).collect();
    let seconds = value["fixedColumns"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|c| runs(&c["musicResponsiveListItemFixedColumnRenderer"]["text"]))
        .chain(details.iter().copied())
        .find_map(|run| parse_clock(run["text"].as_str()?));
    Some(Item::Track(track(
        value, id, title, &details, seconds, artwork,
    )))
}

/// Ficha cuadrada: álbum, lista, artista o una canción suelta.
fn tile(value: &Value) -> Option<Item> {
    let title = text(&value["title"]);
    if title.is_empty() {
        return None;
    }
    let artwork = artwork(&value["thumbnailRenderer"]);
    if let Some((kind, id)) = destination(&value["navigationEndpoint"]) {
        let subtitle = text(&value["subtitle"]);
        return Some(Item::Card(Card {
            kind,
            id,
            title,
            subtitle,
            artwork,
        }));
    }
    let id = video_id(value)?.to_owned();
    let details: Vec<&Value> = runs(&value["subtitle"]).collect();
    Some(Item::Track(track(
        value, id, title, &details, None, artwork,
    )))
}

fn top_result(value: &Value) -> Option<Item> {
    let run = runs(&value["title"]).next()?;
    let title = text(&value["title"]);
    let artwork = artwork(&value["thumbnail"]);
    if let Some((kind, id)) = destination(&run["navigationEndpoint"]) {
        let subtitle = text(&value["subtitle"]);
        return Some(Item::Card(Card {
            kind,
            id,
            title,
            subtitle,
            artwork,
        }));
    }
    let id = video_id(run)?.to_owned();
    let details: Vec<&Value> = runs(&value["subtitle"]).collect();
    let seconds = details
        .iter()
        .find_map(|run| parse_clock(run["text"].as_str()?));
    Some(Item::Track(track(
        value, id, title, &details, seconds, artwork,
    )))
}

fn track(
    value: &Value,
    id: String,
    title: String,
    details: &[&Value],
    seconds: Option<u32>,
    artwork: Option<String>,
) -> Track {
    let mut kind = TrackKind::Song;
    let mut explicit = false;
    visit(value, &mut |key, part| {
        match (key, part.as_str()) {
            ("musicVideoType", Some("MUSIC_VIDEO_TYPE_OMV" | "MUSIC_VIDEO_TYPE_UGC")) => {
                kind = TrackKind::Video;
            }
            ("musicVideoType", Some("MUSIC_VIDEO_TYPE_PODCAST_EPISODE")) => {
                kind = TrackKind::Episode;
            }
            ("iconType", Some("MUSIC_EXPLICIT_BADGE")) => explicit = true,
            _ => {}
        }
        // El menú y, en la tarjeta destacada, la lista son de otras canciones.
        key != "menu" && key != "contents"
    });
    Track {
        id,
        title,
        artists: links(details.iter().copied(), CardKind::Artist),
        album: links(details.iter().copied(), CardKind::Album)
            .into_iter()
            .next(),
        seconds,
        artwork,
        kind,
        explicit,
    }
}

fn header(response: &Value) -> Option<Header> {
    const NAMES: [&str; 4] = [
        "musicResponsiveHeaderRenderer",
        "musicImmersiveHeaderRenderer",
        "musicVisualHeaderRenderer",
        "musicDetailHeaderRenderer",
    ];
    let mut found = None;
    visit(response, &mut |key, value| {
        if found.is_none() && NAMES.contains(&key) {
            found = Some(value);
        }
        found.is_none() && key != "menu"
    });
    let value = found?;
    let title = text(&value["title"]);
    if title.is_empty() {
        return None;
    }
    let credits = runs(&value["straplineTextOne"]).chain(runs(&value["subtitle"]));
    let subtitle = [
        "straplineTextOne",
        "subtitle",
        "secondSubtitle",
        "monthlyListenerCount",
    ]
    .iter()
    .map(|key| text(&value[*key]))
    .filter(|part| !part.is_empty())
    .collect::<Vec<_>>()
    .join(" • ");
    Some(Header {
        title,
        subtitle,
        artwork: artwork(&value["thumbnail"]),
        artists: links(credits, CardKind::Artist),
    })
}

/// Testigo de la continuación de la propia página. En una lista de
/// reproducción la de la sección trae sugerencias, no más canciones.
fn continuation(response: &Value) -> Option<String> {
    let mut token = None;
    visit(response, &mut |key, value| {
        let next = match key {
            "sectionListRenderer" | "sectionListContinuation"
                if value["contents"][0]
                    .get("musicPlaylistShelfRenderer")
                    .is_none() =>
            {
                &value["continuations"][0]["nextContinuationData"]["continuation"]
            }
            "continuationItemRenderer" => {
                &value["continuationEndpoint"]["continuationCommand"]["token"]
            }
            _ => &Value::Null,
        };
        if token.is_none() {
            token = next.as_str().map(str::to_owned);
        }
        token.is_none()
    });
    token
}

/// Enlaces de un tipo dentro de una línea de texto.
fn links<'a>(line: impl Iterator<Item = &'a Value>, wanted: CardKind) -> Vec<Link> {
    line.filter_map(|run| {
        let (kind, id) = destination(&run["navigationEndpoint"])?;
        let name = run["text"].as_str()?.to_owned();
        (kind == wanted).then_some(Link { name, id: Some(id) })
    })
    .collect()
}

/// Entidad a la que lleva un enlace de navegación.
fn destination(endpoint: &Value) -> Option<(CardKind, String)> {
    let browse = &endpoint["browseEndpoint"];
    let id = browse["browseId"].as_str()?;
    let page = &browse["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"];
    let kind = match page["pageType"].as_str()? {
        "MUSIC_PAGE_TYPE_ALBUM" => CardKind::Album,
        "MUSIC_PAGE_TYPE_PLAYLIST" => CardKind::Playlist,
        "MUSIC_PAGE_TYPE_ARTIST" | "MUSIC_PAGE_TYPE_USER_CHANNEL" => CardKind::Artist,
        _ => return None,
    };
    Some((kind, id.to_owned()))
}

fn video_id(value: &Value) -> Option<&str> {
    value["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str()
}

fn runs(text: &Value) -> impl Iterator<Item = &Value> {
    text["runs"].as_array().into_iter().flatten()
}

fn text(value: &Value) -> String {
    let joined: String = runs(value).filter_map(|run| run["text"].as_str()).collect();
    joined.trim().to_owned()
}

/// La imagen más grande disponible.
fn artwork(value: &Value) -> Option<String> {
    let mut best = None;
    visit(value, &mut |key, list| {
        if key == "thumbnails" && best.is_none() {
            best = list
                .as_array()
                .and_then(|all| all.iter().max_by_key(|t| t["width"].as_u64()))
                .and_then(|t| t["url"].as_str())
                .map(str::to_owned);
        }
        best.is_none()
    });
    best
}

/// Recorre el árbol en orden de aparición. `on_field` decide si se desciende.
fn visit<'a>(value: &'a Value, on_field: &mut impl FnMut(&str, &'a Value) -> bool) {
    match value {
        Value::Object(fields) => {
            for (key, child) in fields {
                if on_field(key, child) {
                    visit(child, on_field);
                }
            }
        }
        Value::Array(list) => list.iter().for_each(|child| visit(child, on_field)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn link(text: &str, id: &str, page: &str) -> Value {
        json!({ "text": text, "navigationEndpoint": { "browseEndpoint": {
            "browseId": id,
            "browseEndpointContextSupportedConfigs": {
                "browseEndpointContextMusicConfig": { "pageType": page }
            }
        }}})
    }

    fn column(runs: Value) -> Value {
        json!({ "musicResponsiveListItemFlexColumnRenderer": { "text": { "runs": runs } } })
    }

    fn song(title: &str, details: Value) -> Value {
        json!({ ROW: {
            "playlistItemData": { "videoId": "abc" },
            "flexColumns": [column(json!([{ "text": title }])), column(details)],
        }})
    }

    #[test]
    fn song_details_come_from_links_not_position() {
        let details = json!([
            link("Uno", "UC1", "MUSIC_PAGE_TYPE_ARTIST"),
            { "text": " y " },
            link("Dos", "UC2", "MUSIC_PAGE_TYPE_ARTIST"),
            { "text": " • " },
            link("Disco", "MPRE1", "MUSIC_PAGE_TYPE_ALBUM"),
            { "text": " • " },
            { "text": "2:43" },
        ]);
        let found =
            search(&json!({ "musicShelfRenderer": { "contents": [song("Tema", details)] } }));
        let Item::Track(track) = &found.items[0] else {
            panic!("no es una canción")
        };
        assert_eq!(track.artist_line(), "Uno, Dos");
        assert_eq!(track.album.as_ref().unwrap().name, "Disco");
        assert_eq!(track.seconds, Some(163));
    }

    #[test]
    fn suggestions_bring_queries_and_results() {
        let mut clip = song(
            "Tema",
            json!([link("Uno", "UC1", "MUSIC_PAGE_TYPE_ARTIST")]),
        );
        clip[ROW]["overlay"] = json!({ "musicVideoType": "MUSIC_VIDEO_TYPE_OMV" });
        clip[ROW]["badges"] = json!([{ "iconType": "MUSIC_EXPLICIT_BADGE" }]);
        let found = suggestions(&json!([
            { "searchSuggestionRenderer": { "navigationEndpoint": {
                "searchEndpoint": { "query": "tema uno" }
            }}},
            clip,
        ]));
        assert_eq!(found.queries, ["tema uno"]);
        let [Item::Track(track)] = &found.items[..] else {
            panic!("no es una canción")
        };
        assert_eq!((track.kind, track.explicit), (TrackKind::Video, true));
    }

    #[test]
    fn songs_under_an_artist_card_inherit_the_artist() {
        let found = search(&json!({ "musicCardShelfRenderer": {
            "title": { "runs": [link("Uno", "UC1", "MUSIC_PAGE_TYPE_ARTIST")] },
            "contents": [song("Tema", json!([{ "text": "3:58" }]))],
        }}));
        let Item::Track(track) = &found.items[0] else {
            panic!("no es una canción")
        };
        assert_eq!(track.artist_line(), "Uno");
    }

    #[test]
    fn album_tracks_inherit_the_header() {
        let found = page(&json!({
            "head": { "musicResponsiveHeaderRenderer": {
                "title": { "runs": [{ "text": "Disco" }] },
                "straplineTextOne": { "runs": [link("Uno", "UC1", "MUSIC_PAGE_TYPE_ARTIST")] },
                "thumbnail": { "thumbnails": [
                    { "url": "chica", "width": 60 }, { "url": "grande", "width": 544 }
                ]},
            }},
            "body": { "musicShelfRenderer": { "contents": [song("Tema", json!([]))] } },
        }));
        let Item::Track(track) = &found.shelves[0].items[0] else {
            panic!("no es una canción")
        };
        assert_eq!(track.artist_line(), "Uno");
        assert_eq!(track.artwork.as_deref(), Some("grande"));
    }

    #[test]
    fn playlist_suggestions_are_not_a_continuation() {
        let section = |shelf: &str| {
            json!({ "sectionListRenderer": {
                "contents": [{ shelf: {} }],
                "continuations": [{ "nextContinuationData": { "continuation": "t" } }],
            }})
        };
        assert_eq!(
            page(&section("musicCarouselShelfRenderer")).more.as_deref(),
            Some("t")
        );
        assert_eq!(page(&section("musicPlaylistShelfRenderer")).more, None);
    }

    #[test]
    fn unknown_responses_are_empty() {
        assert_eq!(page(&json!({ "error": [1, null] })), Page::default());
        assert_eq!(search(&Value::Null), SearchResults::default());
    }
}
