//! Admin › Upload: pick a movie or series folder on either disk, go into it
//! (or make a folder), and upload files there, or a whole folder from this
//! computer with its subfolders (a series with its seasons, say). Files go in chunks on a thread
//! of their own, so uploads carry on while the admin looks elsewhere; one that
//! stopped resumes when the same file is picked into the same folder again.
//! What's in the folders can also be renamed and deleted.
//! Nothing syncs by itself afterwards: the new titles show up once the admin
//! runs a sync from the dashboard.
use std::collections::HashSet;
use std::io::{Read, Seek, SeekFrom};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{bail, Result};
use iced::alignment::Vertical;
use iced::widget::{button, column, container, row, space, text, text_input, Column};
use iced::{Background, Border, Element, Length, Padding};

use super::super::details::gap;
use super::super::profile::Remote;
use super::super::{spin_secs, Msg as LMsg};
use super::ui::{self, caps, mono, panel};
use super::{
    danger_button, more_menu, needs_note, not_set_up, Cx, Done, JobFn, Msg as AMsg, Section,
};
use crate::api::{self, Chunk, Client, UploadFolders, UploadInfo, UploadRoot};
use crate::iced_ui::icon::{self, Icon};
use crate::iced_ui::style::{self, c};
use crate::iced_ui::widgets::Kind as Btn;
use crate::ui::browse::details::TEAL;
use crate::ui::theme::{CARD, ERROR, LINE, LINE_HI, OK, SURFACE_HI, WARN};

/// What can be uploaded (the server checks too).
const EXTENSIONS: [&str; 9] = [
    "mkv", "mp4", "avi", "mov", "srt", "vtt", "jpg", "jpeg", "png",
];
/// Folders listed before asking for a filter.
const SHOW: usize = 300;
/// A chunk when the server doesn't say, and the bounds of what it says.
const CHUNK: u64 = 8 << 20;
const CHUNK_MIN: u64 = 256 << 10;
const CHUNK_MAX: u64 = 64 << 20;
/// A chunk that fails (the connection dropped) is tried this many times.
const TRIES: u32 = 6;

#[derive(Clone, Debug)]
pub enum Msg {
    /// Show one of the server's movie or series folders (its id).
    Root(String),
    /// Go into a folder of the one shown.
    Open(String),
    /// Go back up to the breadcrumb `n` deep (0: the root).
    Up(usize),
    Filter(String),
    /// Open (`Some`) or close the new folder field, or type in it.
    NewFolder(Option<String>),
    MakeFolder,
    /// Open the name field of a file or folder in the one shown, or close it.
    Rename(Option<Edit>),
    RenameText(String),
    SaveName,
    /// Ask before deleting a file or folder in the one shown (its name).
    ConfirmDelete(Option<String>),
    Delete,
    /// Choose files to upload into the folder shown.
    Pick,
    /// Choose a folder to upload, with what's in it, into the folder shown.
    PickFolder,
    /// Stop an upload (its key).
    Cancel(u64),
    /// Take finished, failed and stopped uploads off the list.
    Clear,
    /// Delete an unfinished upload on the server (its id).
    Forget(String),
}

/// A file or folder getting a new name. A file's ending isn't up for editing.
#[derive(Clone, Debug, PartialEq)]
pub struct Edit {
    /// Its name now.
    name: String,
    text: String,
    /// ".mkv"; empty for a folder.
    ending: String,
}

impl Edit {
    fn new(name: &str, folder: bool) -> Self {
        let (text, ending) = match name.rfind('.') {
            Some(i) if !folder && i > 0 => name.split_at(i),
            _ => (name, ""),
        };
        Self {
            name: name.to_owned(),
            text: text.to_owned(),
            ending: ending.to_owned(),
        }
    }

    /// The new name, when there is one to save.
    fn result(&self) -> Option<String> {
        let text = self.text.trim();
        let new = format!("{text}{}", self.ending);
        (!text.is_empty() && new != self.name).then_some(new)
    }
}

/// A folder that has another name now: (root, old path, new path).
type Moved = (String, String, String);

#[derive(Clone, Debug, PartialEq)]
enum Stage {
    Waiting,
    Sending,
    /// All sent: the server is moving it into place.
    Finishing,
    Done,
    Failed(String),
    Stopped,
}

/// A file on the list.
struct Entry {
    key: u64,
    local: PathBuf,
    name: String,
    size: u64,
    root: String,
    path: String,
    /// The folders at the end of `path` that came with a picked folder: they
    /// are made on the server before the file goes, `path` being the rest.
    made: Vec<String>,
    /// "Disk 1 · Movies / Heat (1995)".
    dest: String,
    /// The server's id, once it started.
    id: Option<String>,
    sent: u64,
    /// Where this run started and when, for the speed.
    from: u64,
    began: Option<Instant>,
    stage: Stage,
    stop: bool,
}

/// The upload list, shared with the thread sending it.
#[derive(Default)]
struct Queue {
    files: Vec<Entry>,
    next_key: u64,
    /// The thread is going.
    running: bool,
    /// Counts finished batches, so the page lists the folders again.
    batches: u64,
    /// The rescan after the last batch, and whether it worked.
    note: Option<(String, bool)>,
}

#[derive(Default)]
pub struct State {
    folders: Remote<UploadFolders>,
    /// The root and folder (path parts) to show.
    root: Option<String>,
    path: Vec<String>,
    filter: String,
    new_folder: Option<String>,
    rename: Option<Edit>,
    confirm_delete: Option<String>,
    /// The folder shown got another name along with a file in it.
    moved: Arc<Mutex<Option<Moved>>>,
    unfinished: Remote<Vec<UploadInfo>>,
    queue: Arc<Mutex<Queue>>,
    /// The batch count last seen.
    batches: u64,
}

impl State {
    pub fn refresh(&mut self) {
        self.folders.retry();
        self.unfinished.retry();
    }

    pub fn missing(&self) -> bool {
        self.folders.missing
    }

    /// Uploads going or waiting, for the sidebar.
    pub fn active(&self) -> usize {
        let q = self.queue.lock().unwrap();
        q.files
            .iter()
            .filter(|e| matches!(e.stage, Stage::Waiting | Stage::Sending | Stage::Finishing))
            .count()
    }

    fn rel(&self) -> String {
        self.path.join("/")
    }

    /// A name in the folder shown, as a path in the root.
    fn inside(&self, name: &str) -> String {
        join(&self.rel(), name)
    }

    /// Whether files are on their way into the folder `path`, or one in it.
    fn receiving(&self, path: &str) -> bool {
        let q = self.queue.lock().unwrap();
        q.files.iter().any(|e| {
            matches!(e.stage, Stage::Waiting | Stage::Sending | Stage::Finishing)
                && Some(&e.root) == self.root.as_ref()
                && within(&join(&e.path, &e.made.join("/")), path)
        })
    }

    pub fn work(&mut self, client: &Client, login: &mut bool) {
        if let Some((root, from, to)) = self.moved.lock().unwrap().take() {
            if self.root.as_ref() == Some(&root) && self.rel() == from {
                self.path = to.split('/').map(str::to_owned).collect();
            }
        }
        let batches = self.queue.lock().unwrap().batches;
        if batches != self.batches {
            self.batches = batches;
            self.refresh();
        }
        if self.folders.poll(login) {
            // nothing picked yet: the first root
            if self.root.is_none() {
                let first = self.folders.data.as_ref().and_then(|f| f.roots.first());
                if let Some(r) = first {
                    self.root = Some(r.id.clone());
                }
            }
        }
        let want = (self.root.clone(), self.rel());
        let have = self
            .folders
            .data
            .as_ref()
            .map(|f| (f.root.clone(), f.path.clone()));
        let moved = have.is_some_and(|h| h != want) && self.folders.error.is_none();
        if self.folders.due() || (moved && !self.folders.loading()) {
            let c = client.clone();
            self.folders
                .load(move || c.admin_upload_folders(want.0.as_deref(), &want.1));
        }
        self.unfinished.poll(login);
        if self.unfinished.due() {
            let c = client.clone();
            self.unfinished.load(move || c.admin_uploads());
        }
    }

    fn root_info(&self) -> Option<&UploadRoot> {
        let f = self.folders.data.as_ref()?;
        f.roots.iter().find(|r| Some(&r.id) == self.root.as_ref())
    }

    fn label(&self, id: &str) -> String {
        self.folders
            .data
            .as_ref()
            .map_or_else(|| id.to_owned(), |f| f.label_by_id(id))
    }

    fn go(&mut self, root: Option<String>, path: Vec<String>) {
        self.root = root;
        self.path = path;
        self.filter.clear();
        self.new_folder = None;
        self.rename = None;
        self.confirm_delete = None;
        // a wrong place shouldn't stick
        self.folders.error = None;
    }

    pub fn update(&mut self, m: Msg, client: &Client) -> Option<JobFn> {
        match m {
            Msg::Root(id) => self.go(Some(id), Vec::new()),
            Msg::Open(name) => {
                let mut p = self.path.clone();
                p.push(name);
                self.go(self.root.clone(), p);
            }
            Msg::Up(n) => {
                let p = self.path[..n.min(self.path.len())].to_vec();
                self.go(self.root.clone(), p);
            }
            Msg::Filter(s) => self.filter = s,
            Msg::NewFolder(v) => self.new_folder = v,
            Msg::MakeFolder => {
                let name = self.new_folder.take()?.trim().to_owned();
                let root = self.root.clone()?;
                if name.is_empty() {
                    return None;
                }
                let rel = self.rel();
                return Some(Box::new(move |c: &Client| {
                    let path = c.admin_make_folder(&root, &rel, &name)?;
                    Ok(Done::msg(format!("Made the folder {path}.")))
                }));
            }
            Msg::Rename(e) => {
                self.rename = e;
                self.confirm_delete = None;
            }
            Msg::RenameText(s) => {
                if let Some(e) = &mut self.rename {
                    e.text = s;
                }
            }
            Msg::SaveName => {
                let new = self.rename.as_ref()?.result()?;
                let old = self.rename.take()?.name;
                let root = self.root.clone()?;
                let (dir, path) = (self.rel(), self.inside(&old));
                let moved = self.moved.clone();
                return Some(Box::new(move |c: &Client| {
                    let (now, note) = c.admin_rename_file(&root, &path, &new)?;
                    // a video's own folder can get a new name with it
                    let now_in = now.rsplit_once('/').map_or("", |(d, _)| d);
                    if now_in != dir {
                        *moved.lock().unwrap() = Some((root, dir, now_in.to_owned()));
                    }
                    let mut msg = format!("Renamed {old} to {new}.");
                    if let Some(n) = note {
                        msg = format!("{msg} {n}");
                    }
                    Ok(Done {
                        library: true,
                        ..Done::msg(msg)
                    })
                }));
            }
            Msg::ConfirmDelete(name) => {
                self.confirm_delete = name;
                self.rename = None;
            }
            Msg::Delete => {
                let name = self.confirm_delete.take()?;
                let root = self.root.clone()?;
                let path = self.inside(&name);
                return Some(Box::new(move |c: &Client| {
                    c.admin_delete_file(&root, &path)?;
                    Ok(Done {
                        library: true,
                        ..Done::msg(format!("Deleted {name}."))
                    })
                }));
            }
            Msg::Pick => self.pick(client),
            Msg::PickFolder => self.pick_folder(client),
            Msg::Cancel(key) => {
                let mut q = self.queue.lock().unwrap();
                if let Some(e) = q.files.iter_mut().find(|e| e.key == key) {
                    match e.stage {
                        Stage::Waiting => e.stage = Stage::Stopped,
                        Stage::Sending => e.stop = true,
                        _ => {}
                    }
                }
            }
            Msg::Clear => {
                let mut q = self.queue.lock().unwrap();
                q.files.retain(|e| {
                    matches!(e.stage, Stage::Waiting | Stage::Sending | Stage::Finishing)
                });
                q.note = None;
            }
            Msg::Forget(id) => {
                return Some(Box::new(move |c: &Client| {
                    c.admin_cancel_upload(&id)?;
                    Ok(Done::msg("Deleted the unfinished upload."))
                }));
            }
        }
        None
    }

    /// Ask for files and put them on the list, going to the folder shown.
    fn pick(&mut self, client: &Client) {
        if self.root_info().is_none() {
            return;
        }
        let Some(files) = rfd::FileDialog::new()
            .set_title("Upload to the server")
            .add_filter("Videos, subtitles and images", &EXTENSIONS)
            .pick_files()
        else {
            return;
        };
        let files = files.into_iter().map(|f| (f, Vec::new())).collect();
        self.enqueue(files, 0, client);
    }

    /// Ask for a folder and put everything in it that can be uploaded on the
    /// list, keeping its subfolders, into the folder shown.
    fn pick_folder(&mut self, client: &Client) {
        if self.root_info().is_none() {
            return;
        }
        let Some(dir) = rfd::FileDialog::new()
            .set_title("Upload a folder to the server")
            .pick_folder()
        else {
            return;
        };
        let Some(top) = dir.file_name().map(|n| n.to_string_lossy().into_owned()) else {
            return;
        };
        let mut files = Vec::new();
        let mut skipped = 0;
        walk(&dir, &mut vec![top], &mut files, &mut skipped);
        files.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
        if files.is_empty() {
            self.queue.lock().unwrap().note = Some((
                format!("Nothing in {} can be uploaded.", dir.display()),
                false,
            ));
            return;
        }
        self.enqueue(files, skipped, client);
    }

    /// Put `files` (each with the folders under the one shown it goes into)
    /// on the list and start sending; `skipped` files couldn't go.
    fn enqueue(&mut self, files: Vec<(PathBuf, Vec<String>)>, skipped: usize, client: &Client) {
        let Some(root) = self.root_info().cloned() else {
            return;
        };
        let rel = self.rel();
        let label = self.label(&root.id);
        let mut q = self.queue.lock().unwrap();
        for (local, made) in files {
            let Some(name) = local.file_name().map(|n| n.to_string_lossy().into_owned()) else {
                continue;
            };
            let size = std::fs::metadata(&local).map(|m| m.len()).unwrap_or(0);
            let key = q.next_key;
            q.next_key += 1;
            let stage = if size == 0 {
                Stage::Failed("the file is empty".into())
            } else {
                Stage::Waiting
            };
            let sub = made.join("/");
            let full = join(&rel, &sub);
            let dest = if full.is_empty() {
                label.clone()
            } else {
                format!("{label} / {full}")
            };
            q.files.push(Entry {
                key,
                local,
                name,
                size,
                root: root.id.clone(),
                path: rel.clone(),
                made,
                dest,
                id: None,
                sent: 0,
                from: 0,
                began: None,
                stage,
                stop: false,
            });
        }
        if skipped > 0 {
            q.note = Some((
                format!(
                    "Left out {skipped} file{} that can't be uploaded (only videos, \
                     subtitles and images can).",
                    if skipped == 1 { "" } else { "s" }
                ),
                false,
            ));
        }
        if !q.running && q.files.iter().any(|e| e.stage == Stage::Waiting) {
            q.running = true;
            if skipped == 0 {
                q.note = None;
            }
            let (queue, c) = (self.queue.clone(), client.clone());
            std::thread::spawn(move || send_all(&queue, &c));
        }
    }

    pub fn view<'a>(&'a self, cx: &Cx<'a>, w: f32) -> Element<'a, LMsg> {
        if self.folders.missing {
            return not_set_up(Section::Upload, &cx.client.info.name);
        }
        let pw = w - 36.0; // inside a panel
        let mut col: Column<'a, LMsg> = column![];
        let q = self.queue.lock().unwrap();
        if !q.files.is_empty() || q.note.is_some() {
            col = col.push(queue_panel(&q, pw)).push(gap(16.0));
        }
        let ours: HashSet<String> = q.files.iter().filter_map(|e| e.id.clone()).collect();
        drop(q);
        col = col.push(self.folder_panel(cx, pw)).push(gap(16.0));
        let left: Vec<&UploadInfo> = self
            .unfinished
            .data
            .iter()
            .flatten()
            .filter(|u| !ours.contains(&u.id))
            .collect();
        if !left.is_empty() {
            col = col.push(unfinished_panel(left, |id| self.label(id), cx.busy));
        }
        col.into()
    }

    fn folder_panel<'a>(&'a self, cx: &Cx<'a>, w: f32) -> Element<'a, LMsg> {
        let mut col: Column<'a, LMsg> = column![caps("Where to", c(TEAL())), gap(8.0)];
        let Some(f) = self.folders.data.as_ref() else {
            if let Some(e) = &self.folders.error {
                return panel(col.push(error(format!("Couldn't load the folders: {e}"))));
            }
            return panel(col.push(icon::spinner(spin_secs(), style::MUTED(), 18.0)));
        };
        if f.roots.is_empty() {
            return panel(col.push(muted(
                "The server has no movie or series folder (MOVIES_DIR, SERIES_DIR).",
            )));
        }
        col = col.push(root_cards(&f.roots, self.root.as_deref(), w));
        let Some(root) = self.root_info() else {
            return panel(col);
        };
        let mut about = format!("On the server: {}", root.path);
        if root.total_bytes > 0 {
            about = format!(
                "{about}  ·  {} of {} free",
                size(root.free_bytes),
                size(root.total_bytes)
            );
        }
        col = col
            .push(gap(8.0))
            .push(mono(&about, 11.5).color(style::MUTED()));
        if !root.writable {
            col = col.push(gap(4.0)).push(
                text("The server can't write in this folder (its permissions).")
                    .size(13)
                    .color(c(WARN())),
            );
        }
        col = col.push(gap(14.0)).push(self.crumbs(root)).push(gap(10.0));

        // the actions, for the folder shown
        let here = f.root.as_ref() == self.root.as_ref() && f.path == self.rel();
        let can = here && root.writable && !cx.busy;
        let mut actions = row![ui::button_with(
            Btn::Primary,
            "Upload files here…",
            Some(Icon::Upload),
            can.then(|| send(Msg::Pick)),
        )]
        .push(ui::button_with(
            Btn::Small,
            "Upload a folder…",
            Some(Icon::Folder),
            can.then(|| send(Msg::PickFolder)),
        ))
        .spacing(10)
        .align_y(Vertical::Center);
        match &self.new_folder {
            None => {
                actions = actions.push(ui::button_with(
                    Btn::Small,
                    "New folder",
                    Some(Icon::Folder),
                    can.then(|| send(Msg::NewFolder(Some(String::new())))),
                ));
            }
            Some(name) => {
                let ok = can && !name.trim().is_empty();
                actions = actions
                    .push(
                        container(
                            text_input(new_folder_hint(root, self.path.len()), name)
                                .on_input(|s| send(Msg::NewFolder(Some(s))))
                                .on_submit_maybe(ok.then(|| send(Msg::MakeFolder)))
                                .size(14)
                                .padding([7, 10])
                                .style(super::super::profile::field_style),
                        )
                        .width(280),
                    )
                    .push(ui::button_with(
                        Btn::Small,
                        "Make it",
                        None,
                        ok.then(|| send(Msg::MakeFolder)),
                    ))
                    .push(ui::button_with(
                        Btn::Small,
                        "Cancel",
                        None,
                        Some(send(Msg::NewFolder(None))),
                    ));
            }
        }
        col = col.push(actions).push(gap(12.0));

        if let Some(e) = &self.folders.error {
            return panel(col.push(error(format!("Couldn't open the folder: {e}"))));
        }
        if !here {
            return panel(col.push(icon::spinner(spin_secs(), style::MUTED(), 16.0)));
        }
        if f.folders.len() > 12 {
            col = col
                .push(
                    container(
                        text_input("Filter folders", &self.filter)
                            .on_input(|s| send(Msg::Filter(s)))
                            .size(14)
                            .padding([7, 10])
                            .style(super::super::profile::field_style),
                    )
                    .max_width(360),
                )
                .push(gap(8.0));
        }
        let q = self.filter.trim().to_lowercase();
        let hits: Vec<_> = f
            .folders
            .iter()
            .filter(|d| q.is_empty() || d.name.to_lowercase().contains(&q))
            .collect();
        if f.folders.is_empty() && f.files.is_empty() {
            col = col.push(muted("This folder is empty."));
        }
        for d in hits.iter().take(SHOW) {
            col = col.push(self.item(cx, folder_row(&d.name), &d.name, true, f, w));
        }
        if hits.len() > SHOW {
            col = col.push(muted_owned(format!(
                "and {} more folders; filter to find them",
                hits.len() - SHOW
            )));
        }
        if !q.is_empty() && hits.is_empty() {
            col = col.push(muted("No folder here matches."));
        }
        for file in f.files.iter().take(SHOW) {
            let line = container(
                row![
                    text(file.name.clone())
                        .size(13.5)
                        .color(style::MUTED())
                        .width(Length::Fill),
                    mono(&size(file.size), 11.5).color(style::MUTED()),
                ]
                .spacing(12)
                .align_y(Vertical::Center),
            )
            .padding(Padding::default().left(26.0).top(3.0).bottom(3.0))
            .width(Length::Fill)
            .into();
            col = col.push(self.item(cx, line, &file.name, false, f, w));
        }
        if !f.manage && !(f.folders.is_empty() && f.files.is_empty()) {
            col = col.push(gap(10.0)).push(needs_note(
                "Renaming and deleting files here needs a newer version of the server.",
                Section::Upload,
            ));
        }
        panel(col)
    }

    /// A file's or folder's line with its "⋮" menu, and under it the new name
    /// or the question before deleting.
    fn item<'a>(
        &'a self,
        cx: &Cx<'a>,
        line: Element<'a, LMsg>,
        name: &str,
        folder: bool,
        f: &UploadFolders,
        w: f32,
    ) -> Element<'a, LMsg> {
        let writable = self.root_info().is_some_and(|r| r.writable);
        if !f.manage || !writable {
            return container(line).width(w).into();
        }
        // uploads find their folder by its name; a video can take its folder along
        let receiving = if folder {
            self.receiving(&self.inside(name))
        } else {
            self.receiving(&self.rel())
        };
        let busy = cx.busy || receiving;
        let key = format!("file:{name}");
        let menu = more_menu(
            key.clone(),
            cx.menu == Some(key.as_str()),
            vec![
                ("Rename", send(Msg::Rename(Some(Edit::new(name, folder))))),
                ("Delete…", send(Msg::ConfirmDelete(Some(name.to_owned())))),
            ],
            busy,
        );
        let mut col = column![row![container(line).width(Length::Fill), menu]
            .spacing(8)
            .padding([2, 0])
            .align_y(Vertical::Center)]
        .width(w);
        if let Some(e) = self.rename.as_ref().filter(|e| e.name == name) {
            let ok = !busy && e.result().is_some();
            let mut field = row![container(
                text_input("New name", &e.text)
                    .on_input(|s| send(Msg::RenameText(s)))
                    .on_submit_maybe(ok.then(|| send(Msg::SaveName)))
                    .size(14)
                    .padding([7, 10])
                    .style(super::super::profile::field_style),
            )
            .width(Length::Fill)]
            .spacing(8)
            .align_y(Vertical::Center);
            if !e.ending.is_empty() {
                field = field.push(text(e.ending.clone()).size(14).color(style::MUTED()));
            }
            field = field
                .push(ui::button_with(
                    Btn::Small,
                    "Save name",
                    None,
                    ok.then(|| send(Msg::SaveName)),
                ))
                .push(ui::button_with(
                    Btn::Small,
                    "Cancel",
                    None,
                    Some(send(Msg::Rename(None))),
                ));
            col = col.push(under(field));
        }
        if self.confirm_delete.as_deref() == Some(name) {
            let what = if folder {
                format!("Delete {name} and everything in it from the server? This can't be undone.")
            } else {
                format!("Delete {name} from the server? This can't be undone.")
            };
            col = col.push(under(
                column![
                    text(what).size(14),
                    row![
                        danger_button("Delete", (!busy).then(|| send(Msg::Delete))),
                        ui::button_with(
                            Btn::Small,
                            "Cancel",
                            None,
                            Some(send(Msg::ConfirmDelete(None)))
                        ),
                    ]
                    .spacing(10),
                ]
                .spacing(8),
            ));
        }
        col.into()
    }

    /// "Disk 1 · Movies / Heat (1995) / Subs", each part a way back up.
    fn crumbs<'a>(&'a self, root: &UploadRoot) -> Element<'a, LMsg> {
        let mut r = row![crumb(self.label(&root.id), !self.path.is_empty(), 0)]
            .spacing(6)
            .align_y(Vertical::Center);
        for (i, part) in self.path.iter().enumerate() {
            let last = i + 1 == self.path.len();
            r = r.push(text("/").size(14).color(style::MUTED())).push(crumb(
                part.clone(),
                !last,
                i + 1,
            ));
        }
        r.wrap().into()
    }
}

fn send(m: Msg) -> LMsg {
    LMsg::Admin(AMsg::Upload(m))
}

/// "Dark" and "Season 01" -> "Dark/Season 01"; either can be empty.
fn join(dir: &str, name: &str) -> String {
    match (dir, name) {
        ("", p) | (p, "") => p.to_owned(),
        _ => format!("{dir}/{name}"),
    }
}

/// Whether `path` is the folder `dir` or in it.
fn within(path: &str, dir: &str) -> bool {
    dir.is_empty()
        || path
            .strip_prefix(dir)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// What a line's menu opens, lined up with its name.
fn under<'a>(content: impl Into<Element<'a, LMsg>>) -> Element<'a, LMsg> {
    container(content)
        .padding(Padding::default().left(26.0).top(4.0).bottom(12.0))
        .into()
}

fn muted<'a>(t: &'static str) -> Element<'a, LMsg> {
    text(t).size(14).color(style::MUTED()).into()
}

fn muted_owned<'a>(t: String) -> Element<'a, LMsg> {
    text(t).size(13).color(style::MUTED()).into()
}

fn error<'a>(t: String) -> Element<'a, LMsg> {
    text(t).size(14).color(style::ERROR()).into()
}

/// What to call a new folder here, as the library expects it.
fn new_folder_hint(root: &UploadRoot, depth: usize) -> &'static str {
    match (root.kind.as_str(), depth) {
        ("series", 0) => "Show name, e.g. Dark",
        ("series", 1) => "Season 01",
        (_, 0) => "Title.Year, e.g. Heat.1995",
        _ => "Folder name",
    }
}

/// 2090000000 -> "2.09 GB", 4.2e12 -> "4.20 TB".
fn size(n: u64) -> String {
    if n as f64 >= 1e12 {
        format!("{:.2} TB", n as f64 / 1e12)
    } else {
        crate::ui::browse::details::bytes(n)
    }
}

/// "12.4 MB/s".
fn speed(bytes: u64, secs: f64) -> Option<String> {
    (secs >= 1.0 && bytes > 0).then(|| format!("{:.1} MB/s", bytes as f64 / secs / 1e6))
}

/// "3 min left".
fn left(bytes: u64, rate: f64) -> String {
    let s = (bytes as f64 / rate.max(1.0)) as u64;
    match s {
        s if s < 60 => format!("{s} s left"),
        s if s < 3600 => format!("{} min left", s / 60 + 1),
        s => format!("{} h {} min left", s / 3600, s % 3600 / 60),
    }
}

/// The roots side by side, each with its free space: one is shown.
fn root_cards<'a>(roots: &[UploadRoot], on: Option<&str>, w: f32) -> Element<'a, LMsg> {
    const GAP: f32 = 10.0;
    let per = roots.len().clamp(1, 4);
    // a little short of `w`: rounding and borders mustn't wrap the last one
    let cw = ((w - 12.0 - GAP * (per as f32 - 1.0)) / per as f32).floor();
    let mut r = row![].spacing(GAP);
    for root in roots {
        let sel = on == Some(root.id.as_str());
        let used = if root.total_bytes > 0 {
            1.0 - root.free_bytes as f32 / root.total_bytes as f32
        } else {
            0.0
        };
        let mut body = column![
            text(root.label()).size(14.5),
            text(format!("{} free", size(root.free_bytes)))
                .size(12.5)
                .color(style::MUTED()),
        ]
        .spacing(4);
        if root.total_bytes > 0 {
            body = body.push(space().height(4)).push(fill_bar(used, cw - 28.0));
        }
        r = r.push(
            button(body)
                .width(cw)
                .padding([10, 14])
                .style(move |_, s| {
                    let hot = matches!(s, button::Status::Hovered);
                    button::Style {
                        background: Some(Background::Color(c(if sel || hot {
                            SURFACE_HI()
                        } else {
                            CARD()
                        }))),
                        text_color: style::TEXT(),
                        border: Border {
                            color: if sel {
                                ui::accent()
                            } else if hot {
                                c(LINE_HI())
                            } else {
                                c(LINE())
                            },
                            width: if sel { 1.5 } else { 1.0 },
                            radius: 8.0.into(),
                        },
                        ..button::Style::default()
                    }
                })
                .on_press(send(Msg::Root(root.id.clone()))),
        );
    }
    r.wrap().vertical_spacing(GAP).into()
}

/// How full a disk is: a thin bar, red past 90 %.
fn fill_bar<'a>(f: f32, w: f32) -> Element<'a, LMsg> {
    let tone = if f > 0.9 { c(ERROR()) } else { ui::accent() };
    container(
        container(space())
            .width((w * f.clamp(0.0, 1.0)).max(2.0))
            .height(4)
            .style(move |_| container::Style {
                background: Some(Background::Color(tone)),
                border: iced::border::rounded(2),
                ..container::Style::default()
            }),
    )
    .width(w)
    .height(4)
    .style(|_| container::Style {
        background: Some(Background::Color(c(LINE()))),
        border: iced::border::rounded(2),
        ..container::Style::default()
    })
    .into()
}

fn crumb<'a>(t: String, active: bool, depth: usize) -> Element<'a, LMsg> {
    let b = button(text(t).size(14))
        .padding(0)
        .style(move |_, s| button::Style {
            text_color: if !active {
                style::TEXT()
            } else if matches!(s, button::Status::Hovered) {
                ui::accent()
            } else {
                style::MUTED()
            },
            ..button::Style::default()
        });
    if active {
        b.on_press(send(Msg::Up(depth))).into()
    } else {
        b.into()
    }
}

/// A folder to go into.
fn folder_row<'a>(name: &str) -> Element<'a, LMsg> {
    button(
        row![
            icon::icon(Icon::Folder, style::MUTED(), 15.0),
            text(name.to_owned()).size(14),
        ]
        .spacing(10)
        .align_y(Vertical::Center),
    )
    .width(Length::Fill)
    .padding([5, 4])
    .style(|_, s| button::Style {
        text_color: if matches!(s, button::Status::Hovered) {
            ui::accent()
        } else {
            style::TEXT()
        },
        ..button::Style::default()
    })
    .on_press(send(Msg::Open(name.to_owned())))
    .into()
}

/// The files on their way, and how far each got.
fn queue_panel<'a>(q: &Queue, w: f32) -> Element<'a, LMsg> {
    let going = q
        .files
        .iter()
        .filter(|e| matches!(e.stage, Stage::Waiting | Stage::Sending | Stage::Finishing))
        .count();
    let mut head = row![caps("Uploads", c(TEAL())), space::horizontal()]
        .spacing(10)
        .align_y(Vertical::Center);
    if q.files.len() > going {
        head = head.push(ui::button_with(
            Btn::Small,
            "Clear finished",
            None,
            Some(send(Msg::Clear)),
        ));
    }
    let mut col: Column<'a, LMsg> = column![head, gap(8.0)];
    if going > 0 {
        col = col
            .push(
                text(
                    "Keep Valo open until these are done. If it closes, pick the same \
                     file into the same folder again and it carries on where it stopped.",
                )
                .size(12.5)
                .color(style::MUTED()),
            )
            .push(gap(10.0));
    }
    for e in &q.files {
        col = col.push(entry_row(e, w)).push(gap(10.0));
    }
    if q.running && going == 0 {
        col = col.push(
            row![
                icon::spinner(spin_secs(), style::MUTED(), 14.0),
                text("Adding the new files to the library…").size(13),
            ]
            .spacing(8)
            .align_y(Vertical::Center),
        );
    }
    if let Some((msg, ok)) = &q.note {
        col = col.push(
            text(msg.clone())
                .size(13)
                .color(if *ok { c(OK()) } else { c(ERROR()) }),
        );
    }
    panel(col)
}

fn entry_row<'a>(e: &Entry, w: f32) -> Element<'a, LMsg> {
    let f = if e.size > 0 {
        e.sent as f32 / e.size as f32
    } else {
        0.0
    };
    let mut value = format!("{} of {}", size(e.sent), size(e.size));
    let (status, tone): (String, _) = match &e.stage {
        Stage::Waiting => ("Waiting".into(), style::MUTED()),
        Stage::Sending => {
            let secs = e.began.map_or(0.0, |t| t.elapsed().as_secs_f64());
            let done = e.sent.saturating_sub(e.from);
            if let Some(s) = speed(done, secs) {
                value = format!(
                    "{value}  ·  {s}  ·  {}",
                    left(e.size - e.sent, done as f64 / secs)
                );
            }
            if e.stop {
                ("Stopping…".into(), style::MUTED())
            } else if e.from > 0 && done == 0 {
                (format!("Carrying on from {}", size(e.from)), style::MUTED())
            } else {
                ("Uploading".into(), style::TEXT())
            }
        }
        Stage::Finishing => ("Moving it into place…".into(), style::MUTED()),
        Stage::Done => ("Done".into(), c(OK())),
        Stage::Failed(why) => (format!("Failed: {why}"), c(ERROR())),
        Stage::Stopped => ("Stopped".into(), style::MUTED()),
    };
    let mut top = row![
        column![
            text(e.name.clone()).size(14),
            mono(&format!("→ {}", e.dest), 11.0).color(style::MUTED()),
        ]
        .spacing(2)
        .width(Length::Fill),
        text(status).size(12.5).color(tone),
    ]
    .spacing(12)
    .align_y(Vertical::Center);
    let stoppable = matches!(e.stage, Stage::Waiting | Stage::Sending) && !e.stop;
    if stoppable {
        top = top.push(ui::button_with(
            Btn::Small,
            "Stop",
            None,
            Some(send(Msg::Cancel(e.key))),
        ));
    }
    let mut col = column![top].spacing(6).width(w);
    if matches!(e.stage, Stage::Sending | Stage::Finishing)
        || (e.sent > 0 && e.stage != Stage::Done)
    {
        col = col.push(ui::bar("", value, f, w));
    }
    col.into()
}

/// Uploads the server still has half of, from earlier.
fn unfinished_panel<'a>(
    list: Vec<&'a UploadInfo>,
    label: impl Fn(&str) -> String,
    busy: bool,
) -> Element<'a, LMsg> {
    let mut col: Column<'a, LMsg> = column![
        caps(
            &format!("Unfinished on the server · {}", list.len()),
            c(WARN())
        ),
        gap(6.0),
        text(
            "To carry on with one, pick the same file into the same folder. \
             Delete removes what arrived.",
        )
        .size(12.5)
        .color(style::MUTED()),
        gap(10.0),
    ];
    for u in list {
        let root = label(&u.root);
        let dest = if u.path.is_empty() {
            root
        } else {
            format!("{root} / {}", u.path)
        };
        let mut when = String::new();
        if let Some(t) = api::iso_unix(&u.started_at) {
            when = format!(" · started {}", crate::ui::browse::people::ago(t));
        }
        col = col.push(
            row![
                column![
                    text(u.filename.clone()).size(14),
                    mono(
                        &format!(
                            "→ {dest} · {} of {} · by {}{when}",
                            size(u.offset),
                            size(u.size),
                            u.by
                        ),
                        11.0
                    )
                    .color(style::MUTED()),
                ]
                .spacing(2)
                .width(Length::Fill),
                ui::danger("Delete", (!busy).then(|| send(Msg::Forget(u.id.clone())))),
            ]
            .spacing(12)
            .align_y(Vertical::Center),
        );
        col = col.push(gap(8.0));
    }
    panel(col)
}

// ── The thread sending the files ─────────────────────────────────────────

/// Send every waiting file, one at a time, then have the server rescan.
/// Files added meanwhile are sent too.
/// The files under `dir` that can be uploaded, each with its folders (`at`,
/// starting with the picked folder's name); hidden files and folders are
/// left out, and other files counted in `skipped`.
fn walk(
    dir: &std::path::Path,
    at: &mut Vec<String>,
    files: &mut Vec<(PathBuf, Vec<String>)>,
    skipped: &mut usize,
) {
    let Ok(list) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in list.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') {
            continue;
        }
        let path = entry.path();
        // follows links, like the file picker
        let Ok(meta) = std::fs::metadata(&path) else {
            continue;
        };
        if meta.is_dir() {
            at.push(name);
            walk(&path, at, files, skipped);
            at.pop();
        } else if uploadable(&name) {
            files.push((path, at.clone()));
        } else {
            *skipped += 1;
        }
    }
}

fn uploadable(name: &str) -> bool {
    std::path::Path::new(name)
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| EXTENSIONS.contains(&e.to_ascii_lowercase().as_str()))
}

fn send_all(queue: &Arc<Mutex<Queue>>, c: &Client) {
    // the folders made on the server this run: (root, path)
    let mut made = HashSet::new();
    loop {
        let mut sent = 0;
        loop {
            let key = {
                let mut q = queue.lock().unwrap();
                let Some(e) = q.files.iter_mut().find(|e| e.stage == Stage::Waiting) else {
                    break;
                };
                e.stage = Stage::Sending;
                e.key
            };
            let outcome = send_one(queue, c, key, &mut made);
            let mut q = queue.lock().unwrap();
            let Some(e) = q.files.iter_mut().find(|e| e.key == key) else {
                continue;
            };
            e.stage = match outcome {
                Ok(true) => {
                    sent += 1;
                    e.sent = e.size;
                    Stage::Done
                }
                Ok(false) => Stage::Stopped,
                Err(err) if err.is::<api::Unauthorized>() => {
                    Stage::Failed("signed out; sign in again and pick it again".into())
                }
                Err(err) => Stage::Failed(format!("{err:#}")),
            };
        }
        let note = (sent > 0).then(|| {
            (
                format!(
                    "Uploaded {sent} file{}. They show up in the library after a sync: \
                     run Rescan library or a sync on the dashboard when you're ready.",
                    if sent == 1 { "" } else { "s" }
                ),
                true,
            )
        });
        let mut q = queue.lock().unwrap();
        if note.is_some() {
            q.note = note;
        }
        // picked meanwhile: go on
        if q.files.iter().any(|e| e.stage == Stage::Waiting) {
            continue;
        }
        q.running = false;
        q.batches += 1;
        return;
    }
}

/// Send one file; false when it was stopped.
fn send_one(
    queue: &Arc<Mutex<Queue>>,
    c: &Client,
    key: u64,
    made: &mut HashSet<(String, String)>,
) -> Result<bool> {
    let (local, root, mut path, name, size, folders) = {
        let q = queue.lock().unwrap();
        let Some(e) = q.files.iter().find(|e| e.key == key) else {
            return Ok(false);
        };
        (
            e.local.clone(),
            e.root.clone(),
            e.path.clone(),
            e.name.clone(),
            e.size,
            e.made.clone(),
        )
    };
    // the picked folder's folders, one level at a time
    for f in folders {
        let inside = if path.is_empty() {
            f.clone()
        } else {
            format!("{path}/{f}")
        };
        if !made.contains(&(root.clone(), inside.clone())) {
            c.admin_ensure_folder(&root, &path, &f)?;
            made.insert((root.clone(), inside.clone()));
        }
        path = inside;
    }
    let info = c.admin_start_upload(&root, &path, &name, size)?;
    let mut off = info.offset;
    update(queue, key, |e| {
        e.id = Some(info.id.clone());
        e.sent = off;
        e.from = off;
        e.began = Some(Instant::now());
    });
    let chunk = match info.chunk_size {
        0 => CHUNK,
        n => n.clamp(CHUNK_MIN, CHUNK_MAX),
    };
    let mut file = std::fs::File::open(&local)?;
    if file.metadata()?.len() != size {
        bail!("the file changed since it was picked");
    }
    let mut buf = vec![0u8; chunk as usize];
    let mut tries = 0;
    while off < size {
        if stopping(queue, key) {
            let _ = c.admin_cancel_upload(&info.id);
            return Ok(false);
        }
        let n = chunk.min(size - off) as usize;
        file.seek(SeekFrom::Start(off))?;
        file.read_exact(&mut buf[..n])?;
        match c.admin_upload_chunk(&info.id, off, &buf[..n]) {
            Ok(Chunk::Moved(o)) if o == off || o > size => {
                bail!("the server and the app disagree on how much arrived")
            }
            Ok(Chunk::Taken(o) | Chunk::Moved(o)) => {
                off = o;
                tries = 0;
                update(queue, key, |e| e.sent = off);
            }
            Err(e) if e.is::<api::Unauthorized>() => return Err(e),
            Err(e) => {
                tries += 1;
                if tries >= TRIES {
                    return Err(e);
                }
                // the connection dropped: wait, then try again (a chunk
                // that did arrive comes back as Moved)
                std::thread::sleep(Duration::from_secs(1 << tries.min(5)));
            }
        }
    }
    if stopping(queue, key) {
        let _ = c.admin_cancel_upload(&info.id);
        return Ok(false);
    }
    update(queue, key, |e| e.stage = Stage::Finishing);
    c.admin_finish_upload(&info.id)?;
    Ok(true)
}

fn update(queue: &Arc<Mutex<Queue>>, key: u64, f: impl FnOnce(&mut Entry)) {
    let mut q = queue.lock().unwrap();
    if let Some(e) = q.files.iter_mut().find(|e| e.key == key) {
        f(e);
    }
}

fn stopping(queue: &Arc<Mutex<Queue>>, key: u64) -> bool {
    let q = queue.lock().unwrap();
    q.files.iter().find(|e| e.key == key).is_none_or(|e| e.stop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels() {
        assert_eq!(size(4_200_000_000_000), "4.20 TB");
        assert_eq!(size(2_090_000_000), "2.09 GB");
        assert_eq!(speed(25_000_000, 2.0).as_deref(), Some("12.5 MB/s"));
        assert_eq!(speed(25_000_000, 0.5), None);
        assert_eq!(left(30_000_000, 1_000_000.0), "30 s left");
        assert_eq!(left(600_000_000, 1_000_000.0), "11 min left");
        assert_eq!(left(7_200_000_000, 1_000_000.0), "2 h 0 min left");
    }

    #[test]
    fn new_names() {
        let mut e = Edit::new("Heat.1995.mkv", false);
        assert_eq!((e.text.as_str(), e.ending.as_str()), ("Heat.1995", ".mkv"));
        assert_eq!(e.result(), None, "nothing changed");
        e.text = " Heat (1995) ".into();
        assert_eq!(e.result().as_deref(), Some("Heat (1995).mkv"));
        e.text = "  ".into();
        assert_eq!(e.result(), None);
        // a folder's dots aren't an ending
        assert_eq!(Edit::new("Heat.1995", true).ending, "");
        assert_eq!(Edit::new("README", false).text, "README");
    }

    #[test]
    fn paths() {
        assert_eq!(join("", "Dark"), "Dark");
        assert_eq!(join("Dark", ""), "Dark");
        assert_eq!(join("Dark", "Season 01"), "Dark/Season 01");
        assert!(within("Dark/Season 01", "Dark"));
        assert!(within("Dark", "Dark"));
        assert!(!within("Dark Matter", "Dark"));
        assert!(within("Dark", ""));
    }

    #[test]
    fn walks_a_folder() {
        let top = std::env::temp_dir().join(format!("valo-walk-{}", std::process::id()));
        let show = top.join("Show (2020)");
        for (f, body) in [
            ("Season 1/Show.S01E01.mkv", "x"),
            ("Season 1/Show.S01E01.EN.SRT", "x"),
            ("Season 1/notes.nfo", "x"),
            ("Season 2/Show.S02E01.mp4", "x"),
            ("poster.jpg", "x"),
            (".hidden/a.mkv", "x"),
            (".DS_Store", "x"),
        ] {
            let p = show.join(f);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, body).unwrap();
        }
        let (mut files, mut skipped) = (Vec::new(), 0);
        walk(
            &show,
            &mut vec!["Show (2020)".into()],
            &mut files,
            &mut skipped,
        );
        files.sort_by(|a, b| (&a.1, &a.0).cmp(&(&b.1, &b.0)));
        let got: Vec<(String, String)> = files
            .iter()
            .map(|(p, at)| {
                (
                    at.join("/"),
                    p.file_name().unwrap().to_string_lossy().into_owned(),
                )
            })
            .collect();
        let want = [
            ("Show (2020)", "poster.jpg"),
            ("Show (2020)/Season 1", "Show.S01E01.EN.SRT"),
            ("Show (2020)/Season 1", "Show.S01E01.mkv"),
            ("Show (2020)/Season 2", "Show.S02E01.mp4"),
        ];
        assert_eq!(got, want.map(|(a, b)| (a.to_owned(), b.to_owned())));
        assert_eq!(skipped, 1); // notes.nfo; hidden files aren't counted
        std::fs::remove_dir_all(&top).unwrap();
    }
}
