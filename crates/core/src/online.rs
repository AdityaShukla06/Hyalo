//! Every request Hyalo can make to the network, in one place: for the Privacy page, for `docs/PRIVACY.md`, and for a
//! test that finds an address in the code that is not listed here.
use crate::config::{BarWidget, Config, Island};
use crate::features::effective;

pub struct Call {
    /// Who is asked: the name of the server, or whose address it is.
    pub host: &'static str,
    pub what: &'static str,
    /// When, and what is sent.
    pub how: &'static str,
    /// The setting that ends it.
    pub setting: &'static str,
    pub on: fn(&Config) -> bool,
}

fn widget(c: &Config, k: crate::widgets::Kind) -> bool {
    let id = crate::widgets::SPECS.iter().find(|s| s.kind == k).map_or("", |s| s.id);
    // `items` holds every copy; `island` names those on the card.
    let seen = |w: &crate::widgets::Widget| c.widgets.island.contains(&w.id) || c.widgets.desktop && w.desk.is_some();
    effective(c, id) && c.widgets.items.iter().any(|w| w.kind == k && seen(w))
}

pub const CALLS: &[Call] = &[
    Call { host: "api.open-meteo.com", what: "Weather", how: "Every half hour while a town is chosen. Sends the position of the town.", setting: "weather.town", on: |c| c.weather.town.is_some() },
    Call { host: "geocoding-api.open-meteo.com", what: "Finding your town", how: "While you look for a town. Sends the name you type.", setting: "weather.town", on: |_| false },
    Call {
        host: "nominatim.openstreetmap.org",
        what: "The name of the place you are in",
        how: "At most every three hours while the weather follows this PC. Sends the position Windows gives.",
        setting: "weather.auto",
        on: |c| c.weather.auto,
    },
    Call {
        host: "air-quality-api.open-meteo.com",
        what: "Air quality",
        how: "Now and then while the widget is seen. Sends the position of the town.",
        setting: "widgets.air",
        on: |c| c.weather.town.is_some() && widget(c, crate::widgets::Kind::Air),
    },
    Call {
        host: "api.frankfurter.dev",
        what: "Currency rates",
        how: "Once a day while the widget is seen. Sends the currency codes.",
        setting: "widgets.currency",
        on: |c| widget(c, crate::widgets::Kind::Currency),
    },
    Call { host: "lrclib.net", what: "Lyrics", how: "Once for each new song. Sends its title, artist, album and length.", setting: "island.lyrics", on: |c| effective(c, "island.lyrics") },
    Call { host: "github.com", what: "GitHub contributions", how: "Once an hour while a user is named. Sends the user name.", setting: "feeds.github", on: |c| !c.feeds.github.is_empty() },
    Call {
        host: "api.github.com",
        what: "GitHub followers",
        how: "Once an hour while the widget is on the bar. Sends the user name.",
        setting: "bar.widgets",
        on: |c| !c.feeds.github.is_empty() && c.bar.widgets.contains(&BarWidget::Followers),
    },
    Call {
        host: "www.googleapis.com",
        what: "YouTube followers and views",
        how: "Once an hour while one of the widgets is on the bar. Sends the channel and your own key.",
        setting: "bar.youtube",
        on: |c| !c.bar.youtube.is_empty() && !c.bar.youtube_key.is_empty() && c.bar.widgets.iter().any(|w| matches!(w, BarWidget::Followers | BarWidget::Views)),
    },
    Call {
        host: "api.github.com",
        what: "New versions",
        how: "Every six hours. Sends nothing but the request. A new version is fetched from github.com only when you click.",
        setting: "general.updates",
        on: |c| crate::release::UPDATES && c.general.updates,
    },
    Call { host: "", what: "Your calendars", how: "Each address you added, every half hour. Sends only the address.", setting: "feeds.calendars", on: |c| !c.feeds.calendars.is_empty() },
    Call {
        host: "",
        what: "AI limits from your own addresses",
        how: "The https addresses you added, every five minutes at most. Sends only the address.",
        setting: "ai.sources",
        on: |c| c.ai.sources.iter().any(|s| s.starts_with("http")) && (c.bar.order.contains(&Island::Ai) || effective(c, "ai.warn")),
    },
    Call {
        host: "",
        what: "Website check",
        how: "The addresses you added, every five minutes while the widget is seen. A plain request with nothing else.",
        setting: "widgets.website",
        on: |c| widget(c, crate::widgets::Kind::Website),
    },
    Call { host: "", what: "Ping", how: "The address you chose, every two seconds while the widget is seen. 32 empty bytes.", setting: "widgets.ping", on: |c| widget(c, crate::widgets::Kind::Ping) },
    Call {
        host: "",
        what: "Send to phone",
        how: "Nothing is asked. While the code is shown, one phone on your own network can reach this PC.",
        setting: "panels.phone",
        on: |c| effective(c, "panels.phone"),
    },
];

/// What may be written into a log of requests: who was asked, never what for.
pub fn host(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |r| r.1);
    let rest = rest.split(['/', '?', '#']).next().unwrap_or_default();
    rest.rsplit('@').next().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::features;

    #[test]
    fn a_log_never_says_more_than_the_server() {
        assert_eq!(host("https://calendar.google.com/calendar/ical/private-abc/basic.ics?x=1"), "calendar.google.com");
        assert_eq!(host("https://user:secret@x.example:8443?token=1"), "x.example:8443");
        assert_eq!(host("x.example#a"), "x.example");
    }
    #[test]
    fn each_has_a_switch_that_is_marked() {
        for c in CALLS {
            assert!(features::find(c.setting).is_some(), "{}", c.setting);
        }
        // The other way round: what is marked "uses internet" is explained here.
        let through = ["bar.island.github", "bar.youtube_key", "widgets.weather"];
        for f in features::ALL.iter().filter(|f| f.online && !through.contains(&f.id)) {
            assert!(CALLS.iter().any(|c| c.setting == f.id), "{} goes online and is not in the list", f.id);
        }
    }
    #[test]
    fn a_fresh_start_asks_only_for_new_versions() {
        let c = Config::default();
        let on: Vec<_> = CALLS.iter().filter(|x| (x.on)(&c)).map(|x| x.what).collect();
        assert_eq!(on, ["New versions"]);
    }
    /// The files that fetch, with every address in them.
    #[test]
    fn no_address_in_the_code_is_missing() {
        let files = [
            include_str!("../../shell/src/jobs.rs"),
            include_str!("../../shell/src/gadgets.rs"),
            include_str!("../../shell/src/lyrics.rs"),
            include_str!("../../shell/src/update.rs"),
            include_str!("../../platform/src/web.rs"),
            include_str!("../../platform/src/gadgets.rs"),
        ];
        for text in files {
            for at in text.match_indices("\"https://").map(|m| m.0) {
                let url = text[at + 1..].split('"').next().unwrap();
                let h = host(url);
                assert!(h.is_empty() || h.contains('{') || CALLS.iter().any(|c| c.host == h), "{h} is asked and not in the list");
            }
        }
    }
}
