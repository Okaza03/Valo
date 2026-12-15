//! "Who's watching?": after signing in and on every start, pick one of the
//! account's profiles (up to five, each with its own progress and My list),
//! add them, and change them. A locked profile asks for its PIN; a kids
//! profile can only pick. Servers without profiles skip straight on.
use std::time::Instant;

use anyhow::Result;
use iced::alignment::Horizontal;
use iced::widget::{
    button, checkbox, column, container, responsive, row, scrollable, space, text, Column, Row,
};
use iced::{Background, Border, Color, Element, Length};

use super::spaced::mono;
use super::style::{self, c};
use super::widgets::{self, field, label, link, primary, spinner_text, Kind};
use super::{Job, Out};
use crate::api::{Client, Me, PinNeeded, Profile, Profiles as List};
use crate::ui::theme;
use crate::ui::Action;

pub const PIN: &str = "profile-pin";
pub const NAME: &str = "profile-name";
const EDIT_PIN: &str = "profile-edit-pin";

/// The age limits offered for a kids profile, as on the admin page.
const AGES: [u32; 8] = [3, 7, 10, 12, 13, 15, 16, 18];
const DEFAULT_AGE: u32 = 7;

/// A tile's color, by its place in the list.
const COLORS: [(u8, u8, u8); 5] = [
    (0x4a, 0x7c, 0xf7),
    (0xe5, 0x8e, 0x26),
    (0x2e, 0xa0, 0x6a),
    (0xd6, 0x3c, 0x5a),
    (0x91, 0x5c, 0xd6),
];

/// Adding (`id` None) or changing a profile.
struct Edit {
    id: Option<String>,
    main: bool,
    name: String,
    kid: bool,
    age: u32,
    /// A new PIN; empty keeps the one it has.
    pin: String,
    locked: bool,
    remove_pin: bool,
    confirm_delete: bool,
}

/// What a background call came back with.
enum Done {
    Loaded(Option<List>),
    Picked(Me, Profile),
    /// Added, changed or deleted: load the list again.
    Changed,
}

pub struct Profiles {
    client: Client,
    user: Option<String>,
    list: Option<List>,
    job: Option<Job<Result<Done>>>,
    /// What `job` is doing, for the spinner.
    doing: &'static str,
    error: Option<String>,
    manage: bool,
    /// Asking for this profile's PIN, and what's typed.
    pin: Option<(Profile, String)>,
    edit: Option<Edit>,
    started: Instant,
}

#[derive(Clone, Debug)]
pub enum Msg {
    Pick(String),
    PinText(String),
    PinSubmit,
    PinCancel,
    Manage(bool),
    Add,
    Edit(String),
    Name(String),
    Kid(bool),
    Age(u32),
    NewPin(String),
    RemovePin(bool),
    Save,
    Cancel,
    ConfirmDelete(bool),
    Delete,
    Retry,
    SignOut,
}

impl Profiles {
    pub fn new(client: Client, user: Option<String>) -> Self {
        let mut p = Self {
            client,
            user,
            list: None,
            job: None,
            doing: "",
            error: None,
            manage: false,
            pin: None,
            edit: None,
            started: Instant::now(),
        };
        p.load();
        p
    }

    pub fn client(&self) -> &Client {
        &self.client
    }

    pub fn busy(&self) -> bool {
        self.job.is_some()
    }

    fn run(
        &mut self,
        doing: &'static str,
        f: impl FnOnce(&Client) -> Result<Done> + Send + 'static,
    ) {
        let c = self.client.clone();
        self.job = Some(Job::spawn(move || f(&c)));
        self.doing = doing;
        self.started = Instant::now();
        self.error = None;
    }

    fn load(&mut self) {
        self.run("Loading profiles…", |c| Ok(Done::Loaded(c.profiles()?)));
    }

    fn find(&self, id: &str) -> Option<&Profile> {
        self.list.as_ref()?.profiles.iter().find(|p| p.id == id)
    }

    fn can_manage(&self) -> bool {
        self.list.as_ref().is_some_and(|l| l.can_manage)
    }

    /// On to the library as `me`'s profile.
    fn chosen(&self, me: Option<Me>, p: Option<Profile>) -> Out {
        let mut client = self.client.clone();
        if let Some(me) = me {
            client.admin = me.admin;
        }
        Out::Act(Action::ProfileChosen {
            client,
            user: self.user.clone(),
            profile: p,
        })
    }

    fn pick(&mut self, p: Profile, pin: Option<String>) {
        self.run("Opening profile…", move |c| {
            let me = c.select_profile(&p.id, pin.as_deref())?;
            Ok(Done::Picked(me, p))
        });
    }

    pub fn tick(&mut self) -> Out {
        let Some(r) = self.job.as_mut().and_then(Job::poll) else {
            return Out::None;
        };
        self.job = None;
        match r {
            // a server without profiles: everyone watches as the account
            Ok(Done::Loaded(None)) => return self.chosen(None, None),
            Ok(Done::Loaded(Some(l))) => {
                if !l.can_manage {
                    self.manage = false;
                }
                self.list = Some(l);
            }
            Ok(Done::Picked(me, p)) => {
                self.pin = None;
                let p = me.profile.clone().unwrap_or(p);
                return self.chosen(Some(me), Some(p));
            }
            Ok(Done::Changed) => {
                self.edit = None;
                self.load();
            }
            Err(e) if e.is::<crate::api::Unauthorized>() => {
                return Out::Act(Action::NeedLogin(self.client.clone()));
            }
            Err(e) if e.is::<PinNeeded>() => {
                if let Some((_, typed)) = self.pin.as_mut() {
                    typed.clear();
                }
                self.error = Some(format!("{e:#}"));
                return Out::Focus(PIN);
            }
            Err(e) => self.error = Some(format!("{e:#}")),
        }
        Out::None
    }

    pub fn update(&mut self, msg: Msg) -> Out {
        if self.busy() && !matches!(msg, Msg::SignOut) {
            return Out::None;
        }
        match msg {
            Msg::Pick(id) => {
                let Some(p) = self.find(&id).cloned() else {
                    return Out::None;
                };
                if self.manage {
                    return self.update(Msg::Edit(id));
                }
                let current = self.list.as_ref().and_then(|l| l.current.as_deref()) == Some(&p.id);
                self.error = None;
                if p.locked && !current {
                    self.pin = Some((p, String::new()));
                    return Out::Focus(PIN);
                }
                self.pick(p, None);
            }
            Msg::PinText(t) => {
                if let Some((p, typed)) = self.pin.as_mut() {
                    *typed = t.chars().filter(char::is_ascii_digit).take(4).collect();
                    if typed.len() == 4 {
                        let (p, pin) = (p.clone(), typed.clone());
                        self.pick(p, Some(pin));
                    }
                }
            }
            Msg::PinSubmit => {
                if let Some((p, typed)) = self.pin.clone().filter(|(_, t)| t.len() == 4) {
                    self.pick(p, Some(typed));
                }
            }
            Msg::PinCancel => {
                self.pin = None;
                self.error = None;
            }
            Msg::Manage(on) => {
                self.manage = on && self.can_manage();
                self.edit = None;
                self.error = None;
            }
            Msg::Add => {
                self.edit = Some(Edit {
                    id: None,
                    main: false,
                    name: String::new(),
                    kid: false,
                    age: DEFAULT_AGE,
                    pin: String::new(),
                    locked: false,
                    remove_pin: false,
                    confirm_delete: false,
                });
                self.error = None;
                return Out::Focus(NAME);
            }
            Msg::Edit(id) => {
                let Some(p) = self.find(&id) else {
                    return Out::None;
                };
                self.edit = Some(Edit {
                    id: Some(p.id.clone()),
                    main: p.main,
                    name: p.name.clone(),
                    kid: p.kid,
                    age: p
                        .max_age
                        .filter(|a| AGES.contains(a))
                        .unwrap_or(DEFAULT_AGE),
                    pin: String::new(),
                    locked: p.locked,
                    remove_pin: false,
                    confirm_delete: false,
                });
                self.error = None;
                return Out::Focus(NAME);
            }
            Msg::Name(n) => {
                if let Some(e) = self.edit.as_mut() {
                    e.name = n.chars().take(32).collect();
                }
            }
            Msg::Kid(v) => {
                if let Some(e) = self.edit.as_mut() {
                    e.kid = v;
                }
            }
            Msg::Age(a) => {
                if let Some(e) = self.edit.as_mut() {
                    e.age = a;
                }
            }
            Msg::NewPin(t) => {
                if let Some(e) = self.edit.as_mut() {
                    e.pin = t.chars().filter(char::is_ascii_digit).take(4).collect();
                    if !e.pin.is_empty() {
                        e.remove_pin = false;
                    }
                }
            }
            Msg::RemovePin(v) => {
                if let Some(e) = self.edit.as_mut() {
                    e.remove_pin = v;
                    if v {
                        e.pin.clear();
                    }
                }
            }
            Msg::ConfirmDelete(v) => {
                if let Some(e) = self.edit.as_mut() {
                    e.confirm_delete = v;
                }
            }
            Msg::Cancel => {
                self.edit = None;
                self.error = None;
            }
            Msg::Save => {
                let Some(e) = self.edit.as_ref() else {
                    return Out::None;
                };
                if e.name.trim().is_empty() || !(e.pin.is_empty() || e.pin.len() == 4) {
                    return Out::None;
                }
                let age = e.kid.then_some(e.age);
                let name = e.name.trim().to_owned();
                let pin = e.pin.clone();
                match e.id.clone() {
                    None => self.run("Adding profile…", move |c| {
                        c.add_profile(&name, age, Some(&pin))?;
                        Ok(Done::Changed)
                    }),
                    Some(id) => {
                        let mut body = serde_json::json!({ "name": name, "max_age": age });
                        if !pin.is_empty() {
                            body["pin"] = pin.into();
                        } else if e.remove_pin {
                            body["pin"] = serde_json::Value::Null;
                        }
                        self.run("Saving…", move |c| {
                            c.update_profile(&id, body)?;
                            Ok(Done::Changed)
                        });
                    }
                }
            }
            Msg::Delete => {
                if let Some(id) = self.edit.as_ref().and_then(|e| e.id.clone()) {
                    self.run("Deleting profile…", move |c| {
                        c.delete_profile(&id)?;
                        Ok(Done::Changed)
                    });
                }
            }
            Msg::Retry => self.load(),
            Msg::SignOut => return Out::Act(Action::SignOut(self.client.clone())),
        }
        Out::None
    }

    pub fn view(&self) -> Element<'_, Msg> {
        responsive(move |size| {
            let body = if let Some((p, typed)) = &self.pin {
                widgets::card(size.height, self.pin_view(p, typed))
            } else if let Some(e) = &self.edit {
                widgets::card(size.height, self.edit_view(e))
            } else {
                self.grid(size.width)
            };
            container(body)
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
        })
        .into()
    }

    fn footer(&self) -> Element<'_, Msg> {
        let mut col = column![].spacing(8).align_x(Horizontal::Center);
        if self.busy() {
            col = col.push(spinner_text(
                self.doing,
                self.started.elapsed().as_secs_f32(),
            ));
        }
        if let Some(e) = &self.error {
            col = col.push(text(e.clone()).color(style::ERROR()));
        }
        col.into()
    }

    /// The tiles: one per profile, and Add profile.
    fn grid(&self, width: f32) -> Element<'_, Msg> {
        let Some(list) = &self.list else {
            let mut col = column![self.footer()]
                .align_x(Horizontal::Center)
                .spacing(14);
            if self.error.is_some() && !self.busy() {
                col = col.push(row![
                    widgets::button_with(Kind::Small, "Try again", None, Some(Msg::Retry)),
                    space().width(10),
                    widgets::button_with(Kind::Small, "Sign out", None, Some(Msg::SignOut)),
                ]);
            }
            return container(col).center(Length::Fill).into();
        };
        let busy = self.busy();
        let tile_w = 150.0;
        let per_row = ((width - 64.0) / (tile_w + 24.0)).floor().max(1.0) as usize;
        let mut tiles: Vec<Element<'_, Msg>> = list
            .profiles
            .iter()
            .enumerate()
            .map(|(i, p)| self.tile(i, p, tile_w, busy))
            .collect();
        if self.manage && list.profiles.len() < list.max {
            tiles.push(add_tile(tile_w, (!busy).then_some(Msg::Add)));
        }
        let mut rows = Column::new().spacing(24).align_x(Horizontal::Center);
        let mut tiles = tiles.into_iter().peekable();
        while tiles.peek().is_some() {
            let mut r = Row::new().spacing(24);
            for t in tiles.by_ref().take(per_row) {
                r = r.push(t);
            }
            rows = rows.push(r);
        }
        let title = if self.manage {
            "Manage profiles"
        } else {
            "Who's watching?"
        };
        let mut col = column![
            text(title).font(style::BLACK).size(40),
            space().height(6),
            label(&self.user.clone().unwrap_or_default(), 11.5),
            space().height(34),
            rows,
            space().height(30),
        ]
        .align_x(Horizontal::Center);
        if self.manage {
            col = col.push(
                text(format!(
                    "Up to {} profiles, each with its own progress and My list. A kids profile only \
                     sees titles rated for its age; a PIN keeps others out of a profile.",
                    list.max
                ))
                .size(13.5)
                .color(style::MUTED())
                .width(Length::Fixed(460.0))
                .align_x(Horizontal::Center),
            );
            col = col.push(space().height(18));
        }
        let mut buttons = row![].spacing(12);
        if list.can_manage {
            buttons = buttons.push(widgets::button_with(
                if self.manage {
                    Kind::Primary
                } else {
                    Kind::Small
                },
                if self.manage {
                    "Done"
                } else {
                    "Manage profiles"
                },
                None,
                (!busy).then_some(Msg::Manage(!self.manage)),
            ));
        }
        buttons = buttons.push(widgets::button_with(
            Kind::Small,
            "Sign out",
            None,
            Some(Msg::SignOut),
        ));
        col = col
            .push(buttons)
            .push(space().height(16))
            .push(self.footer());
        scrollable(container(col).center_x(Length::Fill).padding([60, 32]))
            .height(Length::Fill)
            .into()
    }

    fn tile<'a>(&'a self, i: usize, p: &'a Profile, w: f32, busy: bool) -> Element<'a, Msg> {
        let (r, g, b) = COLORS[i % COLORS.len()];
        let color = Color::from_rgb8(r, g, b);
        let initial = p
            .name
            .chars()
            .next()
            .unwrap_or('?')
            .to_uppercase()
            .to_string();
        let manage = self.manage;
        let face = container(
            text(initial)
                .font(style::BLACK)
                .size(54)
                .color(Color::WHITE),
        )
        .center_x(w)
        .center_y(w)
        .style(move |_| container::Style {
            background: Some(Background::Color(if manage {
                color.scale_alpha(0.55)
            } else {
                color
            })),
            border: iced::border::rounded(14),
            ..container::Style::default()
        });
        let mut tags = row![].spacing(6);
        if p.kid {
            let age = p
                .max_age
                .map(|a| format!("Kids · {a}"))
                .unwrap_or_else(|| "Kids".into());
            tags = tags.push(mono(&age, 10.0).color(c(theme::OK())));
        }
        if p.locked {
            tags = tags.push(mono("PIN", 10.0).color(style::MUTED()));
        }
        if manage {
            tags = tags.push(mono("Edit", 10.0).color(c(theme::pal().accent)));
        }
        let content = column![
            face,
            space().height(10),
            text(p.name.clone()).size(16).font(style::BOLD),
            space().height(4),
            tags,
        ]
        .align_x(Horizontal::Center)
        .width(w);
        button(content)
            .padding(4)
            .style(move |_, s| {
                let hot = matches!(s, button::Status::Hovered | button::Status::Pressed);
                button::Style {
                    background: None,
                    border: Border {
                        color: if hot {
                            style::TEXT()
                        } else {
                            Color::TRANSPARENT
                        },
                        width: 2.0,
                        radius: 16.0.into(),
                    },
                    text_color: style::TEXT(),
                    ..button::Style::default()
                }
            })
            .on_press_maybe((!busy).then(|| Msg::Pick(p.id.clone())))
            .into()
    }

    fn pin_view<'a>(&'a self, p: &'a Profile, typed: &str) -> Element<'a, Msg> {
        let busy = self.busy();
        column![
            text("Profile lock").font(style::BOLD).size(22),
            text(format!("Enter the PIN for {}", p.name)).color(style::MUTED()),
            space().height(14),
            label("4-digit PIN", 11.0),
            field(
                PIN,
                typed,
                "",
                true,
                (!busy).then_some(Msg::PinText as fn(String) -> Msg),
                Some(Msg::PinSubmit)
            ),
            space().height(10),
            primary(
                "Open profile",
                (!busy && typed.len() == 4).then_some(Msg::PinSubmit)
            ),
            space().height(10),
            self.footer(),
            space().height(6),
            container(link("Back to profiles", Msg::PinCancel)).center_x(Length::Fill),
        ]
        .spacing(4)
        .into()
    }

    fn edit_view<'a>(&'a self, e: &'a Edit) -> Element<'a, Msg> {
        let busy = self.busy();
        let ok = !busy && !e.name.trim().is_empty() && (e.pin.is_empty() || e.pin.len() == 4);
        let title = if e.id.is_some() {
            "Edit profile"
        } else {
            "Add profile"
        };
        let mut col = column![
            text(title).font(style::BOLD).size(22),
            space().height(10),
            label("Name", 11.0),
            field(
                NAME,
                &e.name,
                "",
                false,
                (!busy).then_some(Msg::Name as fn(String) -> Msg),
                ok.then_some(Msg::Save)
            ),
            space().height(8),
            checkbox(e.kid)
                .label("Kids profile (only titles rated for their age)")
                .on_toggle_maybe((!busy).then_some(Msg::Kid)),
        ]
        .spacing(4);
        if e.kid {
            let mut ages = row![].spacing(6);
            for a in AGES {
                let kind = if a == e.age {
                    Kind::Primary
                } else {
                    Kind::Small
                };
                ages = ages.push(widgets::button_with(
                    kind,
                    &a.to_string(),
                    None,
                    (!busy).then_some(Msg::Age(a)),
                ));
            }
            col = col
                .push(space().height(4))
                .push(label("Age limit", 11.0))
                .push(ages.wrap());
        }
        col = col.push(space().height(8)).push(label(
            if e.locked {
                "New PIN (leave empty to keep it)"
            } else {
                "PIN (optional, 4 digits)"
            },
            11.0,
        ));
        col = col.push(field(
            EDIT_PIN,
            &e.pin,
            "",
            true,
            (!busy).then_some(Msg::NewPin as fn(String) -> Msg),
            ok.then_some(Msg::Save),
        ));
        if e.locked {
            col = col.push(
                checkbox(e.remove_pin)
                    .label("Remove the PIN")
                    .on_toggle_maybe((!busy).then_some(Msg::RemovePin)),
            );
        }
        col = col
            .push(space().height(12))
            .push(primary("Save", ok.then_some(Msg::Save)))
            .push(space().height(6))
            .push(
                container(widgets::button_with(
                    Kind::Small,
                    "Cancel",
                    None,
                    Some(Msg::Cancel),
                ))
                .center_x(Length::Fill),
            );
        if e.id.is_some() && !e.main {
            col = col.push(space().height(10));
            col = col.push(if e.confirm_delete {
                column![
                    text(format!(
                        "Delete {}? Their progress and My list go with it, and devices on this profile are signed out.",
                        e.name
                    ))
                    .size(13.5),
                    space().height(6),
                    row![
                        widgets::button_with(Kind::Primary, "Delete", None, (!busy).then_some(Msg::Delete)),
                        widgets::button_with(Kind::Small, "Keep it", None, Some(Msg::ConfirmDelete(false))),
                    ]
                    .spacing(10),
                ]
                .into()
            } else {
                Element::from(
                    container(link("Delete profile", Msg::ConfirmDelete(true))).center_x(Length::Fill),
                )
            });
        }
        col.push(space().height(8)).push(self.footer()).into()
    }
}

fn add_tile<'a>(w: f32, msg: Option<Msg>) -> Element<'a, Msg> {
    let face = container(text("+").size(64).color(style::MUTED()))
        .center_x(w)
        .center_y(w)
        .style(|_| container::Style {
            border: Border {
                color: style::MUTED(),
                width: 2.0,
                radius: 14.0.into(),
            },
            ..container::Style::default()
        });
    button(
        column![
            face,
            space().height(10),
            text("Add profile").size(16).font(style::BOLD)
        ]
        .align_x(Horizontal::Center)
        .width(w),
    )
    .padding(4)
    .style(|_, _| button::Style {
        background: None,
        text_color: style::TEXT(),
        ..button::Style::default()
    })
    .on_press_maybe(msg)
    .into()
}
