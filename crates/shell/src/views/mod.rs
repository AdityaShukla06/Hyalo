//! What each piece of glass shows. Views only read the state; clicking returns an `Act`.
pub mod bar;
pub mod clips;
pub mod home;
pub mod lyrics;
pub mod menu;
pub mod pet;
pub mod phone;
pub mod preview;
pub mod quick;
pub mod resources;
pub mod settings;
pub mod start;
pub mod switcher;
pub mod tiles;
pub mod update;
pub mod welcome;
pub mod widget;
pub mod widgets;

use crate::state::*;
use crate::ui::{Ctx, Ui};
use smooth_compose::painter::Shared;

/// Parts of the state. A view is painted again only when one of its parts changed.
pub mod topic {
    pub const CLOCK: u32 = 1;
    pub const MEDIA: u32 = 1 << 1;
    pub const SOUND: u32 = 1 << 2;
    pub const NET: u32 = 1 << 3;
    pub const POWER: u32 = 1 << 4;
    pub const STATS: u32 = 1 << 5;
    pub const APPS: u32 = 1 << 6;
    pub const ICONS: u32 = 1 << 7;
    pub const NOTES: u32 = 1 << 8;
    pub const TRAY: u32 = 1 << 9;
    pub const WEATHER: u32 = 1 << 10;
    pub const AGENDA: u32 = 1 << 11;
    pub const LISTS: u32 = 1 << 12;
    pub const TIMER: u32 = 1 << 13;
    pub const SEARCH: u32 = 1 << 14;
    pub const LIMITS: u32 = 1 << 15;
    pub const GITHUB: u32 = 1 << 16;
    pub const SCREEN: u32 = 1 << 17;
    pub const WALL: u32 = 1 << 18;
    pub const EDIT: u32 = 1 << 19;
    pub const PRIVACY: u32 = 1 << 20;
    pub const PILL: u32 = 1 << 21;
    pub const VIEW: u32 = 1 << 22;
    pub const UPDATE: u32 = 1 << 23;
    pub const PLAYERS: u32 = 1 << 24;
    /// What the widgets fetched or found: rates, sites, pings, pictures, screens, time zones.
    pub const WIDGETS: u32 = 1 << 25;
    /// The keyboard language of the window in front.
    pub const LANG: u32 = 1 << 26;
    /// Live tiles and agents.
    pub const TILES: u32 = 1 << 27;
    /// What our own processes use, for the resource page.
    pub const USAGE: u32 = 1 << 28;
    /// A number of the island's stats reads differently now; `STATS` is every measurement, for the charts.
    pub const RINGS: u32 = 1 << 29;
    pub const ALL: u32 = u32::MAX;
}

/// What a surface is called, for those who cannot see it.
pub fn title(st: &State, w: &What) -> String {
    use smooth_core::i18n::tr;
    match w {
        What::Home => tr("Home").into(),
        What::Start => tr("Start").into(),
        What::Code => tr("Login code").into(),
        What::Clips => tr("Clipboard").into(),
        What::Shot => tr("Screenshot").into(),
        What::Update => tr("New version").into(),
        What::Quick(_) => tr("Quick settings").into(),
        What::Weather => tr("Weather").into(),
        What::Windows(id) => st.app_name(id),
        What::Carried(w) => st.wins.iter().find(|x| x.hwnd == *w).map_or(String::new(), |x| x.title.clone()),
        What::Settings(_) => tr("Settings").into(),
        What::Welcome(_) => smooth_core::APP.into(),
        What::Lyrics => tr("Lyrics").into(),
        What::Switcher => tr("Switch windows").into(),
        What::Menu(Menu::Uninstall(id)) => menu::question(st, id),
        What::Menu(_) => tr("Menu").into(),
        What::Tip(t) => t.clone(),
        What::Island(i) | What::Widget(i) => settings::island_name(*i).into(),
        What::Desk(id) => st.cfg.widgets.get(*id).map_or(String::new(), |c| tr(smooth_core::widgets::spec(c.kind).title).to_string()),
        What::Arrange => tr("Arrange widgets").into(),
        What::Phone => tr("Send to your phone").into(),
    }
}

/// The topics of a view, knowing the state: a widget on the desktop only cares for what its kind shows.
pub fn topics_for(st: &State, w: &What) -> u32 {
    use smooth_core::config::Island as I;
    use smooth_core::widgets::Kind as K;
    use topic::*;
    let id = match w {
        What::Desk(id) => id,
        What::Island(I::Pill) if st.alone() && !st.cfg.island.stats.is_empty() => return topics(w) | RINGS,
        What::Home if home::rings_shown(st) => return topics(w) | RINGS,
        _ => return topics(w),
    };
    let Some(c) = st.cfg.widgets.get(*id) else { return VIEW };
    VIEW | match c.kind {
        K::DayClock | K::Countdown | K::Progress | K::SunMoon => CLOCK,
        K::Clock | K::Analogue => CLOCK | WIDGETS,
        K::Today => CLOCK | AGENDA,
        K::Focus => TIMER,
        K::Weather => WEATHER | NET,
        K::Stats => STATS,
        K::Todo => LISTS | EDIT,
        K::Photo => WIDGETS,
        K::Text | K::Note | K::Calc => EDIT,
        K::Currency | K::Website | K::Ping | K::Air | K::Screens => WIDGETS | NET,
        K::PlayTime | K::ScreenTime => SCREEN | CLOCK | ICONS,
        K::Cover | K::Record => MEDIA | ICONS,
        K::Visualizer => MEDIA,
    }
}

pub fn topics(w: &What) -> u32 {
    use smooth_core::config::Island as I;
    use topic::*;
    match w {
        What::Island(I::Pill) => PILL | MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | SOUND | LISTS | TILES,
        What::Island(I::Status) => CLOCK | WEATHER,
        What::Island(I::Quick) => NET | SOUND | POWER | PRIVACY,
        What::Island(I::Bell) => NOTES,
        What::Island(I::Lang) => LANG,
        What::Island(I::Widgets) => MEDIA | LIMITS | GITHUB | WIDGETS | ICONS | CLOCK,
        What::Island(I::Tray) => TRAY | ICONS,
        What::Island(I::Song) => MEDIA | ICONS,
        What::Island(I::Timer) => TIMER,
        What::Island(I::Apps) | What::Widget(I::Apps) => APPS | ICONS,
        What::Island(I::Memory | I::Cpu | I::Disk | I::Network) => STATS,
        What::Widget(I::Memory | I::Cpu | I::Disk | I::Network) => STATS | ICONS,
        What::Island(I::Ai) | What::Widget(I::Ai) => LIMITS | CLOCK,
        What::Island(I::Github) | What::Widget(I::Github) => GITHUB,
        What::Island(I::ScreenTime) | What::Widget(I::ScreenTime) => SCREEN | ICONS | VIEW,
        What::Island(I::Wallpaper) | What::Widget(I::Wallpaper) => WALL | ICONS,
        What::Widget(_) => VIEW,
        What::Home => MEDIA | TIMER | NOTES | ICONS | AGENDA | CLOCK | LISTS | EDIT | VIEW | UPDATE | TILES,
        What::Start => SEARCH | ICONS | APPS | EDIT | VIEW,
        What::Code => PILL | VIEW,
        What::Clips => LISTS | ICONS | EDIT | VIEW | CLOCK,
        What::Shot => PILL | LISTS | ICONS | VIEW,
        What::Update => UPDATE | VIEW,
        What::Phone => VIEW | LISTS,
        What::Switcher => VIEW | ICONS | EDIT,
        What::Quick(_) => SOUND | NET | POWER | TRAY | ICONS | VIEW | EDIT | TIMER,
        What::Weather => WEATHER,
        What::Windows(_) => APPS | ICONS | PLAYERS | MEDIA,
        What::Carried(_) => APPS | ICONS,
        What::Menu(_) => VIEW,
        What::Tip(_) => 0,
        What::Settings(smooth_core::features::Page::Performance) => VIEW | EDIT | ICONS | UPDATE | USAGE | POWER,
        What::Settings(_) | What::Welcome(_) => VIEW | EDIT | ICONS | UPDATE,
        What::Lyrics => MEDIA | VIEW | ICONS,
        What::Desk(_) => VIEW,
        What::Arrange => VIEW,
    }
}

/// What a surface is, in two parts: the panel around the list, and the list in it. The month
/// in Home is in neither: opening it only makes the panel taller, painted in place.
pub struct Key {
    shell: String,
    content: String,
}

/// How much of a surface a change replaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// The same list: paint in place.
    InPlace,
    /// The same panel, another list in it: the chrome stays, only the list cross-fades.
    Content,
    /// Another panel: the whole page cross-fades.
    Page,
}

pub fn change(old: &Key, new: &Key) -> Change {
    if old.shell != new.shell {
        Change::Page
    } else if old.content != new.content {
        Change::Content
    } else {
        Change::InPlace
    }
}

pub fn key(st: &State, w: &What) -> Key {
    use smooth_core::config::Island as I;
    let (shell, content) = match w {
        What::Island(I::Pill) => (
            match st.pill() {
                Pill::Media => format!("m{}", st.track.as_ref().map_or("", |t| t.title.as_str())),
                Pill::Shot => format!("s{}", st.shot.map_or(0, |s| s.id)),
                // The same thing again changes in place; something else comes in its own page.
                Pill::Notice => st.notices.showing.as_ref().map_or(String::new(), |n| format!("n{:?}{}", n.kind, n.key)),
                Pill::Toast => st.toast().map_or(String::new(), |t| format!("t{}{}", t.note.id, t.note.title)),
                // Another tile, or the same one done or failed, comes in as a page of its own; progress is in place.
                Pill::Tiles => st.island_tiles().first().map_or(String::new(), |t| format!("l{}{:?}", t.id, t.state)),
                p => format!("{p:?}"),
            },
            String::new(),
        ),
        What::Island(i) => (format!("{i:?}"), String::new()),
        // On its own, each tab of the card is a page of its own; the lists in it still cross-fade.
        What::Home if st.alone() => (format!("home{:?}", home::card_tab(st)), format!("{:?}", st.tab)),
        What::Home => ("home".into(), format!("{:?}", st.tab)),
        What::Clips => ("clips".into(), format!("{:?}", st.sort)),
        // The results are chrome, not a list, and the panel changes size: a page change.
        What::Start => (format!("start{}", st.draft(Field::Search).is_empty()), String::new()),
        What::Update => (format!("update{:?}", std::mem::discriminant(&st.update.stage)), String::new()),
        What::Settings(p) => ("settings".into(), format!("{p:?}")),
        // A clock's new minute comes in as a new page: a short, quiet cross-fade.
        What::Desk(id) => match st.cfg.widgets.get(*id) {
            Some(c) if matches!(c.kind, smooth_core::widgets::Kind::DayClock) => (format!("desk{id}{}", smooth_core::date::minutes(st.now)), String::new()),
            _ => (format!("desk{id}"), String::new()),
        },
        w => (format!("{w:?}"), String::new()),
    };
    Key { shell, content }
}

/// Size in units of the interface, before scaling.
pub fn size(st: &State, sh: &Shared, ctx: Ctx, w: &What) -> (f32, f32) {
    match w {
        What::Island(i) => bar::size(st, sh, ctx, *i),
        What::Home => home::size(st, ctx),
        What::Start => start::size(st, ctx),
        What::Code => bar::CODE_SIZE,
        What::Clips => clips::size(ctx),
        What::Shot => clips::shot_size(st),
        What::Update => update::size(st, sh, ctx),
        What::Switcher => switcher::size(st, ctx),
        What::Quick(q) => quick::size(st, ctx, *q),
        What::Widget(_) | What::Weather | What::Windows(_) => widgets::size(st, ctx, w),
        What::Carried(_) => widgets::PREVIEW,
        What::Menu(m) => menu::size(st, sh, ctx, m),
        What::Tip(t) => (sh.measure(t, 12.5, 400, None).0.min(420.0).ceil() + 22.0 + if swatch(t).is_some() { 22.0 } else { 0.0 }, 30.0),
        What::Settings(_) => (settings::W.min(ctx.w - 24.0), settings::H.min(ctx.h - 90.0)),
        What::Welcome(_) => welcome::SIZE,
        What::Lyrics => (ctx.w, ctx.h),
        What::Desk(id) => st.cfg.widgets.get(*id).map_or((100.0, 100.0), |c| c.dims()),
        What::Arrange => ARRANGE,
        What::Phone => phone::size(st, sh, ctx),
    }
}
/// The bar of arrange mode.
pub const ARRANGE: (f32, f32) = (340.0, 52.0);

/// Whether one simply takes the place of the other, as colours under a moving pointer do.
pub fn flows(a: &What, b: &What) -> bool {
    matches!((a, b), (What::Tip(a), What::Tip(b)) if swatch(a).is_some() && swatch(b).is_some())
}
/// A tip that names a colour shows it too.
fn swatch(t: &str) -> Option<smooth_core::color::Color> {
    t.starts_with('#').then(|| smooth_core::color::Color::parse(t)).flatten()
}

/// Corner radius of the glass.
/// The corner radius of a view's glass, after the corner setting (square to fully round).
pub fn radius(st: &State, w: &What, h: f32) -> f32 {
    let r = match w {
        What::Island(_) => (h / 2.0).min(24.0),
        // It fills a window of its own.
        What::Settings(_) | What::Lyrics => 0.0,
        What::Menu(_) => 18.0,
        What::Carried(_) => 15.0,
        What::Tip(_) => 11.0,
        What::Widget(_) | What::Weather | What::Windows(_) => 24.0,
        What::Desk(_) => 22.0,
        What::Arrange => 26.0,
        _ => 28.0,
    };
    r * st.cfg.look.corners
}

pub fn draw(ui: &mut Ui, w: &What) {
    match w {
        What::Island(i) => bar::draw(ui, *i),
        What::Home => home::draw(ui),
        What::Start => start::draw(ui),
        What::Code => bar::code(ui),
        What::Clips => clips::draw(ui),
        What::Shot => clips::shot(ui),
        What::Update => update::draw(ui),
        What::Switcher => switcher::draw(ui),
        What::Quick(q) => quick::draw(ui, *q),
        What::Widget(_) | What::Weather | What::Windows(_) | What::Carried(_) => widgets::draw(ui, w),
        What::Menu(m) => menu::draw(ui, m),
        What::Tip(t) => {
            let mut a = ui.p.area();
            if let Some(c) = swatch(t) {
                a.cut_left(9.0);
                ui.p.fill(a.cut_left(16.0).center(16.0, 16.0), 5.0, c);
            }
            ui.center(t, a.inset(6.0, 0.0), 12.5, 400, ui.c.text)
        }
        What::Settings(p) => settings::draw(ui, *p),
        What::Welcome(n) => welcome::draw(ui, *n),
        What::Lyrics => lyrics::draw(ui),
        What::Desk(id) => {
            if let Some(c) = ui.st.cfg.widgets.get(*id).cloned() {
                let a = ui.p.area();
                widget::draw(ui, &c, a, widget::Host::Desk);
            }
        }
        What::Arrange => widget::arrange(ui),
        What::Phone => phone::draw(ui),
    }
}

/// The scrolled part, if `draw` declared one. The area is as wide as the window onto it.
pub fn body(ui: &mut Ui, w: &What) {
    match w {
        What::Home => home::body(ui),
        What::Start => start::body(ui),
        What::Clips => clips::body(ui),
        What::Quick(q) => quick::body(ui, *q),
        What::Settings(p) => settings::body(ui, *p),
        What::Update => update::body(ui),
        What::Lyrics => lyrics::body(ui),
        What::Widget(_) | What::Weather | What::Windows(_) => widgets::body(ui, w),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_the_list_changes_under_the_same_chrome() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, accent: None, text_scale: 1.0, contrast: false };
        let mut st = State::new(Default::default(), look);
        let home = key(&st, &What::Home);
        st.tab = Tab::Todo;
        let todo = key(&st, &What::Home);
        assert_eq!(change(&home, &todo), Change::Content);
        st.month = true;
        assert_eq!(change(&todo, &key(&st, &What::Home)), Change::InPlace);
        assert_eq!(change(&key(&st, &What::Settings(Page::General)), &key(&st, &What::Settings(Page::Look))), Change::Content);
        let clips = key(&st, &What::Clips);
        st.sort = smooth_core::stash::Sort::Pictures;
        assert_eq!(change(&clips, &key(&st, &What::Clips)), Change::Content);
        assert_eq!(change(&key(&st, &What::Quick(Quick::Main)), &key(&st, &What::Quick(Quick::Wifi))), Change::Page);
        assert_eq!(change(&key(&st, &What::Welcome(0)), &key(&st, &What::Welcome(1))), Change::Page);
        assert_eq!(change(&home, &key(&st, &What::Settings(Page::General))), Change::Page);
    }
    #[test]
    fn the_island_is_painted_again_when_its_stats_read_differently() {
        use smooth_core::config::{Config, Island, Stat};
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, accent: None, text_scale: 1.0, contrast: false };
        let pill = What::Island(Island::Pill);
        let mut c = Config::default();
        c.island.alone = true;
        c.island.stats = vec![Stat::Cpu];
        assert!(topics_for(&State::new(c.clone(), look), &pill) & topic::RINGS != 0);
        c.island.stats.clear();
        assert!(topics_for(&State::new(c, look), &pill) & topic::RINGS == 0, "nothing measured, nothing painted");
    }
}
