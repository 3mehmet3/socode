//! Browser users on the rail (docs/native/modes.md §Switching, "Browser
//! users"): the mode bar's dots, one per user, beside Browser's label, and
//! the "+" after them that opens the New Browser User form; and the
//! sidebar of a user other than the one on screen, which the rail draws
//! while it slides between users. The users themselves are
//! `BrowseState`'s; the changes go through the shell's `browse_*_user`.
use super::*;
use crate::modes::BrowseTint;
use gpui::{FocusHandle, Hsla};

/// A dot's room on the bar and its mark; the "+"'s room; a row's height.
const DOT_SLOT: f32 = 9.;
const DOT: f32 = 5.;
const COMPACT_DOT_SLOT: f32 = 5.;
const COMPACT_DOT: f32 = 3.;
const ADD_SLOT: f32 = 13.;
const ROW_HEIGHT: f32 = 16.;
/// The form's width and its colour swatches.
const FORM_WIDTH: f32 = 264.;
const SWATCH: f32 = 22.;

/// The New Browser User form, while it is open: a name and a colour.
pub(super) struct UserForm {
    pub(super) input: Entity<input::Input>,
    /// The email account the user signs in with; optional.
    email: Entity<input::Input>,
    tint: BrowseTint,
    /// Create was pressed without a name.
    unnamed: bool,
    _events: Vec<Subscription>,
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
        self.close_menu(cx);
        let input = cx.new(|cx| {
            let mut input = input::Input::field("Name", "Name", content(0.35), cx);
            input.set_font_size(13.);
            input
        });
        let email = cx.new(|cx| {
            let mut input = input::Input::field(
                "Email",
                "Email to sign in with (optional)",
                content(0.35),
                cx,
            );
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
            cx.subscribe(&input, |this, _, _: &input::Changed, cx| {
                if let Some(form) = &mut this.browse_live.user_form
                    && std::mem::take(&mut form.unnamed)
                {
                    cx.notify();
                }
            }),
        ];
        let focus = input.read(cx).focus_handle(cx);
        self.browse_live.user_form = Some(UserForm {
            input,
            email,
            tint,
            unnamed: false,
            _events: events,
        });
        window.focus(&focus, cx);
        // An open child window (a menu picked it) takes it there too.
        self.focus_in_browse_overlay(focus, cx);
        self.invalidate_chrome(cx);
        cx.notify();
    }

    pub(super) fn browse_user_form_open(&self) -> bool {
        self.browse_live.user_form.is_some()
    }

    /// The form's field, for the child window's keyboard.
    pub(super) fn browse_user_form_focus(&self, cx: &App) -> Option<FocusHandle> {
        (self.browse_live.user_form.as_ref()).map(|form| form.input.read(cx).focus_handle(cx))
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
    /// page with the address filled in. Without a name the form stays and
    /// says so.
    pub(super) fn create_browse_user(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(form) = &self.browse_live.user_form else {
            return;
        };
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

    /// The form, over Browser's button. In Browser mode it draws in the
    /// child window (§Overlays); elsewhere in the main one, where the
    /// popover covers any page under it.
    pub(super) fn browse_user_form_layer(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let form = self.browse_live.user_form.as_ref()?;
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
        let card = div()
            .id("browse-user-form")
            .debug_selector(|| "browse-user-form".into())
            .p(px(14.))
            .flex()
            .flex_col()
            .gap(px(10.))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .capture_action(cx.listener(|this, _: &DismissMenu, _, cx| {
                cx.stop_propagation();
                this.in_main_window(cx, |this, window, cx| {
                    this.close_browse_user_form(window, cx)
                });
            }))
            // The child window has no Workspace keys: Esc is read here.
            .on_key_down(cx.listener(|this, event: &gpui::KeyDownEvent, _, cx| {
                if event.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.in_main_window(cx, |this, window, cx| {
                        this.close_browse_user_form(window, cx)
                    });
                }
            }))
            .child(
                div()
                    .text_size(px(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(content(1.))
                    .child("New Browser User"),
            )
            .child(
                div()
                    .text_size(px(12.))
                    .line_height(px(16.))
                    .text_color(content(0.55))
                    .child("Its own tabs, sign-ins, history and passwords."),
            )
            .child(
                div()
                    .debug_selector(|| "browse-user-name".into())
                    .h(px(30.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .rounded(px(7.))
                    .bg(content(0.06))
                    .border_1()
                    .border_color(if form.unnamed {
                        crate::modal::danger(0.8)
                    } else {
                        outline
                    })
                    .text_size(px(13.))
                    .text_color(content(1.))
                    .child(form.input.clone()),
            )
            .child(
                div()
                    .debug_selector(|| "browse-user-email".into())
                    .h(px(30.))
                    .px(px(8.))
                    .flex()
                    .items_center()
                    .rounded(px(7.))
                    .bg(content(0.06))
                    .border_1()
                    .border_color(outline)
                    .text_size(px(13.))
                    .text_color(content(1.))
                    .child(form.email.clone()),
            )
            .when(form.unnamed, |d| {
                d.child(
                    div()
                        .text_size(px(12.))
                        .text_color(crate::modal::danger(1.))
                        .child("A user needs a name."),
                )
            })
            .child(div().flex().justify_between().children(swatches))
            .child(
                div()
                    .mt(px(4.))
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
                        crate::modal::primary_button("browse-user-create", "Create")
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
                Anchor::Slot(self.browse_live.user_anchor.clone()),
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
