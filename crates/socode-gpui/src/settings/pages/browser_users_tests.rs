use super::*;
use crate::modes::BrowseState;
use crate::settings::{Preferences, Section};
use gpui::{
    AppContext, Bounds, TestAppContext, VisualTestContext, WindowBounds, WindowHandle,
    WindowOptions, point, size,
};
use std::rc::Rc;

/// Two users, the first one's default profile and Work, on screen.
fn users() -> Vec<BrowseUser> {
    let mut browse = BrowseState::default();
    let work = browse.add_user("Work", BrowseTint::Blue).unwrap();
    browse.switch_user(work).unwrap();
    browse.users()
}

fn window(
    users: Vec<BrowseUser>,
    active: usize,
    cx: &mut TestAppContext,
) -> (
    WindowHandle<SettingsView>,
    Rc<RefCell<Vec<BrowserUserAction>>>,
) {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let seen = asked.clone();
    let window = cx.update(|cx| {
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::new(
                    point(px(0.), px(0.)),
                    size(px(1200.), px(6000.)),
                ))),
                ..Default::default()
            },
            |_, cx| {
                cx.new(|cx| {
                    let ctx = SettingsContext {
                        browser_users: users,
                        browser_active_user: active,
                        ..Default::default()
                    };
                    let mut view =
                        SettingsView::new(Section::Browser, Preferences::default(), ctx, cx);
                    view.discovery_task = None;
                    view.discovery_loading = false;
                    cx.subscribe_self(move |_, event: &SettingsEvent, _| {
                        if let SettingsEvent::BrowserUser(action) = event {
                            seen.borrow_mut().push(action.clone());
                        }
                    })
                    .detach();
                    view
                })
            },
        )
        .unwrap()
    });
    cx.run_until_parked();
    (window, asked)
}

fn click(visual: &mut VisualTestContext, selector: &'static str) {
    let at = visual
        .debug_bounds(selector)
        .unwrap_or_else(|| panic!("{selector} is not drawn"))
        .center();
    visual.simulate_click(at, Default::default());
    visual.run_until_parked();
}

#[gpui::test]
fn users_are_listed_moved_shown_and_removed_but_the_first_stays(cx: &mut TestAppContext) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let users = users();
    let (default, work) = (users[0].profile, users[1].profile);
    let (window, asked) = window(users, 1, cx);
    let visual = &mut VisualTestContext::from_window(window.into(), cx);
    assert!(visual.debug_bounds("browser-user-name-default").is_some());
    assert!(
        visual
            .debug_bounds("browser-user-name-user-profile-2")
            .is_some()
    );
    // The first user cannot go up, nor be removed; the last cannot go down.
    click(visual, "browser-user-up-default");
    click(visual, "browser-user-remove-default");
    click(visual, "browser-user-down-user-profile-2");
    assert!(asked.borrow().is_empty(), "{:?}", asked.borrow());

    click(visual, "browser-user-down-default");
    click(visual, "browser-user-up-user-profile-2");
    click(visual, "browser-user-show-default");
    click(visual, "browser-user-remove-user-profile-2");
    assert_eq!(
        *asked.borrow(),
        [
            BrowserUserAction::Move(default, 1),
            BrowserUserAction::Move(work, 0),
            BrowserUserAction::Show(default),
            BrowserUserAction::Remove(work),
        ]
    );
}

#[gpui::test]
fn a_user_takes_a_color_and_a_name_typed_in_its_row(cx: &mut TestAppContext) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let users = users();
    let work = users[1].profile;
    let (window, asked) = window(users.clone(), 1, cx);
    let visual = &mut VisualTestContext::from_window(window.into(), cx);
    click(visual, "settings-select-browser-user-tint-user-profile-2");
    // Teal: the third of the colours.
    click(visual, "settings-option-browser-user-tint-user-profile-2-2");
    window
        .update(visual, |view, _, cx| {
            let input = view.fields[user_id("browser-user-name", work)].clone();
            assert_eq!(input.read(cx).content.to_string(), "Work");
            input.update(cx, |input, cx| input.set_text("  Clients ".into(), cx));
        })
        .unwrap();
    visual.run_until_parked();
    // An edited name offers its check, which saves it trimmed.
    click(visual, "browser-user-save-user-profile-2");
    assert_eq!(
        *asked.borrow(),
        [
            BrowserUserAction::Tint(work, BrowseTint::Teal),
            BrowserUserAction::Rename(work, "Clients".into()),
        ]
    );
    // The shell renamed it: the field keeps the name; an emptied field
    // gets the name back without asking.
    window
        .update(visual, |view, _, cx| {
            let mut renamed = users.clone();
            renamed[1].name = "Clients".into();
            let ctx = SettingsContext {
                browser_users: renamed,
                browser_active_user: 1,
                ..Default::default()
            };
            view.set_context(ctx, cx);
            let input = view.fields[user_id("browser-user-name", work)].clone();
            assert_eq!(input.read(cx).content.to_string(), "Clients");
            input.update(cx, |input, cx| input.set_text(" ".into(), cx));
            view.rename_browser_user(work, cx);
            assert_eq!(input.read(cx).content.to_string(), "Clients");
        })
        .unwrap();
    assert_eq!(asked.borrow().len(), 2);
}

#[gpui::test]
fn a_new_user_takes_a_name_and_the_first_free_color(cx: &mut TestAppContext) {
    if !cfg!(target_os = "macos") {
        return;
    }
    let (window, asked) = window(users(), 0, cx);
    let visual = &mut VisualTestContext::from_window(window.into(), cx);
    // Nothing typed: nothing to add.
    click(visual, "browser-user-add");
    assert!(asked.borrow().is_empty());
    window
        .update(visual, |view, window, cx| {
            view.open_browser_users(true, window, cx);
            let input = view.fields[NEW_NAME].clone();
            assert!(input.read(cx).focus_handle(cx).is_focused(window));
            assert_eq!(view.revealed.as_deref(), Some("browser-users-new"));
            input.update(cx, |input, cx| input.set_text("Personal".into(), cx));
        })
        .unwrap();
    visual.run_until_parked();
    click(visual, "browser-user-add");
    // Violet and Blue are taken.
    assert_eq!(
        *asked.borrow(),
        [BrowserUserAction::Add {
            name: "Personal".into(),
            tint: BrowseTint::Teal,
        }]
    );
    window
        .update(visual, |view, _, cx| {
            assert!(view.fields[NEW_NAME].read(cx).content.is_empty());
        })
        .unwrap();
}

#[gpui::test]
fn without_users_there_is_no_users_group(cx: &mut TestAppContext) {
    let (_window, _) = window(Vec::new(), 0, cx);
    let visual = &mut VisualTestContext::from_window(_window.into(), cx);
    assert!(visual.debug_bounds("browser-user-add").is_none());
}

#[test]
fn a_new_user_takes_the_first_color_nobody_has() {
    let users = users();
    assert_eq!(free_tint(&users), BrowseTint::Teal);
    assert_eq!(free_tint(&[]), BrowseTint::Violet);
}
