//! Browser users on the rail (docs/native/modes.md §Switching, "Browser
//! users"): the mode bar's dots, one per user, beside Browser's label, and
//! the "+" after them that opens the New Browser User form; and the
//! sidebar of a user other than the one on screen, which the rail draws
//! while it slides between users; the user card at the sidebar's foot
//! (the user on screen, its email and a menu of users) and the form that
//! edits the email. The users themselves are `BrowseState`'s; the changes
//! go through the shell's `browse_*_user`.
use super::*;
use crate::modes::BrowseTint;
use gpui::{FocusHandle, Hsla};
use socode_browser::profiles::UserProfileId;

/// A dot's room on the bar and its mark; the "+"'s room; a row's height.
const DOT_SLOT: f32 = 9.;
const DOT: f32 = 5.;
const COMPACT_DOT_SLOT: f32 = 5.;
const COMPACT_DOT: f32 = 3.;
const ADD_SLOT: f32 = 13.;
const ROW_HEIGHT: f32 = 16.;
/// The form's width and its colour swatches.
const FORM_WIDTH: f32 = 296.;
/// The form's picture of the user: its initial on its colour.
const PREVIEW: f32 = 36.;
const SWATCH: f32 = 22.;
/// The user card's height and its avatar.
const CARD_HEIGHT: f32 = 40.;
const AVATAR: f32 = 24.;

/// The New Browser User form, while it is open: a name and a colour. Or,
/// for a user there is, its email alone (`edit`).
pub(super) struct UserForm {
    pub(super) input: Entity<input::Input>,
    /// The email account the user signs in with; optional.
    pub(super) email: Entity<input::Input>,
    tint: BrowseTint,
    /// Create was pressed without a name.
    unnamed: bool,
    /// The user whose email the form edits; `None`: a new user.
    edit: Option<UserProfileId>,
    /// What the form opens over: Browser's button on the mode bar, or the
    /// sidebar's user card.
    anchor: AnchorSlot,
    _events: Vec<Subscription>,
}

/// The letter a user's avatar shows: its name's first, in capitals.
pub(super) fn user_initial(name: &str) -> String {
    (name.trim().chars().next()).map_or_else(|| "?".into(), |c| c.to_uppercase().collect())
}

/// The mail an email's sign-in opens ([`crate::modes::sign_in_url`]):
/// Outlook's domains at Outlook, every other address at Google's.
pub(super) fn mail_name(email: &str) -> &'static str {
    if crate::modes::sign_in_url(email).starts_with("https://outlook.") {
        "Outlook"
    } else {
        "Gmail"
    }
}

impl Shell {
    // ---- The mode bar's dots ----

    /// The room the users' row takes beside Browser's label: the dots with
    /// two users or more, and the "+".
    pub(super) fn mode_bar_users_width(&self, compact: bool) -> f32 {
        if compact {
            return 0.;
        }
        let users = self.workspace.browse.user_count();
        let dots = if users >= 2 { users } else { 0 };
        dots as f32 * DOT_SLOT + ADD_SLOT + 2.
    }

    /// The row Browser's button carries: a dot per user (two or more), the
    /// one on screen filled with its colour as far as the rail is on it,
    /// and the "+" for a new user, which shows only under the pointer
    /// while there is one user. The compact rail's narrow button shows the
    /// dots alone, under its icon, as marks.
    pub(super) fn mode_bar_users(
        &self,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let browse = &self.workspace.browse;
        let users = browse.users();
        if compact && users.len() < 2 {
            return None;
        }
        let stops = self.mode_stops();
        let position = self.mode_position();
        let active = browse.active_user();
        let dots = (users.len() >= 2).then_some(users).into_iter().flatten();
        let dots = dots.map(|user| {
            let ix = user.index;
            let weight = stops.user_weight(ix, active, position);
            let swatch = user.tint.swatch();
            let mut fill = swatch;
            fill.a *= weight;
            let mark = div()
                .size(px(if compact { COMPACT_DOT } else { DOT }))
                .flex_shrink_0()
                .rounded_full()
                .border_1()
                .border_color(mix_ink(content(0.4), swatch, weight))
                .bg(fill);
            if compact {
                return div()
                    .w(px(COMPACT_DOT_SLOT))
                    .flex()
                    .justify_center()
                    .child(mark)
                    .into_any_element();
            }
            div()
                .id(SharedString::from(format!("mode-user-{ix}")))
                .debug_selector(move || format!("mode-user-{ix}"))
                .role(Role::Button)
                .aria_label(format!("Browser user {}", user.name))
                .aria_selected(ix == active)
                .cursor_pointer()
                .w(px(DOT_SLOT))
                .h(px(ROW_HEIGHT))
                .flex_shrink_0()
                .rounded(px(3.))
                .flex()
                .items_center()
                .justify_center()
                .hover(|s| s.bg(content(0.08)))
                .tooltip(crate::theme::tip(match &user.email {
                    Some(email) => format!("{} ({email})", user.name),
                    None => user.name.clone(),
                }))
                // The button under it would switch modes or start a drag.
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.show_browse_user(ix, window, cx);
                }))
                .child(mark)
                .into_any_element()
        });
        if compact {
            return Some(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .bottom(px(1.))
                    .flex()
                    .justify_center()
                    .children(dots)
                    .into_any_element(),
            );
        }
        let alone = self.workspace.browse.user_count() < 2;
        let add = div()
            .id("mode-user-add")
            .debug_selector(|| "mode-user-add".into())
            .role(Role::Button)
            .aria_label("New Browser User")
            .cursor_pointer()
            .w(px(ADD_SLOT))
            .h(px(ROW_HEIGHT))
            .flex_shrink_0()
            .rounded(px(3.))
            .flex()
            .items_center()
            .justify_center()
            .text_color(content(0.45))
            .hover(|s| s.bg(content(0.08)).text_color(content(0.9)))
            .when(alone, |d| {
                d.opacity(0.).group_hover("mode-browser", |s| s.opacity(1.))
            })
            .tooltip(crate::theme::tip("New Browser User"))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_click(cx.listener(|this, _, window, cx| {
                cx.stop_propagation();
                this.open_browse_user_form(window, cx);
            }))
            .child(icon("plus", 10.));
        Some(
            div()
                .flex_shrink_0()
                .ml(px(2.))
                .flex()
                .items_center()
                .children(dots)
                .child(add)
                .into_any_element(),
        )
    }

    // ---- The New Browser User form ----

    /// Opens the New Browser User form over Browser's button: a name, a
    /// colour (one no user has yet, when there is one), Create.
    pub(super) fn open_browse_user_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let anchor = self.browse_live.user_anchor.clone();
        self.open_user_form(None, anchor, window, cx);
    }

    /// Opens the form for the email of the user at `index`, over the
    /// sidebar's user card: the address it has, Save (an empty one
    /// forgets it).
    pub(super) fn open_browse_user_email_form(
        &mut self,
        index: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(user) = self.workspace.browse.user(index) else {
            return;
        };
        let anchor = self.browse_live.user_card_anchor.clone();
        self.open_user_form(Some(user.profile), anchor, window, cx);
        if let Some(form) = &self.browse_live.user_form {
            let email = user.email.unwrap_or_default();
            form.email.update(cx, |input, cx| input.set_text(email, cx));
        }
    }

    fn open_user_form(
        &mut self,
        edit: Option<UserProfileId>,
        anchor: AnchorSlot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_menu(cx);
        let input = cx.new(|cx| {
            let mut input = input::Input::field("Name", "Name", content(0.35), cx);
            input.set_font_size(13.);
            input
        });
        let email = cx.new(|cx| {
            let placeholder = if edit.is_some() {
                "Email to sign in with"
            } else {
                "Email to sign in with (optional)"
            };
            let mut input = input::Input::field("Email", placeholder, content(0.35), cx);
            input.set_font_size(13.);
            input
        });
        let used: Vec<BrowseTint> = (self.workspace.browse.users().into_iter())
            .map(|user| user.tint)
            .collect();
        let tint = (BrowseTint::ALL.into_iter())
            .find(|tint| !used.contains(tint))
            .unwrap_or_default();
        let events = vec![
            cx.subscribe(&input, |this, _, _: &input::Submitted, cx| {
                // Drawn in Browser mode's child window, it acts in the main
                // one, where the pages and their focus are.
                this.in_main_window(cx, |this, window, cx| this.create_browse_user(window, cx));
            }),
            cx.subscribe(&email, |this, _, _: &input::Submitted, cx| {
                this.in_main_window(cx, |this, window, cx| this.create_browse_user(window, cx));
            }),
            // The picture follows the name as it is typed.
            cx.subscribe(&input, |this, _, _: &input::Changed, cx| {
                if let Some(form) = &mut this.browse_live.user_form {
                    form.unnamed = false;
                }
                cx.notify();
            }),
        ];
        let focus = match edit {
            Some(_) => email.read(cx).focus_handle(cx),
            None => input.read(cx).focus_handle(cx),
        };
        self.browse_live.user_form = Some(UserForm {
            input,
            email,
            tint,
            unnamed: false,
            edit,
            anchor,
            _events: events,
        });
        window.focus(&focus, cx);
        // An open child window (a menu picked it) takes it there too.
        self.focus_in_browse_overlay(focus, cx);
        self.invalidate_chrome(cx);
        cx.notify();
    }

    /// Tab in the form: from the name to the email and back (the email
    /// form has the one field).
    fn browse_user_form_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.browse_live.user_form else {
            return;
        };
        if form.edit.is_some() {
            return;
        }
        let name = form.input.read(cx).focus_handle(cx);
        let email = form.email.read(cx).focus_handle(cx);
        let next = if email.is_focused(window) {
            name
        } else {
            email
        };
        window.focus(&next, cx);
    }

    pub(super) fn browse_user_form_open(&self) -> bool {
        self.browse_live.user_form.is_some()
    }

    /// The form's first field, for the child window's keyboard.
    pub(super) fn browse_user_form_focus(&self, cx: &App) -> Option<FocusHandle> {
        let form = self.browse_live.user_form.as_ref()?;
        let field = if form.edit.is_some() {
            &form.email
        } else {
            &form.input
        };
        Some(field.read(cx).focus_handle(cx))
    }

    /// Closes the form without a new user; the keyboard goes back to the
    /// page, or to the workspace.
    pub(super) fn close_browse_user_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.browse_live.user_form.take().is_none() {
            return;
        }
        if self.browser_mode() {
            self.focus_browse_page(window, cx);
        } else {
            self.focus_workspace(window, cx);
        }
        self.invalidate_chrome(cx);
        cx.notify();
    }

    /// Closes the form where no window is at hand (a press beside it in
    /// the child window, which gives the page the keyboard as it closes).
    pub(super) fn drop_browse_user_form(&mut self, cx: &mut Context<Self>) {
        if self.browse_live.user_form.take().is_some() {
            self.invalidate_chrome(cx);
            cx.notify();
        }
    }

    pub(super) fn set_browse_user_form_tint(&mut self, tint: BrowseTint, cx: &mut Context<Self>) {
        if let Some(form) = &mut self.browse_live.user_form {
            form.tint = tint;
            cx.notify();
        }
    }

    /// Create: the user is made with the name and colour given, and comes
    /// on screen in Browser mode; with an email, on its mail's sign-in
    /// page with the address filled in, else on a new tab (the one ⌘T
    /// opens). Without a name the form stays and says so.
    pub(super) fn create_browse_user(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.browse_live.user_form else {
            return;
        };
        if let Some(profile) = form.edit {
            return self.save_browse_user_email(profile, window, cx);
        }
        let name = form.input.read(cx).content.trim().to_string();
        let email = form.email.read(cx).content.trim().to_string();
        let tint = form.tint;
        match self.browse_add_user(&name, tint, cx) {
            Ok(user) => {
                self.browse_live.user_form = None;
                // Its page, or the bar for its first tab, takes the keyboard.
                self.show_browse_user(user, window, cx);
                if !email.is_empty() && self.browse_set_user_email(user, &email, cx).is_ok() {
                    self.browse_open_sign_in(user, window, cx);
                } else {
                    self.browse_open_user_tab(user, String::new(), window, cx);
                }
                self.invalidate_chrome(cx);
                cx.notify();
            }
            Err(_) => {
                if let Some(form) = &mut self.browse_live.user_form {
                    form.unnamed = true;
                }
                cx.notify();
            }
        }
    }

    /// Save, in the email form: the user takes the address typed (an empty
    /// one forgets it) and the form closes. A user gone meanwhile only
    /// closes it.
    fn save_browse_user_email(
        &mut self,
        profile: UserProfileId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(form) = &self.browse_live.user_form else {
            return;
        };
        let email = form.email.read(cx).content.trim().to_string();
        let index = (self.workspace.browse.users().into_iter())
            .find(|user| user.profile == profile)
            .map(|user| user.index);
        if let Some(index) = index
            && let Err(error) = self.browse_set_user_email(index, &email, cx)
        {
            log::warn!("Could not change a browser user's email: {error:?}");
        }
        self.close_browse_user_form(window, cx);
    }

    /// The form, over Browser's button. In Browser mode it draws in the
    /// child window (§Overlays); elsewhere in the main one, where the
    /// popover covers any page under it.
    pub(super) fn browse_user_form_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.browse_live.user_form.as_ref()?;
        // The email form names its user; a user gone meanwhile, none.
        let editing = form.edit.map(|profile| {
            (self.workspace.browse.users().into_iter())
                .find(|user| user.profile == profile)
                .map(|user| user.name)
                .unwrap_or_default()
        });
        let (title, note, confirm) = match &editing {
            Some(name) => (
                SharedString::from(format!("Email for {name}")),
                "The account this user signs in with. Leave it empty to forget it.",
                "Save",
            ),
            None => (
                SharedString::from("New Browser User"),
                "Its own tabs, sign-ins, history and passwords.",
                "Create",
            ),
        };
        let swatches = BrowseTint::ALL.into_iter().enumerate().map(|(ix, tint)| {
            let chosen = tint == form.tint;
            div()
                .id(("browse-user-tint", ix))
                .debug_selector(move || format!("browse-user-tint-{}", tint.id()))
                .role(Role::Button)
                .aria_label(tint.label())
                .aria_selected(chosen)
                .cursor_pointer()
                .size(px(SWATCH))
                .rounded_full()
                .border_2()
                .border_color(if chosen { content(0.85) } else { content(0.) })
                .hover(|s| s.border_color(content(0.4)))
                .flex()
                .items_center()
                .justify_center()
                .tooltip(crate::theme::tip(tint.label()))
                .on_click(
                    cx.listener(move |this, _, _, cx| this.set_browse_user_form_tint(tint, cx)),
                )
                .child(div().size(px(14.)).rounded_full().bg(tint.swatch()))
        });
        let mut outline = crate::theme::accent_color();
        outline.a = 0.45;
        // A labelled field: its name over it, a hint beside the name.
        let field = |selector: &'static str,
                     label: &'static str,
                     hint: Option<&'static str>,
                     input: AnyElement,
                     invalid: bool| {
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(5.))
                        .text_size(px(11.))
                        .line_height(px(14.))
                        .child(
                            div()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(content(0.7))
                                .child(label),
                        )
                        .children(hint.map(|hint| div().text_color(content(0.4)).child(hint))),
                )
                .child(
                    div()
                        .debug_selector(move || selector.into())
                        .h(px(32.))
                        .px(px(10.))
                        .flex()
                        .items_center()
                        .rounded(px(8.))
                        .bg(content(0.06))
                        .border_1()
                        .border_color(if invalid {
                            crate::modal::danger(0.8)
                        } else {
                            outline
                        })
                        .text_size(px(13.))
                        .text_color(content(1.))
                        .child(input),
                )
        };
        // The user as it will look: its initial on its colour.
        let typed = form.input.read(cx).content.trim().to_string();
        let preview_name = editing.clone().unwrap_or(typed);
        let preview = div()
            .debug_selector(|| "browse-user-form-avatar".into())
            .size(px(PREVIEW))
            .flex_shrink_0()
            .rounded_full()
            .bg(match form.edit {
                Some(profile) => (self.workspace.browse.users().into_iter())
                    .find(|user| user.profile == profile)
                    .map_or(form.tint, |user| user.tint),
                None => form.tint,
            }
            .swatch())
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(16.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::white())
            .child(
                div()
                    .size(px(PREVIEW))
                    .line_height(px(PREVIEW))
                    .text_center()
                    .child(if preview_name.is_empty() {
                        "?".to_string()
                    } else {
                        user_initial(&preview_name)
                    }),
            );
        let card = div()
            .id("browse-user-form")
            .debug_selector(|| "browse-user-form".into())
            .p(px(16.))
            .flex()
            .flex_col()
            .gap(px(14.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .capture_action(cx.listener(|this, _: &DismissMenu, _, cx| {
                cx.stop_propagation();
                this.in_main_window(cx, |this, window, cx| {
                    this.close_browse_user_form(window, cx)
                });
            }))
            // The child window has no Workspace keys: Esc and Tab are read
            // here.
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => {
                        cx.stop_propagation();
                        this.in_main_window(cx, |this, window, cx| {
                            this.close_browse_user_form(window, cx)
                        });
                    }
                    "tab" => {
                        cx.stop_propagation();
                        this.browse_user_form_tab(window, cx);
                    }
                    _ => {}
                }
            }))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.))
                    .child(preview)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(
                                div()
                                    .text_size(px(14.))
                                    .line_height(px(18.))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(content(1.))
                                    .child(title),
                            )
                            .child(
                                div()
                                    .text_size(px(12.))
                                    .line_height(px(16.))
                                    .text_color(content(0.55))
                                    .child(note),
                            ),
                    ),
            )
            .when(editing.is_none(), |d| {
                d.child(field(
                    "browse-user-name",
                    "Name",
                    None,
                    form.input.clone().into_any_element(),
                    form.unnamed,
                ))
            })
            .when(form.unnamed, |d| {
                d.child(
                    div()
                        .mt(px(-8.))
                        .text_size(px(11.))
                        .text_color(crate::modal::danger(1.))
                        .child("A user needs a name."),
                )
            })
            .child(field(
                "browse-user-email",
                "Email",
                editing.is_none().then_some("optional, to sign in with"),
                form.email.clone().into_any_element(),
                false,
            ))
            .when(editing.is_none(), |d| {
                d.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(6.))
                        .child(
                            div()
                                .text_size(px(11.))
                                .line_height(px(14.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(content(0.7))
                                .child("Color"),
                        )
                        .child(div().flex().justify_between().children(swatches)),
                )
            })
            .child(
                div()
                    .pt(px(12.))
                    .border_t_1()
                    .border_color(content(0.08))
                    .flex()
                    .justify_end()
                    .gap(px(8.))
                    .child(
                        crate::modal::ghost_button("browse-user-cancel", "Cancel")
                            .cursor_pointer()
                            .h(px(28.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.in_main_window(cx, |this, window, cx| {
                                    this.close_browse_user_form(window, cx)
                                });
                            })),
                    )
                    .child(
                        crate::modal::primary_button("browse-user-create", confirm)
                            .cursor_pointer()
                            .h(px(28.))
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.in_main_window(cx, |this, window, cx| {
                                    this.create_browse_user(window, cx)
                                });
                            })),
                    ),
            );
        let weak = cx.weak_entity();
        Some(
            popover(
                "browse-user-form-popover",
                Anchor::Slot(form.anchor.clone()),
            )
            .side(Side::Top)
            .align(Align::Start)
            .gap(6.)
            .width(FORM_WIDTH)
            .priority(50)
            .on_dismiss(move |_, cx| {
                let _ = weak.update(cx, |this, cx| {
                    this.in_main_window(cx, |this, window, cx| {
                        this.close_browse_user_form(window, cx)
                    });
                });
            })
            .child(card)
            .into_any_element(),
        )
    }

    // ---- The user card ----

    /// The card at the foot of Browser mode's sidebar, as Chrome's profile
    /// button: the user's initial on its colour, its name and its email
    /// ("Add email" without one). A click opens the users' menu over it.
    /// In a sidebar the rail slides in, the card is that user's.
    pub(super) fn browse_user_card(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let browse = &self.workspace.browse;
        let user = browse.user(browse.active_user())?;
        let other = self.browse_live.drawing_other_user;
        let open = !other && self.menu_open(&MenuTarget::BrowseUser);
        let label = match &user.email {
            Some(email) => format!("Browser user {}, {email}", user.name),
            None => format!("Browser user {}", user.name),
        };
        let avatar = div()
            .debug_selector(|| "browse-user-avatar".into())
            .size(px(AVATAR))
            .flex_shrink_0()
            .rounded_full()
            .bg(user.tint.swatch())
            .flex()
            .items_center()
            .justify_center()
            .text_size(px(11.5))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(gpui::white())
            // The letter's line is the circle: a line height of its own
            // (the sidebar's is taller) put it low and to one side.
            .child(
                div()
                    .size(px(AVATAR))
                    .line_height(px(AVATAR))
                    .text_center()
                    .child(user_initial(&user.name)),
            );
        let detail = match &user.email {
            Some(email) => div()
                .debug_selector(|| "browse-user-card-email".into())
                .text_color(content(0.5))
                .child(email.clone()),
            None => div()
                .debug_selector(|| "browse-user-card-add-email".into())
                .text_color(content(0.32))
                .child("Add email"),
        };
        Some(
            div()
                .id("browse-user-card")
                .debug_selector(|| "browse-user-card".into())
                .role(Role::Button)
                .aria_label(label)
                .aria_expanded(open)
                .relative()
                .cursor_pointer()
                .flex_shrink_0()
                .mt(px(4.))
                .mb(px(4.))
                .h(px(CARD_HEIGHT))
                .px(px(6.))
                .rounded(px(10.))
                .flex()
                .items_center()
                .gap(px(8.))
                .when(open, |d| d.bg(content(0.08)))
                .hover(|s| s.bg(content(0.06)))
                .when(!other, |d| {
                    d.child(self.browse_live.user_card_anchor.probe())
                })
                .child(avatar)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .flex()
                        .flex_col()
                        .child(
                            div()
                                .debug_selector(|| "browse-user-card-name".into())
                                .truncate()
                                .text_size(px(12.5))
                                .line_height(px(16.))
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(content(0.85))
                                .child(user.name.clone()),
                        )
                        .child(detail.truncate().text_size(px(11.)).line_height(px(14.))),
                )
                .child(icon("chevrons-up-down", 12.).text_color(content(0.35)))
                .on_click(cx.listener(|this, _, window, cx| {
                    cx.stop_propagation();
                    this.toggle_browse_user_menu(window, cx);
                }))
                .into_any_element(),
        )
    }

    /// Opens the users' menu over the card, or closes it.
    pub(super) fn toggle_browse_user_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu_open(&MenuTarget::BrowseUser) {
            return self.close_menu(cx);
        }
        let anchor = Anchor::Slot(self.browse_live.user_card_anchor.clone());
        self.open_menu(MenuTarget::BrowseUser, anchor, window, cx);
    }

    /// The card's menu: the users, the one on screen checked; its email's
    /// sign-in, the email itself and its saved passwords; a new user and
    /// Settings' users.
    pub(super) fn browse_user_menu(&self) -> (SharedString, Vec<MenuItem>, f32, MenuStyle) {
        let browse = &self.workspace.browse;
        let active = browse.active_user();
        let users = browse.users();
        let mut items: Vec<MenuItem> = (users.iter())
            .map(|user| {
                MenuAction::new(format!("user:{}", user.index), user.name.clone())
                    .icon("dot")
                    .icon_color(user.tint.swatch())
                    .checked(user.index == active)
                    .into()
            })
            .collect();
        items.push(MenuItem::Separator);
        let email = (users.get(active)).and_then(|user| user.email.clone());
        if let Some(email) = &email {
            items.push(
                MenuAction::new("sign-in", format!("Sign in to {}", mail_name(email))).into(),
            );
        }
        items.push(
            MenuAction::new(
                "email",
                if email.is_some() {
                    "Edit Email…"
                } else {
                    "Add Email…"
                },
            )
            .into(),
        );
        items.push(MenuAction::new("passwords", "Passwords…").into());
        items.push(MenuItem::Separator);
        items.push(MenuAction::new("new-user", "New Browser User…").into());
        items.push(MenuAction::new("manage", "Manage Users…").into());
        // As wide as the card, within reason.
        let width = (self.browse_rail_width() - 12.).clamp(220., 300.);
        ("Browser users".into(), items, width, MenuStyle::Native)
    }

    pub(super) fn run_browse_user_menu(
        &mut self,
        action: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let active = self.workspace.browse.active_user();
        match action {
            "sign-in" => self.browse_open_sign_in(active, window, cx),
            "email" => self.open_browse_user_email_form(active, window, cx),
            "new-user" => {
                let anchor = self.browse_live.user_card_anchor.clone();
                self.open_user_form(None, anchor, window, cx);
            }
            "passwords" => {
                let Some(user) = self.workspace.browse.user(active) else {
                    return;
                };
                self.open_settings(crate::settings::Section::Browser, window, cx);
                if let Some(settings) = self.settings.clone() {
                    settings.update(cx, |view, cx| {
                        view.open_browser_passwords_of(user.profile, cx)
                    });
                }
            }
            "manage" => {
                self.open_settings(crate::settings::Section::Browser, window, cx);
                if let Some(settings) = self.settings.clone() {
                    settings.update(cx, |view, cx| view.open_browser_users(false, window, cx));
                }
            }
            _ => {
                if let Some(user) = (action.strip_prefix("user:")).and_then(|ix| ix.parse().ok()) {
                    self.show_browse_user(user, window, cx);
                }
            }
        }
    }

    // ---- Another user's sidebar ----

    /// The Browser sidebar of user `user` (the user on screen's for
    /// `None`), which the rail draws while it slides to or from that user.
    /// The sidebar reads the user on screen (the model's active Space, the
    /// page on screen, the rows chosen), so that user is put on screen for
    /// the drawing only and put back after: nothing is saved, focused or
    /// loaded, and the rows' fade-in and the media card are left to the
    /// user on screen's sidebar.
    pub(super) fn browse_sidebar_of(
        &mut self,
        user: Option<usize>,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let browse = &mut self.workspace.browse;
        let Some(user) =
            user.filter(|user| *user != browse.active_user() && *user < browse.user_count())
        else {
            return self.browse_sidebar(compact, cx);
        };
        let shown = browse.active_user();
        let active = browse.active;
        let selection = std::mem::take(&mut browse.selection);
        browse.model.switch_space(user);
        browse.active = (browse.model.active_tab()).and_then(|tab| browse.pane_of(tab.id));
        self.browse_live.drawing_other_user = true;
        let body = self.browse_sidebar(compact, cx);
        self.browse_live.drawing_other_user = false;
        let browse = &mut self.workspace.browse;
        browse.model.switch_space(shown);
        browse.active = active;
        browse.selection = selection;
        body
    }
}

/// `t` of the way from `from` to `to`.
fn mix_ink(from: Hsla, to: Hsla, t: f32) -> Hsla {
    let t = t.clamp(0., 1.);
    let (a, b) = (gpui::Rgba::from(from), gpui::Rgba::from(to));
    gpui::Rgba {
        r: a.r + (b.r - a.r) * t,
        g: a.g + (b.g - a.g) * t,
        b: a.b + (b.b - a.b) * t,
        a: a.a + (b.a - a.a) * t,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modes::AppMode;
    use gpui::{TestAppContext, VisualTestContext};

    fn browse_window(cx: &mut TestAppContext) -> gpui::WindowHandle<Shell> {
        cx.update(|cx| cx.set_reduce_motion(true));
        let (window, _, _) = super::super::tests::window(cx);
        window
            .update(cx, |shell, window, cx| {
                shell.workspace.classic_layout = true;
                shell.set_mode(AppMode::Browser, window, cx);
                shell.invalidate_chrome(cx);
            })
            .unwrap();
        cx.run_until_parked();
        window
    }

    /// The menu's rows as text: separators as "-", a check as "(on)".
    fn rows(shell: &Shell) -> Vec<String> {
        let (_, items, _, style) = shell.browse_user_menu();
        assert_eq!(style, MenuStyle::Native);
        (items.iter())
            .filter_map(|item| match item {
                MenuItem::Action(action) if action.checked => {
                    Some(format!("{} (on)", action.label))
                }
                MenuItem::Action(action) => Some(action.label.to_string()),
                MenuItem::Separator => Some("-".into()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn a_users_avatar_and_mail() {
        assert_eq!(user_initial("work"), "W");
        assert_eq!(user_initial("  ilo"), "I");
        assert_eq!(user_initial(""), "?");
        assert_eq!(mail_name("me@gmail.com"), "Gmail");
        assert_eq!(mail_name("me@company.test"), "Gmail");
        assert_eq!(mail_name("me@Outlook.com"), "Outlook");
    }

    #[gpui::test]
    fn a_new_user_starts_on_a_new_tab_or_its_sign_in(cx: &mut TestAppContext) {
        let window = browse_window(cx);
        window
            .update(cx, |shell, window, cx| {
                // The tabs of user `index`, by their addresses.
                let tabs = |shell: &Shell, index: usize| -> Vec<String> {
                    (shell.workspace.browse.model.all_tabs())
                        .filter(|tab| {
                            (shell.workspace.browse.pane_of(tab.id))
                                .and_then(|pane| shell.workspace.browse.user_of(pane))
                                == Some(index)
                        })
                        .map(|tab| tab.url.clone())
                        .collect()
                };
                fn create(
                    shell: &mut Shell,
                    name: &str,
                    email: &str,
                    window: &mut Window,
                    cx: &mut Context<Shell>,
                ) -> usize {
                    shell.open_browse_user_form(window, cx);
                    let form = shell.browse_live.user_form.as_ref().unwrap();
                    let (input, field) = (form.input.clone(), form.email.clone());
                    input.update(cx, |input, cx| input.set_text(name.into(), cx));
                    field.update(cx, |input, cx| input.set_text(email.into(), cx));
                    shell.create_browse_user(window, cx);
                    assert!(!shell.browse_user_form_open());
                    shell.workspace.browse.user_count() - 1
                }

                // Without an email: one new tab, the one on screen.
                let work = create(shell, "Work", "", window, cx);
                assert_eq!(shell.workspace.browse.active_user(), work);
                assert_eq!(tabs(shell, work), [String::new()]);
                let active = shell.workspace.browse.active.unwrap();
                assert_eq!(shell.workspace.browse.user_of(active), Some(work));
                assert_eq!(
                    shell
                        .workspace
                        .browse
                        .model
                        .active_tab()
                        .map(|t| t.url.as_str()),
                    Some("")
                );

                // With one: its mail's sign-in, and nothing else.
                let mail = create(shell, "Mail", " me@hotmail.com ", window, cx);
                assert_eq!(shell.workspace.browse.active_user(), mail);
                assert_eq!(
                    tabs(shell, mail),
                    [crate::modes::sign_in_url("me@hotmail.com")]
                );
                let active = shell.workspace.browse.active.unwrap();
                assert_eq!(shell.workspace.browse.user_of(active), Some(mail));
                // The first user's tabs stayed its own.
                assert_eq!(tabs(shell, work), [String::new()]);
            })
            .unwrap();
    }

    #[gpui::test]
    fn the_sidebar_card_shows_the_user_and_its_menu_edits_the_email(cx: &mut TestAppContext) {
        let window = browse_window(cx);
        let visual = &mut VisualTestContext::from_window(window.into(), cx);
        visual.run_until_parked();
        // One user without an email: its name and "Add email", under the tabs.
        let card = visual
            .debug_bounds("browse-user-card")
            .expect("the user card");
        let tabs = visual.debug_bounds("browse-tabs").expect("the tab list");
        assert!(card.top() >= tabs.bottom(), "{card:?} under {tabs:?}");
        assert!(visual.debug_bounds("browse-user-avatar").is_some());
        assert!(visual.debug_bounds("browse-user-card-add-email").is_some());
        assert!(visual.debug_bounds("browse-user-card-email").is_none());
        let first = window
            .update(visual, |shell, _, _| {
                let first = shell.workspace.browse.user(0).unwrap().name;
                assert_eq!(
                    rows(shell),
                    [
                        format!("{first} (on)").as_str(),
                        "-",
                        "Add Email…",
                        "Passwords…",
                        "-",
                        "New Browser User…",
                        "Manage Users…",
                    ]
                );
                first
            })
            .unwrap();

        // A click opens the menu over the card.
        visual.simulate_click(card.center(), gpui::Modifiers::default());
        visual.run_until_parked();
        window
            .update(visual, |shell, window, cx| {
                assert!(shell.menu_open(&MenuTarget::BrowseUser));
                // Add Email: the form for the user's email alone.
                shell.run_browse_user_menu("email", window, cx);
                assert!(!shell.menu_open(&MenuTarget::BrowseUser));
                let form = shell.browse_live.user_form.as_ref().unwrap();
                assert!(form.edit.is_some());
                let email = form.email.clone();
                email.update(cx, |input, cx| input.set_text(" me@gmail.com ".into(), cx));
                shell.create_browse_user(window, cx);
                assert!(!shell.browse_user_form_open());
                assert_eq!(shell.workspace.browse.user_count(), 1);
                let user = shell.workspace.browse.user(0).unwrap();
                assert_eq!(user.email.as_deref(), Some("me@gmail.com"));
            })
            .unwrap();
        visual.run_until_parked();
        assert!(visual.debug_bounds("browse-user-card-email").is_some());
        assert!(visual.debug_bounds("browse-user-card-add-email").is_none());
        let form = visual.debug_bounds("browse-user-form");
        assert!(form.is_none(), "the form closed");

        window
            .update(visual, |shell, window, cx| {
                // With an email: its sign-in, and Edit Email.
                let now = rows(shell);
                assert_eq!(&now[2..4], ["Sign in to Gmail", "Edit Email…"]);
                shell.run_browse_user_menu("sign-in", window, cx);
                let tab = shell.workspace.browse.model.active_tab().unwrap();
                assert_eq!(tab.url, crate::modes::sign_in_url("me@gmail.com"));
                // Edit Email starts from the address; emptied, it forgets it.
                shell.run_browse_user_menu("email", window, cx);
                let email = shell.browse_live.user_form.as_ref().unwrap().email.clone();
                assert_eq!(email.read(cx).content.to_string(), "me@gmail.com");
                email.update(cx, |input, cx| input.set_text(String::new(), cx));
                shell.create_browse_user(window, cx);
                assert_eq!(shell.workspace.browse.user(0).unwrap().email, None);

                // A second user: listed, and picked, it comes on screen.
                let work = shell.browse_add_user("Work", BrowseTint::Blue, cx).unwrap();
                assert_eq!(
                    rows(shell)[..2],
                    [format!("{first} (on)"), "Work".to_string()]
                );
                shell.run_browse_user_menu(&format!("user:{work}"), window, cx);
                assert_eq!(shell.workspace.browse.active_user(), work);
                assert_eq!(rows(shell)[1], "Work (on)");
                // New Browser User opens the form for a new user.
                shell.run_browse_user_menu("new-user", window, cx);
                let form = shell.browse_live.user_form.as_ref().unwrap();
                assert!(form.edit.is_none());
                shell.close_browse_user_form(window, cx);
                // Manage Users opens Settings at the users.
                shell.run_browse_user_menu("manage", window, cx);
                assert!(shell.settings.is_some());
                // Passwords opens Settings at the passwords of the user on screen.
                shell.run_browse_user_menu("passwords", window, cx);
                let settings = shell.settings.clone().unwrap();
                assert_eq!(
                    settings.read(cx).password_filter_for_test(),
                    Some("user-profile-2".into())
                );
            })
            .unwrap();
    }
}
