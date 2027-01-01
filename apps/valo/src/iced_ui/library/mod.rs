//! The library: the home page, the Movies and TV shows grids, search, a
//! director's or creator's titles, the movie and series pages, Streaming,
//! profiles, admin and the arrivals popup. Ported from `crate::ui::browse`,
//! in every app style (`layouts` and `styled` hold the other styles' pieces).
mod admin;
pub mod art;
mod cards;
mod details;
mod discover;
mod layouts;
mod marks;
mod profile;
mod styled;

use std::hash::RandomState;
use std::sync::Arc;
use std::time::{Duration, Instant};

use anyhow::Result;
use iced::alignment::{Horizontal, Vertical};
use iced::widget::{
    button, column, container, pick_list, responsive, row, scrollable, space, stack, text,
    text_input,
};
use iced::{Background, Border, Color, Element, Length, Padding, Size};

use super::icon::{self, Icon};
use super::images::Images;
use super::spaced::mono;
use super::style::{self, black, c, BOLD, MONO};
use super::widgets;
use super::{Job, Out};
use crate::api::{self, Client, Item, Kind, Me, Missing, Mode, ServerLayout, Unauthorized};
use crate::config::{Config, Entry, Hidden, Progress, Watchlist};
use crate::iced_ui::motion::{self, How, Leaving};
use crate::sync::ListSync;
use crate::ui::browse::{featured, maker, makers, next_up, play_items, shorten, shuffled, sort_by};
use crate::ui::theme;
use crate::ui::Action;
use crate::util::{fmt_runtime, Waker};
use art::{Placed, CLICKED};
use cards::{Card, SIDE};

/// The page's scrollable, put back at the top when another page opens.
const PAGE: &str = "library-page";
/// The search field, for Ctrl+F.
pub const SEARCH: &str = "library-search";
const HERO_ROTATE: Duration = Duration::from_secs(9);
/// The home page's own rows in their usual order (their layout keys).
const HOME_ROWS: [&str; 7] = [
    "continue", "mylist", "recent", "others", "top", "movies", "series",
];

#[derive(Clone, Debug, PartialEq)]
pub enum View {
    Home,
    Movies,
    Series,
    Details(String),
    /// series id, episode id
    Episode(String, String),
    /// A director's or creator's titles, by name.
    Person(String),
    /// The signed-in user's watching stats and devices.
    Profile,
    /// What's on Netflix, HBO Max, …: the addons' catalogs, one at a time.
    Streaming,
    /// Server management, for admins.
    Admin,
    /// What other users watched lately; only the home row's See all opens it.
    Viewed,
}

/// The page just left, still there while the next one slides in or grows over it.
struct Left {
    view: View,
    search: String,
    /// How far down it was.
    y: f32,
    how: How,
    at: Instant,
}

impl View {
    /// Where `to` comes in from when both are in the menu: 1 from the right,
    /// -1 from the left.
    fn beside(&self, to: &View) -> Option<f32> {
        let menu = [View::Home, View::Movies, View::Series, View::Streaming];
        let at = |v: &View| menu.iter().position(|m| m == v);
        let (from, to) = (at(self)?, at(to)?);
        (from != to).then_some(if to > from { 1.0 } else { -1.0 })
    }

    /// Pages opened from another page: Back returns to it.
    fn nested(&self) -> bool {
        matches!(
            self,
            View::Details(_)
                | View::Episode(..)
                | View::Person(_)
                | View::Profile
                | View::Viewed
                | View::Admin
        )
    }
}

/// The series page's sections.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Tab {
    Episodes,
    Related,
    Details,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Filter {
    All,
    InProgress,
    Unwatched,
    Watched,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Sort {
    Title,
    Year,
    Added,
    Director,
}

/// A sort in the picker, with its label ("Director" or "Creator").
#[derive(Clone, Copy, Debug)]
pub struct SortOpt(Sort, &'static str);

impl PartialEq for SortOpt {
    fn eq(&self, o: &Self) -> bool {
        self.0 == o.0
    }
}

impl std::fmt::Display for SortOpt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.1)
    }
}

/// A season in the picker: its index and label.
#[derive(Clone, Debug)]
pub struct SeasonOpt(usize, String);

impl PartialEq for SeasonOpt {
    fn eq(&self, o: &Self) -> bool {
        self.0 == o.0
    }
}

impl std::fmt::Display for SeasonOpt {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.1)
    }
}

const ALL_GENRES: &str = "All genres";

#[derive(Clone, Debug)]
pub enum Msg {
    Nav(View),
    Back,
    Open(String),
    /// item id, episode id (series), start from the beginning
    Play(String, Option<String>, bool),
    /// Take an item off Continue watching.
    Hide(String),
    /// Add an item to My list, or take it off.
    Bookmark(String),
    /// The pointer came over this card (its row and id), or left it.
    Hover(String, bool),
    /// Scroll a row (by its scrollable id) sideways by this much.
    Page(String, f32),
    /// The page was scrolled to this offset.
    PageAt(f32),
    /// A row was scrolled to this offset.
    Scrolled(String, f32),
    /// The pointer came over this row (its key), or left it.
    RowOver(String, bool),
    /// Open a card's "⋮" menu (by its key), or close it.
    CardMenu(Option<String>),
    Search(String),
    Sort(SortOpt),
    Desc,
    Genre(String),
    Filter(Filter),
    Season(SeasonOpt),
    Tab(Tab),
    /// Step the featured banner.
    Hero(isize),
    /// A filter chip on the video-style home grid.
    Chip(usize),
    /// A genre tile: that genre's movies (true) or series.
    GenreTile(String, bool),
    Retry,
    ChangeServer,
    Settings,
    /// Sign a device out (by session id), or all the others.
    EndSession(Option<String>),
    Password(profile::PwMsg),
    CloseArrivals,
    OpenUrl(String),
    /// The Streaming page's catalog, and movies, series or both.
    Source(String),
    SourceKind(Option<Kind>),
    /// Which of a person's titles to show.
    Films(crate::ui::browse::discover::FilmFilter),
    /// The season shown on an addon series' page: (its id, season index).
    RemoteSeason(String, usize),
    /// Ask the server for this addon title.
    Request(String),
    Admin(admin::Msg),
    /// Open or close the profile menu.
    Menu(bool),
    /// The pointer moved near the open profile menu: it stays open.
    MenuStay,
    SignOut,
    /// Back to "Who's watching?", still signed in.
    SwitchProfile,
    Quit,
    CopyNote,
    Docs,
}

/// What the views read from the app.
#[derive(Clone, Copy)]
pub struct Env<'a> {
    pub images: &'a Images,
    pub progress: &'a Progress,
    pub cfg: &'a Config,
}

/// A window narrower than this has no room for the server's and the profile's
/// names in the title bar; one narrower than the next, not for the tabs either.
pub const NARROW_BAR: f32 = 1200.0;
const SMALL_BAR: f32 = 900.0;

/// A page Back returns to, the way it was left.
struct Place {
    view: View,
    search: String,
    season: usize,
    tab: Tab,
    y: f32,
    rows: std::collections::HashMap<String, f32>,
    /// The picture that opened the next page, and how big this page was then.
    picture: Option<Placed>,
    size: Size,
}

pub struct Library {
    client: Client,
    user: Option<String>,
    /// Who's watching, on a server with profiles.
    profile: Option<api::Profile>,
    lib: Option<Arc<api::Library>>,
    loading: Option<Job<Result<api::Library>>>,
    /// The last load, also one that failed: when the next is due.
    loaded_at: Option<Instant>,
    /// The last load that worked, for the status line.
    updated_at: Option<Instant>,
    error: Option<String>,
    missing: Option<Missing>,
    copied: bool,
    view: View,
    history: Vec<Place>,
    /// Pages left with Back, for the mouse's forward button (latest last).
    ahead: Vec<View>,
    search: String,
    sort: Sort,
    /// Sort direction.
    desc: bool,
    genre: Option<String>,
    filter: Filter,
    /// The series page's season; `usize::MAX` picks the one to continue.
    season: usize,
    tab: Tab,
    /// The featured title shown, counting from the first; taken modulo
    /// their number when drawn, so stepping back from the first wraps.
    hero: isize,
    /// The selected filter chip on the video-style home grid.
    chip: usize,
    hero_since: Instant,
    hovered: Option<String>,
    /// The profile menu is open.
    menu: bool,
    /// How far down the page is scrolled, and how much of it shows.
    page_y: f32,
    /// The same for the page being drawn: one on its way out has its own.
    drawn_y: std::cell::Cell<f32>,
    left: Option<Left>,
    page_size: std::cell::Cell<Size>,
    /// Something was just clicked: tick at once for what it started.
    poked: bool,
    /// How far each row is scrolled, by its scrollable id.
    row_offsets: std::collections::HashMap<String, f32>,
    /// The row the pointer is over.
    row_over: Option<String>,
    /// The card whose "⋮" menu is open.
    card_menu: Option<String>,
    /// Who else watched each title, by id.
    watchers: std::collections::HashMap<String, details::Watchers>,
    /// File info probed from streams, by stream URL.
    probes: std::collections::HashMap<String, details::Probe>,
    viewed: profile::ViewedList,
    devices: profile::Devices,
    /// Asking for a new password, when an admin wants one.
    password: profile::Prompt,
    /// Titles each library had when the user last saw it.
    known: crate::config::Known,
    /// What's new or gone since, waiting to be announced.
    arrivals: crate::ui::browse::arrivals::Queue,
    /// No other dialog or the splash is up: this page's popups may show.
    quiet: bool,
    /// Catalogs and details from the admin's Stremio addons.
    discover: crate::ui::browse::discover::State,
    /// The open person's filmography as ids, and whether each is on the server.
    credits: Option<(String, Vec<(String, bool)>)>,
    /// Search results from beyond the server, and whether more may come.
    found: (Vec<String>, bool),
    admin: admin::State,
    watchlist: Watchlist,
    hidden: Hidden,
    /// My list and Continue watching removals, kept in step with the server.
    lists: ListSync,
    /// Orders Featured and the rows: random, but the same all session.
    shuffle: RandomState,
    /// Re-checking a remembered session's admin rights.
    me: Option<Job<Option<Me>>>,
    /// The home page as the server's admin set it up.
    layout: ServerLayout,
    layout_task: Option<Job<Result<ServerLayout>>>,
}

impl Library {
    pub fn new(client: Client, user: Option<String>, profile: Option<api::Profile>) -> Self {
        let me = client.token.is_some().then(|| {
            let c = client.clone();
            Job::spawn(move || c.me())
        });
        let mut l = Self {
            client,
            user,
            profile,
            lib: None,
            loading: None,
            loaded_at: None,
            updated_at: None,
            error: None,
            missing: None,
            copied: false,
            view: View::Home,
            history: Vec::new(),
            ahead: Vec::new(),
            search: String::new(),
            sort: Sort::Title,
            desc: false,
            genre: None,
            filter: Filter::All,
            season: usize::MAX,
            tab: Tab::Episodes,
            hero: 0,
            chip: 0,
            hero_since: Instant::now(),
            hovered: None,
            menu: false,
            page_y: 0.0,
            drawn_y: std::cell::Cell::new(0.0),
            left: None,
            page_size: std::cell::Cell::new(Size::new(1280.0, 1200.0)),
            poked: false,
            row_offsets: std::collections::HashMap::new(),
            row_over: None,
            card_menu: None,
            watchers: std::collections::HashMap::new(),
            probes: std::collections::HashMap::new(),
            viewed: profile::ViewedList::default(),
            devices: profile::Devices::default(),
            password: profile::Prompt::default(),
            known: crate::config::Known::load(),
            arrivals: crate::ui::browse::arrivals::Queue::default(),
            quiet: false,
            discover: crate::ui::browse::discover::State::default(),
            credits: None,
            found: (Vec::new(), false),
            admin: admin::State::default(),
            watchlist: Watchlist::load(),
            hidden: Hidden::load(),
            lists: ListSync::default(),
            shuffle: RandomState::new(),
            me,
            layout: ServerLayout::default(),
            layout_task: None,
        };
        l.reload();
        l
    }

    pub fn reload(&mut self) {
        let c = self.client.clone();
        self.loading = Some(Job::spawn(move || c.library()));
        self.discover.reload(Waker::none(), &self.client);
        let c = self.client.clone();
        self.layout_task = Some(Job::spawn(move || c.layout()));
        self.lists.pull_now();
        self.error = None;
        self.missing = None;
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    pub fn user(&self) -> Option<&str> {
        self.user.as_deref()
    }

    /// Whose progress and lists this is, kept on this computer: the account
    /// for its own profile, "<account>#p:<profile>" for the others.
    pub fn data_user(&self) -> Option<String> {
        match &self.profile {
            Some(p) if !p.main => {
                Some(format!("{}#p:{}", self.user.as_deref().unwrap_or(""), p.id))
            }
            _ => self.user.clone(),
        }
    }

    /// On a kids profile: it doesn't see what other users watch.
    fn kid_profile(&self) -> bool {
        self.profile.as_ref().is_some_and(|p| p.kid)
    }

    pub fn has_library(&self) -> bool {
        self.lib.is_some()
    }

    /// The library has loaded, or failed to.
    pub fn settled(&self) -> bool {
        self.lib.is_some() || self.error.is_some()
    }

    /// Loading the library: tick quickly.
    pub fn busy(&self) -> bool {
        self.poked
            || self.loading.is_some()
            || self.me.is_some()
            || self.layout_task.is_some()
            || self.details_busy()
            || self.people_busy()
            || self.discover.working()
            || matches!(&self.view, View::Person(n) if self.discover.films_loading(n))
            || (self.view == View::Admin && self.admin.busy())
    }

    fn prefix(&self) -> String {
        crate::config::user_prefix(&self.client.base, self.data_user().as_deref())
    }

    fn key(&self, id: &str) -> String {
        format!("{}{id}", self.prefix())
    }

    /// A movie or series that's been watched to the end.
    fn watched(&self, item: &Item, progress: &Progress) -> bool {
        match item.kind {
            Kind::Movie => progress
                .get(&self.key(&item.id))
                .is_some_and(Entry::watched),
            Kind::Series => crate::ui::browse::series_done(item, progress, &|i| self.key(i)),
        }
    }

    /// The hovered card and the open card menu, for drawing cards.
    pub(super) fn hot(&self) -> cards::Hot<'_> {
        cards::Hot {
            card: self.hovered.as_deref(),
            menu: self.card_menu.as_deref(),
            near: None,
        }
    }

    /// [`hot`](Self::hot) for cards starting about `top` down the page: only
    /// those near what shows are made. A screen to spare on each side covers
    /// what `top` is off by, and scrolling.
    pub(super) fn hot_near(&self, top: f32) -> cards::Hot<'_> {
        let h = self.page_size.get().height;
        let y = self.drawn_y.get() - top;
        cards::Hot {
            near: Some((y - h, y + 2.0 * h)),
            ..self.hot()
        }
    }

    /// Where the user is, for Back.
    fn place(&self) -> Place {
        Place {
            view: self.view.clone(),
            search: self.search.clone(),
            season: self.season,
            tab: self.tab,
            y: self.page_y,
            rows: self.row_offsets.clone(),
            picture: None,
            size: self.page_size.get(),
        }
    }

    /// On a new page: nothing hovered, at the top.
    fn arrive(&mut self) -> Out {
        self.hovered = None;
        self.row_over = None;
        self.page_y = 0.0;
        self.left = None;
        let rows = self.row_offsets.drain().map(|(id, _)| (id, 0.0, 0.0));
        Out::ScrollTo(rows.chain([(PAGE.to_owned(), 0.0, 0.0)]).collect())
    }

    fn go(&mut self, v: View) -> Out {
        self.card_menu = None;
        if v == self.view && self.search.is_empty() {
            return Out::None;
        }
        let title = matches!(v, View::Details(_) | View::Episode(..)) && self.view != View::Admin;
        let picture = CLICKED.take().filter(|_| title);
        if v.nested() {
            // from search results too, also those over this very page
            let mut here = self.place();
            here.picture.clone_from(&picture);
            self.history.push(here);
            if let View::Details(_) = v {
                self.season = usize::MAX;
                self.tab = Tab::Episodes;
            }
        } else {
            self.history.clear();
        }
        self.ahead.clear(); // a new page: nothing to go forward to
        let side = self.view.beside(&v).filter(|_| self.search.is_empty());
        let how = picture.map(How::Grow).or(side.map(How::Side));
        let (from, y) = (std::mem::replace(&mut self.view, v), self.page_y);
        self.details_work();
        let search = std::mem::take(&mut self.search);
        let out = self.arrive();
        self.left = how.map(|how| Left {
            view: from,
            search,
            y,
            how,
            at: Instant::now(),
        });
        out
    }

    fn back(&mut self) -> Out {
        if self.history.is_empty() && !self.view.nested() {
            return Out::None;
        }
        self.card_menu = None;
        let to = self.history.pop();
        let to_view = to.as_ref().map_or(View::Home, |p| p.view.clone());
        let (from, y) = (std::mem::replace(&mut self.view, to_view), self.page_y);
        self.ahead.push(from.clone());
        let top = self.arrive();
        let Some(p) = to else {
            return top;
        };
        self.search = p.search;
        if self.view.nested() {
            // elsewhere they don't matter, and the series that shrinks away keeps its own
            (self.season, self.tab) = (p.season, p.tab);
        }
        // the same banner as when it was clicked
        self.hero_since = Instant::now();
        // in a window of another size the picture is somewhere else
        let picture = p.picture.filter(|_| p.size == self.page_size.get());
        self.left = picture.map(|picture| Left {
            view: from,
            search: String::new(),
            y,
            how: How::Shrink(picture),
            at: Instant::now(),
        });
        if !self.search.is_empty() {
            self.found = self.discover.search(Waker::none(), &self.search);
        }
        self.page_y = p.y;
        let rows = p.rows.iter().map(|(id, x)| (id.clone(), *x, 0.0));
        let to = rows.chain([(PAGE.to_owned(), 0.0, p.y)]).collect();
        self.row_offsets = p.rows;
        Out::ScrollTo(to)
    }

    /// The mouse's forward button: the page last left with Back.
    pub fn forward(&mut self) -> Out {
        // inside the admin page, its own sections first
        if self.view == View::Admin && self.admin.forward() {
            return Out::Top(PAGE);
        }
        let Some(v) = self.ahead.pop() else {
            return Out::None;
        };
        self.card_menu = None;
        if v.nested() {
            let here = self.place();
            self.history.push(here);
        } else {
            self.history.clear();
        }
        if let View::Details(_) = v {
            self.season = usize::MAX;
            self.tab = Tab::Episodes;
        }
        self.view = v;
        self.details_work();
        self.search.clear();
        self.arrive()
    }

    /// Backspace or the mouse's back button, outside a text field.
    pub fn key_back(&mut self) -> Out {
        if !self.search.is_empty() {
            self.search.clear();
            self.left = None;
            return Out::Top(PAGE);
        }
        // inside the admin page, its own sections first, then out of it
        if self.view == View::Admin && self.admin.back() {
            return Out::Top(PAGE);
        }
        self.back()
    }

    /// Poll the background work: the library, the layout, the account, the
    /// lists' sync. Also turns the featured banner and refreshes the library.
    pub fn tick(&mut self, cfg: &Config, images: &mut Images) -> Out {
        self.poked = false;
        let mut out = Out::None;
        self.lists.tick(
            Waker::none(),
            &self.client,
            self.data_user().as_deref(),
            &mut self.watchlist,
            &mut self.hidden,
        );
        if let Some(r) = self.me.as_mut().and_then(Job::poll) {
            self.me = None;
            if let Some(me) = r {
                self.password.open |= me.must_change_password;
                if me.admin != self.client.admin {
                    self.client.admin = me.admin;
                    out = Out::Act(Action::AdminChanged(me.admin));
                }
            }
        }
        if let Some(r) = self.layout_task.as_mut().and_then(Job::poll) {
            self.layout_task = None;
            // can't load it: keep what we had (everything, at first)
            if let Ok(l) = r {
                self.layout = l;
            }
        }
        if let Some(r) = self.loading.as_mut().and_then(Job::poll) {
            self.loading = None;
            match r {
                Ok(mut lib) => {
                    self.discover.on_library(&mut lib);
                    let removed = |v: &View| match v {
                        View::Details(id) => {
                            lib.find(id).is_none() && !self.discover.remote.contains_key(id)
                        }
                        View::Episode(_, ep) => lib.find_episode(ep).is_none(),
                        _ => false,
                    };
                    let gone = removed(&self.view);
                    // Forward mustn't reopen a title the refresh took away
                    self.ahead.retain(|v| !removed(v));
                    if gone {
                        self.view = View::Home;
                        self.history.clear();
                        self.ahead.clear();
                        out = Out::Top(PAGE);
                    }
                    let prefix = self.prefix();
                    let before = self.lib.clone();
                    self.arrivals
                        .note(&mut self.known, &prefix, &lib, before.as_deref());
                    if self.lib.is_none() {
                        images.set_client(Some(self.client.clone()));
                    }
                    images.retry_failed();
                    self.lib = Some(Arc::new(lib));
                    self.loaded_at = Some(Instant::now());
                    self.updated_at = self.loaded_at;
                }
                Err(e) if e.downcast_ref::<Unauthorized>().is_some() => {
                    return Out::Act(Action::NeedLogin(self.client.clone()));
                }
                Err(e) => {
                    self.missing = e.downcast_ref::<Missing>().copied();
                    self.error = Some(format!("{e:#}"));
                    self.loaded_at = Some(Instant::now()); // don't retry in a tight loop
                }
            }
        }
        let every = Duration::from_secs(u64::from(cfg.refresh_minutes) * 60);
        if cfg.refresh_minutes > 0
            && self.loading.is_none()
            && self.loaded_at.is_some_and(|t| t.elapsed() > every)
        {
            self.reload();
        }
        if self.row_over.as_deref() == Some("hero") {
            // somebody's reading it: a full turn once the mouse leaves
            self.hero_since = Instant::now();
        }
        if self.hero_since.elapsed() > HERO_ROTATE && self.view == View::Home {
            self.hero = self.hero.wrapping_add(1);
            self.hero_since = Instant::now();
        }
        self.details_work();
        self.discover_work();
        if self.view == View::Admin && !self.client.admin {
            self.view = View::Home;
            self.history.clear();
            self.ahead.clear();
            out = Out::Top(PAGE);
        }
        let asks = self.admin.work(&self.client, self.view == View::Admin);
        for u in &asks.forget {
            images.forget(u);
        }
        if let Some(o) = self.admin_asks(asks) {
            return o;
        }
        if self.people_work() {
            return Out::Act(Action::NeedLogin(self.client.clone()));
        }
        out
    }

    /// Do what the admin page asked for.
    fn admin_asks(&mut self, asks: admin::Asks) -> Option<Out> {
        if asks.login {
            return Some(Out::Act(Action::NeedLogin(self.client.clone())));
        }
        if asks.reload_library {
            self.reload();
        } else if asks.reload_layout {
            let c = self.client.clone();
            self.layout_task = Some(Job::spawn(move || c.layout()));
        }
        None
    }

    /// Whether this page's popups may show (no splash or other dialog).
    /// New arrivals open once the user is on Home, Movies or TV Shows.
    pub fn set_quiet(&mut self, quiet: bool) {
        self.quiet = quiet;
        let browsing =
            matches!(self.view, View::Home | View::Movies | View::Series) && self.search.is_empty();
        if quiet && browsing && !self.password.open && !self.arrivals.is_empty() {
            if let Some(lib) = self.lib.clone() {
                let prefix = self.prefix();
                self.arrivals.opening(&mut self.known, &prefix, &lib);
            }
        }
    }

    /// The window got focus back: titles may have been added or removed since.
    pub fn focused(&mut self) {
        if self.loading.is_none()
            && self
                .loaded_at
                .is_some_and(|t| t.elapsed() > Duration::from_secs(60))
        {
            self.reload();
        }
    }

    pub fn update(&mut self, msg: Msg, progress: &Progress, cfg: &Config) -> Out {
        match msg {
            Msg::Nav(v) => return self.go(v),
            Msg::Chip(i) => self.chip = i,
            Msg::GenreTile(g, movies) => {
                self.genre = Some(g);
                return self.go(if movies { View::Movies } else { View::Series });
            }
            Msg::Back => return self.key_back(),
            Msg::Open(id) => {
                if self.arrivals.open {
                    self.arrivals.clear();
                }
                return self.go(View::Details(id));
            }
            Msg::Settings => return Out::Act(Action::OpenSettings),
            Msg::EndSession(which) => return self.end_sessions(which),
            Msg::Password(m) => return self.update_password(m),
            Msg::CloseArrivals => self.arrivals.clear(),
            Msg::Source(s) => {
                self.discover.service = Some(s);
                return Out::Top(PAGE);
            }
            Msg::SourceKind(k) => self.discover.service_kind = k,
            Msg::Films(f) => self.discover.film_filter = f,
            Msg::RemoteSeason(id, i) => self.discover.season = (id, i),
            Msg::Admin(m) => {
                self.poked = true;
                let asks = self.admin.update(m, &self.client, self.lib.as_deref());
                if let Some(o) = self.admin_asks(asks) {
                    return o;
                }
            }
            Msg::Request(id) => {
                if let Some(item) = self.discover.remote.get(&id).cloned() {
                    self.discover
                        .send_request(Waker::none(), &self.client, &item);
                }
            }
            Msg::OpenUrl(u) => crate::ui::chrome::open_url(&u),
            Msg::Play(id, ep, _) if self.moving(&id, ep.as_deref()) => {
                // its page says why it can't play
                return self.go(View::Details(id));
            }
            Msg::Play(id, ep, restart) => {
                let lib = self.lib.clone();
                let key = |i: &str| self.key(i);
                if let Some(items) = lib.and_then(|lib| {
                    play_items(
                        &self.client,
                        &lib,
                        &id,
                        ep.as_deref(),
                        restart,
                        cfg.resume,
                        progress,
                        &key,
                    )
                }) {
                    return Out::Act(Action::Play(items));
                }
            }
            Msg::Hide(id) => {
                self.card_menu = None;
                let key = self.key(&id);
                self.hidden.hide(&key);
            }
            Msg::Bookmark(id) => {
                let key = self.key(&id);
                self.watchlist.toggle(&key);
            }
            Msg::Hover(k, over) => hover(&mut self.hovered, k, over),
            Msg::Page(id, dx) => return Out::ScrollBy(id, dx),
            Msg::Scrolled(id, x) => {
                self.row_offsets.insert(id, x);
            }
            Msg::PageAt(y) => self.page_y = y,
            Msg::RowOver(k, over) => hover(&mut self.row_over, k, over),
            Msg::CardMenu(k) => self.card_menu = k,
            Msg::Search(s) => {
                let was = self.search.trim().is_empty();
                self.search = s;
                self.left = None;
                self.hovered = None;
                // start the wait for typing to pause, so ticks come quickly
                self.found = self.discover.search(Waker::none(), &self.search);
                if was != self.search.trim().is_empty() {
                    return Out::Top(PAGE);
                }
            }
            Msg::Sort(SortOpt(s, _)) => {
                if s != self.sort {
                    self.sort = s;
                    // newest first, names A to Z
                    self.desc = matches!(s, Sort::Year | Sort::Added);
                }
            }
            Msg::Desc => self.desc = !self.desc,
            Msg::Genre(g) => self.genre = (g != ALL_GENRES).then_some(g),
            Msg::Filter(f) => self.filter = f,
            Msg::Season(SeasonOpt(i, _)) => {
                self.season = i;
                self.tab = Tab::Episodes;
            }
            Msg::Tab(t) => self.tab = t,
            Msg::Hero(step) => {
                self.hero = self.hero.wrapping_add(step);
                self.hero_since = Instant::now();
            }
            Msg::Retry => self.reload(),
            Msg::ChangeServer => return Out::Act(Action::ChangeServer),
            Msg::Menu(open) => self.menu = open,
            Msg::MenuStay => {}
            Msg::SignOut => {
                self.menu = false;
                return Out::Act(Action::SignOut(self.client.clone()));
            }
            Msg::SwitchProfile => {
                self.menu = false;
                return Out::Act(Action::SwitchProfile);
            }
            Msg::Quit => {
                self.menu = false;
                return Out::Act(Action::Quit);
            }
            Msg::CopyNote => {
                if let Some(m) = self.missing {
                    self.copied = true;
                    return Out::Copy(m.admin_note(&self.client.base));
                }
            }
            Msg::Docs => crate::ui::chrome::open_url(api::API_DOCS),
        }
        Out::None
    }

    /// An admin is moving this title's files (or the episode's), so it can't play.
    fn moving(&self, id: &str, ep: Option<&str>) -> bool {
        let Some(lib) = &self.lib else {
            return false;
        };
        let ep_moving = ep
            .and_then(|e| lib.find_episode(e))
            .is_some_and(|(s, si, ei)| s.seasons[si].episodes[ei].unavailable);
        lib.find(id).is_some_and(|i| i.unavailable) || ep_moving
    }

    // ------------------------------------------------------------ the bar

    /// The title bar's left side: Back on nested pages, and the page tabs.
    /// `w`: the window's width; a narrow one gets less.
    pub fn bar_left(&self, w: f32) -> Element<'_, Msg> {
        let small = w < SMALL_BAR;
        let searching = !self.search.is_empty();
        let mut r = row![].spacing(6).align_y(Vertical::Center);
        if self.view.nested() {
            r = r.push(crate::iced_ui::chrome::tip_below(
                widgets::tab(if small { "‹" } else { "‹ Back" }, false, Msg::Back),
                "Backspace",
            ));
        }
        if theme::spec().layout.nav == theme::Nav::Top {
            let mut tabs = vec![
                ("Home", View::Home),
                ("Movies", View::Movies),
                ("TV Shows", View::Series),
            ];
            if !self.discover.shown.is_empty() {
                tabs.push(("Streaming", View::Streaming));
            }
            if small {
                let names: Vec<&str> = tabs.iter().map(|t| t.0).collect();
                let on = tabs
                    .iter()
                    .find(|t| !searching && self.view == t.1)
                    .map(|t| t.0);
                let go = move |name: &str| {
                    let v = tabs.iter().find(|t| t.0 == name).map(|t| t.1.clone());
                    Msg::Nav(v.unwrap_or(View::Home))
                };
                return r
                    .push(picker(
                        pick_list(names, on, go).placeholder("Pages").width(116),
                    ))
                    .into();
            }
            for (label, v) in tabs {
                let on = !searching && self.view == v;
                r = r.push(widgets::tab(label, on, Msg::Nav(v)));
            }
        }
        r.into()
    }

    /// The title bar's search field.
    pub fn search_field(&self, w: f32) -> Element<'_, Msg> {
        let p = theme::pal();
        text_input("Search movies & shows", &self.search)
            .id(SEARCH)
            .on_input(Msg::Search)
            .size(14.5)
            .padding([6, 10])
            .width(if w < SMALL_BAR {
                110
            } else if w < NARROW_BAR {
                160
            } else {
                240
            })
            .style(move |_, s| {
                let border = match s {
                    text_input::Status::Focused { .. } => c(p.text),
                    text_input::Status::Hovered => c(p.line_hi),
                    _ => c(p.line),
                };
                text_input::Style {
                    background: Background::Color(c(p.field)),
                    border: Border {
                        color: border,
                        width: 1.0,
                        radius: 3.0.into(),
                    },
                    icon: c(p.muted),
                    placeholder: c(p.muted),
                    value: c(p.text),
                    selection: c(p.accent).scale_alpha(0.4),
                }
            })
            .into()
    }

    /// Escape in the search field: clear it.
    pub fn escape(&mut self) -> Out {
        if self.search.is_empty() {
            return Out::None;
        }
        self.search.clear();
        self.left = None;
        Out::Top(PAGE)
    }

    /// The profile's name, or the account's.
    fn shown_name(&self) -> String {
        self.profile
            .as_ref()
            .map(|p| p.name.clone())
            .or_else(|| self.user.clone())
            .unwrap_or_else(|| "Guest".to_owned())
    }

    /// The account has profiles to switch between.
    fn has_profiles(&self) -> bool {
        self.profile.is_some()
    }

    /// The profile button: avatar, name and a caret.
    pub fn profile_button(&self, w: f32) -> Element<'_, Msg> {
        let name = self.shown_name();
        let open = self.menu;
        let mut content = row![space().width(14), avatar(&name, 12.0), space().width(8)]
            .align_y(Vertical::Center);
        if w >= NARROW_BAR {
            content = content
                .push(
                    crate::iced_ui::spaced::Spaced::new(
                        name.to_uppercase(),
                        11.5,
                        11.5 * 0.14,
                        MONO,
                    )
                    .color(style::TEXT()),
                )
                .push(space().width(12));
        }
        let content = row![
            content,
            icon::icon(Icon::ChevronDown, style::MUTED(), 12.0),
            space().width(9),
        ]
        .align_y(Vertical::Center)
        .height(crate::iced_ui::chrome::BAR_H);
        button(content)
            .padding(0)
            .style(move |_, s| {
                let hot = matches!(s, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: (hot || open).then(|| Background::Color(style::SURFACE_HI())),
                    ..button::Style::default()
                }
            })
            .on_press(Msg::Menu(!open))
            .into()
    }

    /// Where the profile button's left edge is, from the window's right.
    fn profile_offset(&self, w: f32) -> f32 {
        let n = self.shown_name().chars().count() as f32;
        let label = n * 11.5 * 0.74 - 11.5 * 0.14;
        let profile_w = if w < NARROW_BAR { 60.0 } else { label + 72.0 };
        3.0 * crate::iced_ui::chrome::BAR_H + 1.0 + profile_w
    }

    /// The open profile menu, under its button; a click elsewhere closes it.
    pub fn menu_overlay(&self, w: f32) -> Option<Element<'_, Msg>> {
        if !self.menu {
            return None;
        }
        let name = self.shown_name();
        let mut items = column![
            row![
                avatar(&name, 17.0),
                column![
                    text(name.clone()).font(BOLD).size(15),
                    widgets::label(&self.client.info.name, 10.5),
                ]
                .spacing(0),
            ]
            .spacing(8)
            .align_y(Vertical::Center)
            .padding([4, 2]),
            separator(),
            widgets::menu_item("Profile", Msg::Nav(View::Profile)),
        ]
        .spacing(2)
        .width(250);
        if self.client.admin {
            items = items.push(widgets::menu_item("Admin", Msg::Nav(View::Admin)));
        }
        items = items.push(separator());
        if self.has_profiles() {
            items = items.push(widgets::menu_item("Switch profile", Msg::SwitchProfile));
        }
        if self.client.token.is_some() {
            items = items.push(widgets::menu_item("Sign out", Msg::SignOut));
        }
        items = items.push(widgets::menu_item("Quit", Msg::Quit));
        // how tall the menu is: the name, the items (32 each) and the lines
        let rows = 2
            + usize::from(self.client.admin)
            + usize::from(self.has_profiles())
            + usize::from(self.client.token.is_some());
        let menu_h = 12.0 + 44.0 + 2.0 * 9.0 + rows as f32 * 34.0;
        let panel = container(items).padding(6).style(|_| {
            let p = theme::pal();
            container::Style {
                background: Some(Background::Color(c(p.surface))),
                border: Border {
                    color: c(p.line_hi),
                    width: 1.0,
                    radius: 4.0.into(),
                },
                shadow: iced::Shadow {
                    color: black(120),
                    offset: iced::Vector::new(0.0, 4.0),
                    blur_radius: 16.0,
                },
                text_color: Some(c(p.text)),
                ..container::Style::default()
            }
        });
        let right = (self.profile_offset(w) - 262.0).max(0.0);
        let top = crate::iced_ui::chrome::BAR_H + 2.0;
        // a click outside closes it, and so does moving the pointer away: more
        // than SLACK past the menu (or its button above it), so a twitch doesn't
        const SLACK: f32 = 24.0;
        let away = responsive(move |size| {
            let (x1, x0) = (size.width - right, size.width - right - 262.0);
            iced::widget::mouse_area(space().width(Length::Fill).height(Length::Fill))
                .on_press(Msg::Menu(false))
                .on_move(move |p| {
                    let near =
                        p.x >= x0 - SLACK && p.x <= x1 + SLACK && p.y <= top + menu_h + SLACK;
                    if near {
                        Msg::MenuStay
                    } else {
                        Msg::Menu(false)
                    }
                })
                .into()
        });
        Some(
            stack![
                away,
                container(panel)
                    .width(Length::Fill)
                    .align_x(Horizontal::Right)
                    .padding(
                        Padding::default()
                            .top(crate::iced_ui::chrome::BAR_H + 2.0)
                            .right(right)
                    ),
            ]
            .into(),
        )
    }

    /// The status line: when the library was loaded and from where; the counts.
    pub fn status(&self) -> (String, String) {
        let host = self
            .client
            .base
            .split("://")
            .nth(1)
            .unwrap_or(&self.client.base);
        let when = if self.loading.is_some() {
            "Loading library…".to_owned()
        } else {
            let updated = match self.updated_at.map(|t| t.elapsed().as_secs() / 60) {
                Some(0) => "Library updated just now".to_owned(),
                Some(1) => "Library updated 1 min ago".to_owned(),
                Some(m) => format!("Library updated {m} min ago"),
                None => "Library not loaded".to_owned(),
            };
            match &self.error {
                Some(_) if self.lib.is_some() => format!("Couldn't refresh  |  {updated}"),
                _ => updated,
            }
        };
        let right = match &self.lib {
            Some(l) => {
                let eps: usize = l
                    .series
                    .iter()
                    .flat_map(|s| &s.seasons)
                    .map(|s| s.episodes.len())
                    .sum();
                let kind = if self.client.info.mode == Mode::Directory {
                    "  |  file server"
                } else {
                    ""
                };
                format!(
                    "{} movies  |  {} series  |  {eps} episodes{kind}  |  ",
                    l.movies.len(),
                    l.series.len()
                )
            }
            None => String::new(),
        };
        (
            format!("{when}  |  {host}"),
            format!("{right}Valo {}", crate::update::VERSION),
        )
    }

    /// Whether clicking the status line may reload (not while loading).
    pub fn can_refresh(&self) -> bool {
        self.loading.is_none()
    }

    // -------------------------------------------------------------- pages

    pub fn view<'a>(&'a self, env: Env<'a>) -> Element<'a, Msg> {
        let Some(lib) = &self.lib else {
            return self.not_loaded();
        };
        // Admin has its sections down the left, beside the page; some styles
        // have the navigation there
        let admin = self.admin_open();
        let side_nav = theme::spec().layout.nav == theme::Nav::Side;
        responsive(move |size| {
            let left = if admin { 220.0 } else { 0.0 } + if side_nav { 216.0 } else { 0.0 };
            let w = size.width - left;
            self.page_size.set(size);
            let searching = !self.search.trim().is_empty();
            let scrolls = |page| {
                scrollable(column![page, space().height(40)])
                    .id(PAGE)
                    .on_scroll(|v| Msg::PageAt(v.absolute_offset().y))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(scroll_style)
            };
            // the page that's on its way out, as it was scrolled
            let left = self
                .left
                .as_ref()
                .filter(|l| !crate::iced_ui::ease::still() && l.at.elapsed() < motion::OPEN * 2);
            let leaving = left.map(|l| {
                self.drawn_y.set(l.y);
                let page = if l.search.trim().is_empty() {
                    self.page(lib, &l.view, env, w)
                } else {
                    self.search_page(lib, &l.search, env, w)
                };
                Leaving {
                    page: scrolls(page).into(),
                    how: l.how.clone(),
                }
            });
            self.drawn_y.set(self.page_y);
            let page = scrolls(if searching {
                self.search_page(lib, &self.search, env, w)
            } else {
                self.page(lib, &self.view, env, w)
            });
            let page = motion::enter(
                format!("{:?} {searching}", self.view),
                Some(style::BG()),
                page,
            )
            .after(leaving);
            let mut page: Element<Msg> = if admin {
                row![
                    self.admin
                        .sidebar(&self.client.info.name, &self.client.base),
                    page
                ]
                .into()
            } else {
                page.into()
            };
            if side_nav {
                page = row![self.nav_sidebar(env), page].into();
            }
            // a click outside the open menu closes it; always a stack, so that
            // the page keeps its place
            let outside = self.card_menu.is_some().then(|| {
                iced::widget::mouse_area(space().width(Length::Fill).height(Length::Fill))
                    .on_press(Msg::CardMenu(None))
            });
            stack![page, outside].into()
        })
        .into()
    }

    /// The page of `view`, without what scrolls it.
    fn page<'a>(
        &'a self,
        lib: &'a api::Library,
        view: &'a View,
        env: Env<'a>,
        w: f32,
    ) -> Element<'a, Msg> {
        match view {
            View::Home => self.home(lib, env, w),
            View::Movies => self.grid_page(lib, Kind::Movie, env, w),
            View::Series => self.grid_page(lib, Kind::Series, env, w),
            View::Person(name) => self.person_page(lib, name, env, w),
            View::Profile => self.profile_page(lib, env, w),
            View::Streaming => self.streaming_page(lib, env, w),
            View::Admin => self.admin.view(
                &self.client,
                lib,
                env.images,
                self.user.as_deref().unwrap_or(""),
                w,
            ),
            View::Viewed => self.viewed_page(lib, env, w),
            View::Details(id) => match lib.find(id) {
                Some(item) if item.kind == Kind::Movie => self.movie_page(lib, item, env, w),
                Some(item) => self.series_page(lib, item, env, w),
                None => match self.discover.remote.get(id) {
                    Some(item) => self.remote_page(lib, item, env, w),
                    None => muted_center("This title isn't on the server any more"),
                },
            },
            View::Episode(_, ep) => match lib.find_episode(ep) {
                Some((s, si, ei)) => self.episode_page(s, si, ei, env, w),
                None => muted_center("This episode isn't on the server any more"),
            },
        }
    }

    /// Loading, or why it couldn't.
    fn not_loaded(&self) -> Element<'_, Msg> {
        let body: Element<Msg> = match &self.error {
            Some(e) => {
                let mut col = column![
                    widgets::label("Couldn't load your library", 13.0),
                    text(e.clone()).color(style::ERROR()),
                ]
                .spacing(6)
                .align_x(Horizontal::Center)
                .max_width(520);
                if let Some(m) = self.missing {
                    col = col.push(widgets::admin_help(
                        m,
                        self.copied,
                        Msg::CopyNote,
                        Msg::Docs,
                    ));
                }
                col.push(space().height(8))
                    .push(
                        row![
                            widgets::small("Try again", Msg::Retry),
                            widgets::small("Switch server", Msg::ChangeServer),
                        ]
                        .spacing(10),
                    )
                    .into()
            }
            None => column![
                icon::spinner(spin_secs(), style::TEXT(), 28.0),
                widgets::label("Loading your library", 12.0),
            ]
            .spacing(10)
            .align_x(Horizontal::Center)
            .into(),
        };
        container(body).center(Length::Fill).padding(24).into()
    }

    fn home<'a>(&'a self, lib: &'a api::Library, env: Env<'a>, w: f32) -> Element<'a, Msg> {
        if lib.movies.is_empty() && lib.series.is_empty() {
            return column![
                space().height(120),
                mono("Your library is empty", 13.0),
                text("No movies or series were found on this server.")
                    .size(14.5)
                    .color(style::MUTED()),
            ]
            .spacing(4)
            .width(Length::Fill)
            .align_x(Horizontal::Center)
            .into();
        }
        let lay = &theme::spec().layout;
        if lay.home_grid {
            return self.home_grid(lib, env, w);
        }
        let mut page = column![];
        // about how far down the next row starts
        let top = std::cell::Cell::new(0.0);
        let feat = featured(lib, &self.shuffle);
        if !feat.is_empty() && lay.hero != theme::Hero::None && self.layout.shows("featured") {
            let i = self.hero.rem_euclid(feat.len() as isize) as usize;
            let at = (i, feat.len());
            top.set((w * 0.46).clamp(260.0, 780.0));
            page = page.push(match lay.hero {
                theme::Hero::FullBleed => self.hero_full(feat[i], at, env, w),
                _ => self.hero_carousel(&feat, i, env, w),
            });
        }
        if lay.genre_tiles && self.layout.shows("genre_tiles") {
            if let Some(t) = self.genre_tiles(lib, w) {
                page = page.push(t);
                top.set(top.get() + 150.0);
            }
        }
        let row_of = |title: &str, cards: &[Card], wide: bool, all: Option<View>| {
            let hot = self.hot_near(top.get());
            top.set(top.get() + cards::row_height(wide));
            self.row(env, title, cards, wide, all.map(Msg::Nav), w, hot)
        };
        // the admin's addon catalogs go after the first five rows
        let catalogs = self.catalog_rows(lib, env);
        let keys: Vec<String> = HOME_ROWS[..5]
            .iter()
            .map(|k| (*k).to_owned())
            .chain(catalogs.iter().map(|c| c.0.clone()))
            .chain(HOME_ROWS[5..].iter().map(|k| (*k).to_owned()))
            .chain(["genres".to_owned()])
            .collect();
        for key in self.layout.ordered(&keys) {
            if !self.layout.shows(&key) {
                continue;
            }
            match key.as_str() {
                "continue" => {
                    let cont = self.continue_cards(lib, env.progress);
                    if !cont.is_empty() {
                        page = page.push(row_of("Continue watching", &cont, true, None));
                    }
                }
                "mylist" => {
                    let prefix = self.prefix();
                    let mine: Vec<&Item> = self
                        .watchlist
                        .ids(&prefix)
                        .filter_map(|id| lib.find(id))
                        .collect();
                    if !mine.is_empty() {
                        let cards = self.poster_cards(mine.into_iter(), env.progress);
                        page = page.push(row_of("My list", &cards, false, None));
                    }
                }
                "recent" if lib.all().any(|i| i.added.is_some()) => {
                    let mut recent: Vec<&Item> = lib.all().filter(|i| i.added.is_some()).collect();
                    recent.sort_by_key(|i| std::cmp::Reverse(i.added));
                    let cards = self.poster_cards(recent.into_iter().take(24), env.progress);
                    page = page.push(row_of("Recently added", &cards, false, None));
                }
                "others" if !self.kid_profile() => {
                    let cards = self.viewed_cards(lib, env);
                    if !cards.is_empty() {
                        page =
                            page.push(row_of(profile::VIEWED, &cards, false, Some(View::Viewed)));
                    }
                }
                "top" => {
                    // best rated first; ties in a random order
                    let rated: Vec<&Item> = lib.all().filter(|i| i.score.is_some()).collect();
                    if rated.len() < 5 {
                        continue;
                    }
                    let mut rated = shuffled(rated.into_iter(), "top", &self.shuffle);
                    rated.sort_by(|a, b| b.score.unwrap_or(0.0).total_cmp(&a.score.unwrap_or(0.0)));
                    if lay.top10 {
                        page = page.push(self.top10_row(&rated, env, env.progress));
                        top.set(top.get() + cards::row_height(false));
                        continue;
                    }
                    let cards = self.poster_cards(rated.into_iter().take(24), env.progress);
                    page = page.push(row_of("Top rated", &cards, false, None));
                }
                // the rest in a random order (the same all session), so the home page isn't A to Z
                "movies" if !lib.movies.is_empty() => {
                    let movies = shuffled(lib.movies.iter(), "movies", &self.shuffle);
                    let cards = self.poster_cards(movies.into_iter().take(30), env.progress);
                    page = page.push(row_of("Movies", &cards, false, Some(View::Movies)));
                }
                "series" if !lib.series.is_empty() => {
                    let series = shuffled(lib.series.iter(), "series", &self.shuffle);
                    let cards = self.poster_cards(series.into_iter().take(30), env.progress);
                    page = page.push(row_of("TV shows", &cards, false, Some(View::Series)));
                }
                "genres" if env.cfg.genre_rows => {
                    let mut genres = lib.genres();
                    genres.retain(|g| self.layout.shows(&format!("genre:{g}")));
                    for g in genres.into_iter().take(8) {
                        let items = shuffled(
                            lib.all().filter(|i| i.genres.contains(&g)),
                            &g,
                            &self.shuffle,
                        );
                        let cards = self.poster_cards(items.into_iter().take(30), env.progress);
                        if cards.len() >= 2 {
                            page = page.push(row_of(&g, &cards, false, None));
                        }
                    }
                }
                k => {
                    if let Some((_, title, cards)) = catalogs.iter().find(|c| c.0 == k) {
                        page = page.push(row_of(title, cards, false, None));
                    }
                }
            }
        }
        page.into()
    }

    /// A titled row of cards that pages sideways.
    #[allow(clippy::too_many_arguments)]
    fn row<'a>(
        &self,
        env: Env<'a>,
        title: &str,
        cards: &[Card],
        wide: bool,
        all: Option<Msg>,
        w: f32,
        hot: cards::Hot<'_>,
    ) -> Element<'a, Msg> {
        let id = format!("row\u{1f}{title}");
        cards::row_of(
            env.images,
            title,
            cards,
            wide,
            hot,
            all,
            w,
            self.row_offsets.get(&id).copied().unwrap_or(0.0),
            self.row_over.as_deref() == Some(id.as_str()),
        )
    }

    fn continue_cards(&self, lib: &api::Library, progress: &Progress) -> Vec<Card> {
        let prefix = self.prefix();
        let mut seen_series = Vec::new();
        let mut out = Vec::new();
        for (id, e) in progress.recent(&prefix) {
            if out.len() >= 20 {
                break;
            }
            if let Some(m) = lib.movies.iter().find(|m| m.id == id) {
                if e.in_progress() && !self.hidden.hides(&self.key(&m.id), e.updated) {
                    out.push(Card {
                        item: m.id.clone(),
                        episode: None,
                        title: m.title.clone(),
                        sub: Some(format!("{} left", fmt_runtime(e.dur - e.pos))),
                        art: m.thumb.clone().or(m.backdrop.clone()).or(m.poster.clone()),
                        wide_art: None,
                        logo: m.logo.clone(),
                        meta: Some(crate::ui::browse::short_meta(m)),
                        progress: Some(e.fraction()),
                        watched: false,
                        moving: m.unavailable,
                        removable: true,
                        marked: self.watchlist.contains(&self.key(&m.id)),
                    });
                }
            } else if let Some((s, _, _)) = lib.find_episode(id) {
                if seen_series.contains(&s.id) {
                    continue;
                }
                seen_series.push(s.id.clone());
                // newest first, so `e` is the series' latest watch
                if self.hidden.hides(&self.key(&s.id), e.updated) {
                    continue;
                }
                if let Some(n) = next_up(s, progress, &|i| self.key(i)).filter(|n| !n.done) {
                    let season = &s.seasons[n.si];
                    let ep = &season.episodes[n.ei];
                    let code = api::featurette(season.number, ep.number)
                        .unwrap_or_else(|| format!("S{} E{}", season.number, ep.number));
                    out.push(Card {
                        item: s.id.clone(),
                        episode: Some(ep.id.clone()),
                        title: s.title.clone(),
                        sub: Some(format!("{code} · {}", ep.title)),
                        art: ep
                            .still
                            .clone()
                            .or(s.thumb.clone())
                            .or(s.backdrop.clone())
                            .or(s.poster.clone()),
                        wide_art: None,
                        logo: s.logo.clone(),
                        meta: Some(format!("{} · {code}", s.title)),
                        progress: Some(n.resume.map_or(0.0, Entry::fraction)),
                        watched: false,
                        moving: s.unavailable || ep.unavailable,
                        removable: true,
                        marked: self.watchlist.contains(&self.key(&s.id)),
                    });
                }
            }
        }
        out
    }

    fn poster_cards<'a>(
        &self,
        items: impl Iterator<Item = &'a Item>,
        progress: &Progress,
    ) -> Vec<Card> {
        items
            .map(|i| Card {
                item: i.id.clone(),
                episode: None,
                title: i.title.clone(),
                sub: i.year.map(|y| y.to_string()),
                art: i.poster.clone(),
                wide_art: i.thumb.clone().or(i.backdrop.clone()),
                logo: None,
                meta: Some(crate::ui::browse::short_meta(i)),
                progress: (i.kind == Kind::Movie)
                    .then(|| {
                        progress
                            .get(&self.key(&i.id))
                            .filter(|e| e.in_progress())
                            .map(Entry::fraction)
                    })
                    .flatten(),
                watched: self.watched(i, progress),
                moving: i.unavailable,
                removable: false,
                marked: self.watchlist.contains(&self.key(&i.id)),
            })
            .collect()
    }

    fn status_of(&self, i: &Item, progress: &Progress) -> Filter {
        match i.kind {
            Kind::Movie => match progress.get(&self.key(&i.id)) {
                Some(e) if e.watched() => Filter::Watched,
                Some(e) if e.in_progress() => Filter::InProgress,
                _ => Filter::Unwatched,
            },
            Kind::Series => {
                let eps: Vec<Option<&Entry>> = i
                    .seasons
                    .iter()
                    .flat_map(|s| &s.episodes)
                    .map(|e| progress.get(&self.key(&e.id)))
                    .collect();
                if !eps.is_empty() && eps.iter().all(|e| e.is_some_and(Entry::watched)) {
                    Filter::Watched
                } else if eps.iter().any(|e| e.is_some_and(|e| e.pos > 30.0)) {
                    Filter::InProgress
                } else {
                    Filter::Unwatched
                }
            }
        }
    }

    /// Every movie or series, filtered and sorted.
    fn grid_page<'a>(
        &'a self,
        lib: &'a api::Library,
        kind: Kind,
        env: Env<'a>,
        w: f32,
    ) -> Element<'a, Msg> {
        let all = if kind == Kind::Movie {
            &lib.movies
        } else {
            &lib.series
        };
        let mut genres: Vec<String> = all.iter().flat_map(|i| i.genres.iter().cloned()).collect();
        genres.sort();
        genres.dedup();
        // a genre this list doesn't have counts as all of them
        let genre = self.genre.as_ref().filter(|g| genres.contains(g));
        let in_genre: Vec<&Item> = all
            .iter()
            .filter(|i| genre.is_none_or(|g| i.genres.contains(g)))
            .collect();
        let status: Vec<Filter> = in_genre
            .iter()
            .map(|i| self.status_of(i, env.progress))
            .collect();
        let count = |f: Filter| status.iter().filter(|s| **s == f).count();
        let mut items: Vec<&Item> = in_genre
            .iter()
            .zip(&status)
            .filter(|(_, s)| self.filter == Filter::All || **s == self.filter)
            .map(|(i, _)| *i)
            .collect();
        let desc = self.desc;
        match self.sort {
            // the library comes sorted by title
            Sort::Title if desc => items.reverse(),
            Sort::Title => {}
            Sort::Year => sort_by(&mut items, desc, |i| i.year),
            Sort::Added => sort_by(&mut items, desc, |i| i.added),
            Sort::Director => sort_by(&mut items, desc, |i| maker(i).map(str::to_lowercase)),
        }
        let maker_label = if kind == Kind::Movie {
            "Director"
        } else {
            "Creator"
        };

        // the filter strip on the left; on the right, from the edge:
        // genre, its label, direction, sort, its label
        let chips = widgets::segmented(
            [
                (Filter::All, "All", in_genre.len()),
                (Filter::InProgress, "In progress", count(Filter::InProgress)),
                (Filter::Unwatched, "Unwatched", count(Filter::Unwatched)),
                (Filter::Watched, "Watched", count(Filter::Watched)),
            ]
            .into_iter()
            .map(|(f, label, n)| (label.to_owned(), Some(n), self.filter == f, Msg::Filter(f)))
            .collect(),
        );
        let mut sorts = vec![
            SortOpt(Sort::Title, "A – Z"),
            SortOpt(Sort::Year, "Release year"),
        ];
        if all.iter().any(|i| i.added.is_some()) {
            sorts.push(SortOpt(Sort::Added, "Recently added"));
        }
        if all.iter().any(|i| maker(i).is_some()) {
            sorts.push(SortOpt(Sort::Director, maker_label));
        }
        let current = sorts.iter().find(|s| s.0 == self.sort).copied();
        let (dir_icon, dir_label) = if self.desc {
            (Icon::ArrowDown, "Descending")
        } else {
            (Icon::ArrowUp, "Ascending")
        };
        let mut controls = row![
            widgets::label("Sort", 11.0),
            picker(pick_list(sorts, current, Msg::Sort).width(170)),
            crate::iced_ui::chrome::tip_below(
                widgets::button_with(
                    widgets::Kind::Small,
                    dir_label,
                    Some(dir_icon),
                    Some(Msg::Desc)
                ),
                "Sort direction",
            ),
        ]
        .spacing(14)
        .align_y(Vertical::Center);
        if !genres.is_empty() {
            let mut opts = vec![ALL_GENRES.to_owned()];
            opts.extend(genres);
            let current = genre.cloned().unwrap_or_else(|| ALL_GENRES.to_owned());
            controls = controls.push(
                row![
                    widgets::label("Genre", 11.0),
                    space().width(10),
                    picker(pick_list(opts, Some(current), Msg::Genre).width(170)),
                ]
                .align_y(Vertical::Center),
            );
        }
        let head: Element<Msg> = if w < 1120.0 {
            column![chips, controls.wrap()].spacing(12).into()
        } else {
            row![chips, space::horizontal(), controls]
                .align_y(Vertical::Center)
                .into()
        };
        let head = container(head).width(Length::Fill).padding(
            Padding::default()
                .left(SIDE - 22.0)
                .right(SIDE - 22.0)
                .top(18.0)
                .bottom(36.0),
        );
        if items.is_empty() {
            return column![head, space().height(4), muted_center("Nothing here")].into();
        }
        let mut cards = self.poster_cards(items.iter().copied(), env.progress);
        if self.sort == Sort::Director {
            for (c, i) in cards.iter_mut().zip(&items) {
                c.sub = maker(i).map(str::to_owned);
            }
        }
        let salt = if kind == Kind::Movie {
            "movies"
        } else {
            "series"
        };
        column![
            head,
            cards::grid(env.images, &cards, w, self.hot_near(90.0), salt)
        ]
        .into()
    }

    fn search_page<'a>(
        &'a self,
        lib: &'a api::Library,
        search: &str,
        env: Env<'a>,
        w: f32,
    ) -> Element<'a, Msg> {
        let q = search.trim().to_lowercase();
        let hits: Vec<&Item> = lib
            .all()
            .filter(|i| {
                i.title.to_lowercase().contains(&q)
                    || i.genres.iter().any(|g| g.to_lowercase() == q)
                    || i.year.is_some_and(|y| y.to_string() == q)
                    || makers(i).any(|d| d.to_lowercase().contains(&q))
            })
            .collect();
        let mut people: Vec<&str> = hits
            .iter()
            .flat_map(|i| makers(i))
            .filter(|d| d.to_lowercase().contains(&q))
            .collect();
        people.sort_by_key(|d| d.to_lowercase());
        people.dedup();
        let mut page = column![row![
            mono(&format!("Results for “{}”", search.trim()), 13.0),
            mono(&hits.len().to_string(), 13.0).color(style::MUTED()),
        ]
        .spacing(10)
        .padding(Padding::default().left(SIDE).top(24.0))];
        if !people.is_empty() {
            let mut names = row![
                widgets::label("Directors & creators", 11.0),
                space().width(6)
            ]
            .spacing(10)
            .align_y(Vertical::Center);
            for d in people {
                names = names.push(widgets::button_with(
                    widgets::Kind::Secondary,
                    d,
                    None,
                    Some(Msg::Nav(View::Person(d.to_owned()))),
                ));
            }
            page = page.push(
                container(names.wrap())
                    .padding(Padding::default().left(SIDE).right(SIDE).top(10.0)),
            );
        }
        page = page.push(space().height(16));
        let none_here = hits.is_empty();
        if !none_here {
            let cards = self.poster_cards(hits.into_iter(), env.progress);
            page = page.push(cards::grid(
                env.images,
                &cards,
                w,
                self.hot_near(90.0),
                "search",
            ));
        }
        page.push(self.search_beyond(lib, env, w, none_here)).into()
    }
}

/// The pointer came over or left `key`. Moving left along a row, the card
/// entered reports before the one left does: that one mustn't clear it.
fn hover(slot: &mut Option<String>, key: String, over: bool) {
    if over {
        *slot = Some(key);
    } else if slot.as_ref() == Some(&key) {
        *slot = None;
    }
}

/// How long the app has run, for spinners.
fn spin_secs() -> f32 {
    static START: std::sync::OnceLock<Instant> = std::sync::OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f32()
}

pub(super) fn fill_gradient(angle: f32, from: Color, to: Color) -> container::Style {
    container::Style {
        background: Some(Background::Gradient(
            iced::gradient::Linear::new(iced::Radians(angle))
                .add_stop(0.0, from)
                .add_stop(1.0, to)
                .into(),
        )),
        ..container::Style::default()
    }
}

/// A gray line in the middle of the page ("Nothing here").
fn muted_center<'a>(t: &str) -> Element<'a, Msg> {
    container(mono(t, 12.0).color(style::MUTED()))
        .padding(Padding::default().top(40.0))
        .center_x(Length::Fill)
        .into()
}

/// A round avatar with the name's initial.
pub fn avatar<'a>(name: &str, r: f32) -> Element<'a, Msg> {
    let initial = name
        .chars()
        .next()
        .unwrap_or('?')
        .to_uppercase()
        .to_string();
    container(
        text(initial)
            .font(style::BLACK)
            .size(r * 1.05)
            .color(style::TEXT()),
    )
    .center_x(2.0 * r)
    .center_y(2.0 * r)
    .style(move |_| container::Style {
        background: Some(Background::Color(c(theme::pal().accent))),
        border: iced::border::rounded(r),
        ..container::Style::default()
    })
    .into()
}

/// A drop-down panel (menus).
pub(super) fn popup_style(_: &iced::Theme) -> container::Style {
    let p = theme::pal();
    container::Style {
        background: Some(Background::Color(c(p.surface))),
        border: Border {
            color: c(p.line_hi),
            width: 1.0,
            radius: 4.0.into(),
        },
        shadow: iced::Shadow {
            color: black(120),
            offset: iced::Vector::new(0.0, 4.0),
            blur_radius: 16.0,
        },
        text_color: Some(c(p.text)),
        ..container::Style::default()
    }
}

/// A menu's dividing line.
fn separator<'a>() -> Element<'a, Msg> {
    container(space())
        .width(Length::Fill)
        .height(1)
        .padding([0, 0])
        .style(|_| container::Style {
            background: Some(Background::Color(style::LINE())),
            ..container::Style::default()
        })
        .into()
}

/// A drop-down in the app's colors.
pub(super) fn picker<'a, T, L, V>(p: iced::widget::PickList<'a, T, L, V, Msg>) -> Element<'a, Msg>
where
    T: ToString + PartialEq + Clone + 'a,
    L: std::borrow::Borrow<[T]> + 'a,
    V: std::borrow::Borrow<T> + 'a,
{
    p.text_size(13)
        .padding([6, 10])
        .style(|_, s| {
            let p = theme::pal();
            let hot = matches!(
                s,
                pick_list::Status::Hovered | pick_list::Status::Opened { .. }
            );
            pick_list::Style {
                text_color: c(p.text),
                placeholder_color: c(p.muted),
                handle_color: c(p.muted),
                background: Background::Color(c(p.field)),
                border: Border {
                    color: if hot { c(p.line_hi) } else { c(p.line) },
                    width: 1.0,
                    radius: 3.0.into(),
                },
            }
        })
        .menu_style(|_| {
            let p = theme::pal();
            iced::overlay::menu::Style {
                background: Background::Color(c(p.surface)),
                border: Border {
                    color: c(p.line_hi),
                    width: 1.0,
                    radius: 3.0.into(),
                },
                text_color: c(p.text),
                selected_text_color: c(p.text),
                selected_background: Background::Color(c(p.surface_hi)),
                shadow: iced::Shadow::default(),
            }
        })
        .into()
}

/// The page's scrollbar: thin, in the theme's line color.
pub(super) fn scroll_style(_: &iced::Theme, s: scrollable::Status) -> scrollable::Style {
    let hot = matches!(
        s,
        scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. }
    );
    let rail = scrollable::Rail {
        background: None,
        border: Border::default(),
        scroller: scrollable::Scroller {
            background: Background::Color(if hot { style::MUTED() } else { style::LINE() }),
            border: iced::border::rounded(4),
        },
    };
    scrollable::Style {
        container: container::Style::default(),
        vertical_rail: rail,
        horizontal_rail: rail,
        gap: None,
        auto_scroll: scrollable::AutoScroll {
            background: Background::Color(black(200)),
            border: iced::border::rounded(20),
            shadow: iced::Shadow::default(),
            icon: Color::WHITE,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::{hover, View};

    #[test]
    fn menu_pages_come_in_from_their_side() {
        assert_eq!(View::Home.beside(&View::Series), Some(1.0));
        assert_eq!(View::Streaming.beside(&View::Movies), Some(-1.0));
        assert_eq!(View::Movies.beside(&View::Movies), None);
        assert_eq!(View::Home.beside(&View::Details("x".into())), None);
    }

    #[test]
    fn leaving_a_card_keeps_the_next_ones_hover() {
        let mut at = None;
        hover(&mut at, "b".into(), true);
        // moving left: "a" is entered before "b" is left
        hover(&mut at, "a".into(), true);
        hover(&mut at, "b".into(), false);
        assert_eq!(at.as_deref(), Some("a"));
        hover(&mut at, "a".into(), false);
        assert_eq!(at, None);
    }
}
