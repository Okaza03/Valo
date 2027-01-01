//! Posters and backdrops for the Iced UI: downloaded and decoded on worker
//! threads, kept as Iced image handles. Unpacked they are big (a card's is
//! about 0.7 MB, a backdrop's 3.7 MB), so cards only ask for what's on
//! screen (`library/art.rs`), and what left it goes once [`BUDGET`] is spent.
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use iced::futures::channel::mpsc as wake;
use iced::futures::{Stream, StreamExt};
use iced::widget::image::Handle;
use iced::Subscription;

use crate::api::Client;

const WORKERS: usize = 6;
/// Backdrops, banners and page posters are decoded this big at most …
const MAX_SIDE: u32 = 1280;
/// … and card art this big: enough for a card on a 2× display.
const CARD_SIDE: u32 = 512;
/// Downloaded art is kept on disk and used again for this long, as long as
/// the server itself lets browsers cache it.
const KEEP: Duration = Duration::from_secs(24 * 60 * 60);
/// Unpacked art kept in memory, in bytes. More only while it's all on screen.
const BUDGET: usize = 96 << 20;
/// Art drawn this recently is on screen: the library redraws every second.
const ON_SCREEN: Duration = Duration::from_secs(3);

/// Which copy of an image: card-sized or full. The same URL can be both,
/// a poster on a card and on the movie page, and each is kept apart.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Variant {
    Card,
    Full,
}

impl Variant {
    /// The copy to show `w`×`h` big.
    pub fn for_size(w: f32, h: f32) -> Self {
        if w.max(h) <= 320.0 {
            Variant::Card
        } else {
            Variant::Full
        }
    }

    fn max_side(self) -> u32 {
        match self {
            Variant::Card => CARD_SIDE,
            Variant::Full => MAX_SIDE,
        }
    }
}

type Key = (String, Variant);

enum State {
    Loading,
    /// … and when it was last drawn.
    Ready(Handle, (u32, u32), Instant),
    Failed,
}

type Done = (Key, Option<(u32, u32, Vec<u8>)>);

/// Images waiting for a worker, taken from the end. What a newer screen
/// asked for goes first (older asks may have scrolled away), and within one
/// screen, top to bottom and left to right: the order the view asks in.
#[derive(Default)]
struct Queue {
    urls: Mutex<Vec<Key>>,
    ready: Condvar,
}

impl Queue {
    /// Queue `key` just after everything asked for before `mark`, so the
    /// asks since then are taken in the order they came.
    fn insert(&self, mark: usize, key: Key) {
        let mut urls = self.urls.lock().unwrap();
        let at = mark.min(urls.len());
        urls.insert(at, key);
        self.ready.notify_one();
    }

    fn len(&self) -> usize {
        self.urls.lock().unwrap().len()
    }

    fn pop(&self) -> Key {
        let mut urls = self.urls.lock().unwrap();
        loop {
            if let Some(u) = urls.pop() {
                return u;
            }
            urls = self.ready.wait(urls).unwrap();
        }
    }
}

/// What's loaded and asked for, shared with the card widgets, which look
/// when they're drawn.
pub struct Cache {
    /// Views and widgets only borrow this: hence the cells.
    map: RefCell<HashMap<Key, State>>,
    /// Downloads not back yet: the app polls while there are any.
    waiting: Cell<usize>,
    req: Arc<Queue>,
    /// How much of the queue was there at the last poll: what's asked for
    /// since then goes on top of it, in order.
    mark: Cell<usize>,
    /// Tells the app that the first download started: drawing can't send
    /// it a message.
    started: wake::UnboundedSender<()>,
}

pub struct Images {
    cache: Rc<Cache>,
    done: Receiver<Done>,
    client: Arc<Mutex<Option<Client>>>,
    started: Started,
}

/// The listening end of `Cache::started`, taken by the subscription.
#[derive(Clone)]
struct Started(Arc<Mutex<Option<wake::UnboundedReceiver<()>>>>);

impl Hash for Started {
    fn hash<H: Hasher>(&self, h: &mut H) {
        "images".hash(h); // one per app
    }
}

impl Started {
    fn listen(&self) -> impl Stream<Item = ()> {
        let rx = self.0.lock().unwrap().take();
        iced::futures::stream::iter(rx).flatten()
    }
}

/// What to drop to get down to `budget` bytes: the longest unseen first, and
/// nothing seen within [`ON_SCREEN`], or it would be loaded again right away.
fn stale<K>(mut ready: Vec<(K, usize, Duration)>, budget: usize) -> Vec<K> {
    let mut total: usize = ready.iter().map(|r| r.1).sum();
    ready.sort_by_key(|r| std::cmp::Reverse(r.2));
    ready
        .into_iter()
        .take_while(|(_, size, unseen)| {
            let drop = total > budget && *unseen > ON_SCREEN;
            total -= size;
            drop
        })
        .map(|(k, ..)| k)
        .collect()
}

impl Cache {
    /// The image's `v` copy and its size if it's ready; starts loading it
    /// otherwise.
    pub fn get(&self, url: &str, v: Variant) -> Option<(Handle, (u32, u32))> {
        let mut map = self.map.borrow_mut();
        let key = (url.to_owned(), v);
        match map.get_mut(&key) {
            Some(State::Ready(h, size, seen)) => {
                *seen = Instant::now();
                Some((h.clone(), *size))
            }
            Some(_) => None,
            None => {
                map.insert(key.clone(), State::Loading);
                if self.waiting.replace(self.waiting.get() + 1) == 0 {
                    let _ = self.started.unbounded_send(());
                }
                self.req.insert(self.mark.get(), key);
                None
            }
        }
    }

    /// Whether [`Cache::get`] would find it, without asking for it.
    pub fn ready(&self, url: &str, v: Variant) -> bool {
        let map = self.map.borrow();
        matches!(map.get(&(url.to_owned(), v)), Some(State::Ready(..)))
    }

    /// One download less on its way.
    fn settled(&self) {
        self.waiting.set(self.waiting.get().saturating_sub(1));
    }
}

impl Images {
    pub fn new() -> Self {
        let req = Arc::new(Queue::default());
        let (done_tx, done) = mpsc::channel::<Done>();
        let client: Arc<Mutex<Option<Client>>> = Arc::default();
        for _ in 0..WORKERS {
            let (queue, tx, client) = (req.clone(), done_tx.clone(), client.clone());
            thread::spawn(move || loop {
                let key = queue.pop();
                let c = client.lock().unwrap().clone();
                let img = c.and_then(|c| load(&c, &key.0, key.1.max_side()));
                if tx.send((key, img)).is_err() {
                    return;
                }
            });
        }
        let (started, rx) = wake::unbounded();
        Self {
            cache: Rc::new(Cache {
                map: RefCell::default(),
                waiting: Cell::new(0),
                req,
                mark: Cell::new(0),
                started,
            }),
            done,
            client,
            started: Started(Arc::new(Mutex::new(Some(rx)))),
        }
    }

    /// Fires when downloads start, for the app to look at [`Images::busy`].
    pub fn started(&self) -> Subscription<()> {
        Subscription::run_with(self.started.clone(), Started::listen)
    }

    /// For a widget that asks for its art when it's drawn.
    pub fn cache(&self) -> Rc<Cache> {
        self.cache.clone()
    }

    /// Credentials for the server the images come from; clears the cache.
    pub fn set_client(&mut self, c: Option<Client>) {
        *self.client.lock().unwrap() = c;
        self.cache.map.borrow_mut().clear();
        self.cache.waiting.set(0);
    }

    /// See [`Cache::get`].
    pub fn get(&self, url: &str, v: Variant) -> Option<(Handle, (u32, u32))> {
        self.cache.get(url, v)
    }

    /// Its `v` copy couldn't be downloaded or decoded: show a stand-in.
    pub fn failed(&self, url: &str, v: Variant) -> bool {
        matches!(
            self.cache.map.borrow().get(&(url.to_owned(), v)),
            Some(State::Failed)
        )
    }

    /// Ask again for what couldn't be loaded, next time it's drawn.
    pub fn retry_failed(&self) {
        let mut map = self.cache.map.borrow_mut();
        map.retain(|_, s| !matches!(s, State::Failed));
    }

    /// Drop every copy of `url`, so it's downloaded again (after it changed
    /// on the server under the same address).
    pub fn forget(&self, url: &str) {
        let mut map = self.cache.map.borrow_mut();
        map.retain(|(u, _), state| {
            if u != url {
                return true;
            }
            if matches!(state, State::Loading) {
                self.cache.settled();
            }
            false
        });
        if let Some(f) = disk_path(url) {
            let _ = std::fs::remove_file(f);
        }
    }

    /// Downloads are on their way: poll for them.
    pub fn busy(&self) -> bool {
        self.cache.waiting.get() > 0
    }

    /// Take in the images that arrived. True when any did (redraw).
    pub fn poll(&mut self) -> bool {
        self.cache.mark.set(self.cache.req.len());
        let mut any = false;
        let mut map = self.cache.map.borrow_mut();
        while let Ok((key, img)) = self.done.try_recv() {
            let Some(slot) = map.get_mut(&key) else {
                continue; // the cache was cleared
            };
            *slot = match img {
                Some((w, h, rgba)) => {
                    State::Ready(Handle::from_rgba(w, h, rgba), (w, h), Instant::now())
                }
                None => State::Failed,
            };
            self.cache.settled();
            any = true;
        }
        let ready = map.iter().filter_map(|(k, s)| match s {
            State::Ready(_, (w, h), seen) => {
                Some((k.clone(), (w * h * 4) as usize, seen.elapsed()))
            }
            _ => None,
        });
        for k in stale(ready.collect(), BUDGET) {
            map.remove(&k);
        }
        any
    }
}

/// Where the downloaded art for `url` is kept between runs.
fn disk_path(url: &str) -> Option<PathBuf> {
    use sha2::{Digest, Sha256};
    #[cfg(windows)]
    let home = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let home = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")));
    let hash = Sha256::digest(url.as_bytes());
    let name: String = hash.iter().take(16).map(|b| format!("{b:02x}")).collect();
    Some(home?.join(crate::DATA_DIR).join("art").join(name))
}

/// The art's bytes: from disk when it was kept less than [`KEEP`] ago,
/// downloaded (and kept) otherwise, or an older copy when that fails.
fn bytes(c: &Client, url: &str) -> Option<Vec<u8>> {
    let path = disk_path(url);
    let kept = path.as_ref().and_then(|p| {
        let age = std::fs::metadata(p).ok()?.modified().ok()?;
        let fresh = SystemTime::now()
            .duration_since(age)
            .is_ok_and(|a| a < KEEP);
        Some((std::fs::read(p).ok()?, fresh))
    });
    if let Some((b, true)) = &kept {
        return Some(b.clone());
    }
    match c.fetch(url) {
        Ok(b) => {
            if let Some(p) = &path {
                let tmp = p.with_extension("part");
                let _ = p
                    .parent()
                    .map(std::fs::create_dir_all)
                    .transpose()
                    .and_then(|_| std::fs::write(&tmp, &b))
                    .and_then(|_| std::fs::rename(&tmp, p));
            }
            Some(b)
        }
        Err(e) => {
            eprintln!("image {url}: {e:#}");
            kept.map(|(b, _)| b)
        }
    }
}

fn load(c: &Client, url: &str, max_side: u32) -> Option<(u32, u32, Vec<u8>)> {
    let bytes = bytes(c, url)?;
    let img = image::load_from_memory(&bytes)
        .map_err(|e| {
            eprintln!("image {url}: {e}");
            // don't keep what can't be shown
            if let Some(p) = disk_path(url) {
                let _ = std::fs::remove_file(p);
            }
        })
        .ok()?;
    let img = if img.width() > max_side || img.height() > max_side {
        img.resize(max_side, max_side, image::imageops::FilterType::Triangle)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    Some((rgba.width(), rgba.height(), rgba.into_raw()))
}

#[cfg(test)]
mod tests {
    use super::{stale, Queue, Variant};
    use std::time::Duration;

    fn key(s: &str) -> (String, Variant) {
        (s.to_owned(), Variant::Card)
    }

    #[test]
    fn what_is_on_screen_now_loads_first_top_to_bottom() {
        let q = Queue::default();
        // a first screen asks for a, b, c in that order
        for k in ["a", "b", "c"] {
            q.insert(0, key(k));
        }
        assert_eq!(q.pop().0, "a");
        // scrolled on: the new screen's d, e go ahead of the old b, c
        let mark = q.len();
        for k in ["d", "e"] {
            q.insert(mark, key(k));
        }
        let order: Vec<String> = (0..4).map(|_| q.pop().0).collect();
        assert_eq!(order, ["d", "e", "b", "c"]);
    }

    #[test]
    fn art_that_left_the_screen_goes_oldest_first() {
        let s = Duration::from_secs;
        let art = vec![("a", 10, s(9)), ("on screen", 10, s(1)), ("b", 10, s(60))];
        assert!(stale(art.clone(), 30).is_empty());
        assert_eq!(stale(art.clone(), 25), ["b"]);
        assert_eq!(stale(art, 0), ["b", "a"]);
    }

    #[test]
    fn cards_get_the_small_copy_pages_the_full_one() {
        assert_eq!(Variant::for_size(150.0, 225.0), Variant::Card); // poster card
        assert_eq!(Variant::for_size(288.0, 162.0), Variant::Card); // Continue watching
        assert_eq!(Variant::for_size(220.0, 330.0), Variant::Full); // movie page poster
        assert_eq!(Variant::for_size(960.0, 560.0), Variant::Full); // banner
    }
}
