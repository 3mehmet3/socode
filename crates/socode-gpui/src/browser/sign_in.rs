//! Signing in as the browser user (docs/native/modes.md §"Signing in as the
//! user"). A browser user may have an email ([`crate::modes::BrowseUser`]);
//! the shell gives it to the user's pages ([`BrowserPage::set_user_email`]),
//! never to a project's.
//!
//! - On a Google site ([`google_site`]: YouTube and a few of Google's own
//!   hosts) whose profile has no Google session ([`has_google_session`]),
//!   a bar asks "Sign in to <site> as <email>?". **Sign in** opens Google's
//!   sign-in with the address filled in, going back to the page after it
//!   ([`sign_in_url_for`]); **Not now** keeps it away from that site for the
//!   user until the app quits. Outlook addresses are Microsoft accounts,
//!   whose sign-in state has no simple test: they are not offered.
//! - On any other sign-in form without a saved login, "Fill as <email>"
//!   fills the user name field (`browser_passwords.rs`, [`offers_email_fill`]).
//!
//! Neither sends the email anywhere before the user's click: the check reads
//! the profile's cookies through the page's own CDP session, and the bar is
//! the app's, not the page's.
use super::*;

/// Google's cookies of a signed-in session (on `.google.com`, and
/// YouTube's own on `.youtube.com`): `SID` and its secure twins. Google
/// deletes them on signing out; `NID`, `AEC` and consent cookies, which
/// anyone gets, are not among them.
const GOOGLE_SESSION_COOKIES: [&str; 3] = ["SID", "__Secure-1PSID", "__Secure-3PSID"];

/// Where those cookies are read from (`Network.getCookies`).
const GOOGLE_COOKIE_URLS: [&str; 3] = [
    "https://accounts.google.com/",
    "https://www.google.com/",
    "https://www.youtube.com/",
];

/// The Google hosts the bar shows on, besides `google.com` itself: the
/// everyday ones only, so consent, support and developer pages stay quiet.
const GOOGLE_HOSTS: [(&str, &str); 8] = [
    ("mail.google.com", "Gmail"),
    ("drive.google.com", "Google Drive"),
    ("docs.google.com", "Google Docs"),
    ("calendar.google.com", "Google Calendar"),
    ("meet.google.com", "Google Meet"),
    ("photos.google.com", "Google Photos"),
    ("keep.google.com", "Google Keep"),
    ("contacts.google.com", "Google Contacts"),
];

/// A Google site the bar may show on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GoogleSite {
    /// What "Not now" is kept by: the host without `www.` or `m.`.
    pub key: String,
    /// What the bar calls it.
    pub name: &'static str,
    /// Google's name for the service, for its sign-in page.
    pub service: Option<&'static str>,
    /// A YouTube site: the sign-in goes back through YouTube's own
    /// `/signin`, which takes the session over to `youtube.com`.
    pub youtube: bool,
}

/// The Google site `url` is on, if the bar may show there: `google.com`
/// (with `www.`), the hosts of [`GOOGLE_HOSTS`], and `youtube.com` (with
/// `www.` and `m.`) and `music.youtube.com`, over https. Never the sign-in
/// pages (`accounts.google.com`, `accounts.youtube.com`).
pub(super) fn google_site(url: &str) -> Option<GoogleSite> {
    let parsed = url::Url::parse(url).ok()?;
    if parsed.scheme() != "https" {
        return None;
    }
    let host = parsed.host_str()?.to_ascii_lowercase();
    let host = host.trim_end_matches('.');
    let site = |key: &str, name, service, youtube| GoogleSite {
        key: key.to_owned(),
        name,
        service,
        youtube,
    };
    Some(match host {
        "youtube.com" | "www.youtube.com" | "m.youtube.com" => {
            site("youtube.com", "YouTube", Some("youtube"), true)
        }
        "music.youtube.com" => site(host, "YouTube Music", Some("youtube"), true),
        "google.com" | "www.google.com" => site("google.com", "Google", None, false),
        _ => {
            let (host, name) = GOOGLE_HOSTS.iter().find(|(h, _)| *h == host)?;
            let service = (*host == "mail.google.com").then_some("mail");
            site(host, name, service, false)
        }
    })
}

/// Whether `email` may be offered at Google: an address, and not one of
/// Outlook's (Microsoft accounts).
pub(super) fn google_address(email: &str) -> bool {
    let email = email.trim();
    email.contains('@') && !crate::modes::outlook_address(email)
}

/// Whether the bar may ask on `url` before the cookies are read: a Google
/// site, a Google address, and no "Not now" for the site yet.
pub(super) fn may_offer(
    url: &str,
    email: Option<&str>,
    declined: impl Fn(&str) -> bool,
) -> Option<GoogleSite> {
    let site = google_site(url)?;
    (email.is_some_and(google_address) && !declined(&site.key)).then_some(site)
}

/// Whether `Network.getCookies`' answer holds a Google session
/// ([`GOOGLE_SESSION_COOKIES`] with a value, on `google.com` or
/// `youtube.com`).
pub(super) fn has_google_session(answer: &serde_json::Value) -> bool {
    let Some(cookies) = answer["cookies"].as_array() else {
        return false;
    };
    cookies.iter().any(|cookie| {
        let name = cookie["name"].as_str().unwrap_or("");
        let value = cookie["value"].as_str().unwrap_or("");
        let domain = (cookie["domain"].as_str().unwrap_or(""))
            .trim_start_matches('.')
            .to_ascii_lowercase();
        let ours = ["google.com", "youtube.com"]
            .iter()
            .any(|d| domain == *d || domain.ends_with(&format!(".{d}")));
        GOOGLE_SESSION_COOKIES.contains(&name) && !value.is_empty() && ours
    })
}

/// Google's sign-in for `email` from the page at `url` on `site`, going
/// back to the page (through YouTube's `/signin` for YouTube).
pub(super) fn sign_in_url_for(site: &GoogleSite, url: &str, email: &str) -> String {
    let back = if site.youtube {
        let next: String = url::form_urlencoded::byte_serialize(url.as_bytes()).collect();
        format!("https://www.youtube.com/signin?action_handle_signin=true&app=desktop&next={next}")
    } else {
        url.to_owned()
    };
    crate::modes::google_sign_in_url(email, site.service, &back)
}

/// Whether a focused sign-in field offers "Fill as <email>": a user name
/// field (never a password field), a user with an email, and a site
/// known to have no saved login (`logins_known`: the vault could say).
pub(super) fn offers_email_fill(
    username_field: bool,
    email: Option<&str>,
    saved_logins: usize,
    logins_known: bool,
) -> bool {
    username_field
        && email.is_some_and(|e| !e.trim().is_empty())
        && saved_logins == 0
        && logins_known
}

/// The sites each user said "Not now" to this run, by the user's profile
/// store and the site's key.
#[derive(Default)]
struct Declined(std::collections::HashSet<(String, String)>);
impl Global for Declined {}

fn declined(store: &str, site: &str, cx: &App) -> bool {
    cx.try_global::<Declined>()
        .is_some_and(|d| d.0.contains(&(store.to_owned(), site.to_owned())))
}

/// The bar's question.
#[derive(Clone, Debug)]
struct Offer {
    site: GoogleSite,
    email: String,
    store: String,
}

/// A page's sign-in offer.
#[derive(Default)]
pub(super) struct PageSignIn {
    /// The user's email ([`BrowserPage::set_user_email`]).
    email: Option<String>,
    offer: Option<Offer>,
    /// The address the last cookie check was made for.
    checked: Option<String>,
    checking: Option<gpui::Task<()>>,
}

impl BrowserPage {
    /// The email of the browser user whose page this is; `None` for any
    /// other page. The shell sets it, and again when it changes.
    pub(crate) fn set_user_email(&mut self, email: Option<String>, cx: &mut Context<Self>) {
        let email = email.filter(|e| !e.trim().is_empty());
        if self.sign_in.email == email {
            return;
        }
        self.sign_in.email = email;
        self.sign_in.offer = None;
        self.sign_in.checked = None;
        self.sign_in.checking = None;
        self.check_sign_in(cx);
        cx.notify();
    }

    pub(super) fn user_email(&self) -> Option<&str> {
        self.sign_in.email.as_deref()
    }

    /// The page committed `url`: the offer follows it, read afresh (a
    /// sign-in elsewhere comes back to the same address).
    pub(super) fn sign_in_follow_address(&mut self, url: &str, cx: &mut Context<Self>) {
        self.sign_in.checked = None;
        self.check_sign_in_at(url.to_owned(), cx);
    }

    /// Checks the page's address once (a load ended: the first commit may
    /// have come before the page's CDP session).
    pub(super) fn check_sign_in(&mut self, cx: &mut Context<Self>) {
        self.check_sign_in_at(self.url.clone(), cx);
    }

    fn check_sign_in_at(&mut self, url: String, cx: &mut Context<Self>) {
        if self.sign_in.checked.as_deref() == Some(url.as_str()) {
            return;
        }
        let store = history::store_name(&self.host.options.borrow().profile);
        let site = store.as_deref().and_then(|store| {
            may_offer(&url, self.sign_in.email.as_deref(), |site| {
                declined(store, site, cx)
            })
        });
        let (Some(site), Some(store), Some(email)) = (site, store, self.sign_in.email.clone())
        else {
            self.sign_in.checking = None;
            if self.sign_in.offer.take().is_some() {
                cx.notify();
            }
            return;
        };
        if (self.sign_in.offer.as_ref()).is_some_and(|o| o.site.key != site.key) {
            self.sign_in.offer = None;
            cx.notify();
        }
        // No session to ask yet: the load's end asks again.
        let Some(cdp) = self.cdp() else { return };
        self.sign_in.checked = Some(url);
        let cookies = cdp.call(
            "Network.getCookies",
            serde_json::json!({ "urls": GOOGLE_COOKIE_URLS }),
            None,
        );
        self.sign_in.checking = Some(cx.spawn(async move |this, cx| {
            // Unread, the user may be signed in: no bar.
            let signed_in = match cookies.await {
                Ok(answer) => has_google_session(&answer),
                Err(_) => true,
            };
            let _ = this.update(cx, |page, cx| {
                page.sign_in.checking = None;
                page.sign_in_checked(Offer { site, email, store }, signed_in, cx);
            });
        }));
    }

    /// The cookies were read: the bar asks unless the profile is signed in,
    /// or the page, its user's email or the user's answer changed meanwhile.
    fn sign_in_checked(&mut self, offer: Offer, signed_in: bool, cx: &mut Context<Self>) {
        let still = google_site(&self.url).is_some_and(|s| s.key == offer.site.key)
            && self.sign_in.email.as_deref() == Some(offer.email.as_str())
            && !declined(&offer.store, &offer.site.key, cx);
        self.sign_in.offer = (still && !signed_in).then_some(offer);
        cx.notify();
    }

    /// The bar's Sign in: Google's sign-in with the email filled in.
    fn sign_in_accepted(&mut self, cx: &mut Context<Self>) {
        let Some(offer) = self.sign_in.offer.take() else {
            return;
        };
        let url = sign_in_url_for(&offer.site, &self.url, &offer.email);
        self.load(url, cx);
        cx.notify();
    }

    /// The bar's Not now: the site asks this user no more this run.
    fn sign_in_declined(&mut self, cx: &mut Context<Self>) {
        let Some(offer) = self.sign_in.offer.take() else {
            return;
        };
        cx.default_global::<Declined>()
            .0
            .insert((offer.store, offer.site.key));
        cx.notify();
    }

    /// "Sign in to <site> as <email>?" over the page.
    pub(super) fn sign_in_bar(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let offer = self.sign_in.offer.as_ref()?;
        // The page moved on to another site meanwhile.
        if google_site(&self.url).is_none_or(|s| s.key != offer.site.key) {
            return None;
        }
        Some(
            sites::bar()
                .id("browser-sign-in-bar")
                .child(icon("account-user", 14.).text_color(content(0.6)))
                .child(div().flex_1().min_w_0().text_size(px(12.)).child(format!(
                    "Sign in to {} as {}?",
                    offer.site.name, offer.email
                )))
                .child(
                    modal::ghost_button("browser-sign-in-not-now", "Not now")
                        .h(px(26.))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.sign_in_declined(cx))),
                )
                .child(
                    modal::primary_button("browser-sign-in", "Sign in")
                        .h(px(26.))
                        .cursor_pointer()
                        .on_click(cx.listener(|this, _, _, cx| this.sign_in_accepted(cx))),
                )
                .into_any_element(),
        )
    }

    #[cfg(test)]
    fn sign_in_offer_for_test(&self) -> Option<(String, String)> {
        let offer = self.sign_in.offer.as_ref()?;
        Some((offer.site.key.clone(), offer.email.clone()))
    }

    /// As if the cookies of the page's address were read.
    #[cfg(test)]
    fn sign_in_checked_for_test(&mut self, signed_in: bool, cx: &mut Context<Self>) {
        let site = google_site(&self.url).unwrap();
        let email = self.sign_in.email.clone().unwrap();
        let store = history::store_name(&self.host.options.borrow().profile).unwrap();
        self.sign_in_checked(Offer { site, email, store }, signed_in, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_bar_shows_on_a_few_google_sites_only() {
        let key = |url: &str| google_site(url).map(|s| s.key);
        for (url, site) in [
            ("https://www.youtube.com/watch?v=1", "youtube.com"),
            ("https://m.youtube.com/", "youtube.com"),
            ("https://youtube.com/", "youtube.com"),
            ("https://music.youtube.com/", "music.youtube.com"),
            ("https://www.google.com/search?q=a", "google.com"),
            ("https://google.com/", "google.com"),
            ("https://mail.google.com/mail/u/0/", "mail.google.com"),
            ("https://docs.google.com/document/d/1", "docs.google.com"),
            ("https://Drive.Google.com./drive", "drive.google.com"),
            ("https://calendar.google.com/", "calendar.google.com"),
            ("https://meet.google.com/abc", "meet.google.com"),
        ] {
            assert_eq!(key(url).as_deref(), Some(site), "{url}");
        }
        for url in [
            // The sign-in pages themselves.
            "https://accounts.google.com/ServiceLogin?Email=a",
            "https://accounts.youtube.com/accounts/SetSID",
            // Not on the list, or not Google's.
            "https://consent.google.com/ml",
            "https://support.google.com/",
            "https://notyoutube.com/",
            "https://youtube.com.example/",
            "https://google.com.tr/",
            // Not over https.
            "http://www.youtube.com/",
            "about:blank",
            "not a url",
        ] {
            assert_eq!(key(url), None, "{url}");
        }
        let youtube = google_site("https://www.youtube.com/").unwrap();
        assert_eq!(
            (youtube.name, youtube.service),
            ("YouTube", Some("youtube"))
        );
        let gmail = google_site("https://mail.google.com/").unwrap();
        assert_eq!((gmail.name, gmail.service), ("Gmail", Some("mail")));
    }

    #[test]
    fn only_a_users_google_address_is_offered_where_not_declined() {
        let none = |_: &str| false;
        let url = "https://www.youtube.com/";
        assert!(may_offer(url, Some("me@gmail.com"), none).is_some());
        assert!(may_offer(url, Some("me@company.example"), none).is_some());
        // No email: never.
        assert!(may_offer(url, None, none).is_none());
        assert!(may_offer(url, Some("  "), none).is_none());
        // Outlook's addresses are Microsoft accounts.
        assert!(may_offer(url, Some("me@hotmail.com"), none).is_none());
        // "Not now" for the site.
        assert!(may_offer(url, Some("me@gmail.com"), |s| s == "youtube.com").is_none());
        assert!(
            may_offer("https://mail.google.com/", Some("me@gmail.com"), |s| s
                == "youtube.com")
            .is_some()
        );
        // The sign-in page.
        assert!(may_offer("https://accounts.google.com/", Some("me@gmail.com"), none).is_none());
    }

    #[test]
    fn a_session_is_googles_sid_cookies_with_a_value() {
        let cookies = |list: serde_json::Value| json!({ "cookies": list });
        assert!(!has_google_session(&cookies(json!([]))));
        assert!(!has_google_session(&json!({})));
        // Anyone's cookies.
        assert!(!has_google_session(&cookies(json!([
            {"name": "NID", "value": "x", "domain": ".google.com"},
            {"name": "AEC", "value": "x", "domain": ".google.com"},
            {"name": "__Host-GAPS", "value": "x", "domain": "accounts.google.com"},
            {"name": "VISITOR_INFO1_LIVE", "value": "x", "domain": ".youtube.com"},
        ]))));
        assert!(has_google_session(&cookies(json!([
            {"name": "SID", "value": "abc", "domain": ".google.com"},
        ]))));
        assert!(has_google_session(&cookies(json!([
            {"name": "__Secure-1PSID", "value": "abc", "domain": ".youtube.com"},
        ]))));
        // Empty, or another site's cookie of the same name.
        assert!(!has_google_session(&cookies(json!([
            {"name": "SID", "value": "", "domain": ".google.com"},
            {"name": "SID", "value": "abc", "domain": "notgoogle.com"},
        ]))));
    }

    #[test]
    fn sign_in_goes_back_to_the_page() {
        let drive = google_site("https://drive.google.com/drive/").unwrap();
        assert_eq!(
            sign_in_url_for(&drive, "https://drive.google.com/drive/", "me@gmail.com"),
            "https://accounts.google.com/ServiceLogin?continue=\
             https%3A%2F%2Fdrive.google.com%2Fdrive%2F&Email=me%40gmail.com"
        );
        let youtube = google_site("https://www.youtube.com/").unwrap();
        let url = sign_in_url_for(
            &youtube,
            "https://www.youtube.com/watch?v=a&t=1",
            "me@gmail.com",
        );
        assert_eq!(
            url,
            "https://accounts.google.com/ServiceLogin?service=youtube&continue=\
             https%3A%2F%2Fwww.youtube.com%2Fsignin%3Faction_handle_signin%3Dtrue\
             %26app%3Ddesktop%26next%3Dhttps%253A%252F%252Fwww.youtube.com%252Fwatch\
             %253Fv%253Da%2526t%253D1&Email=me%40gmail.com"
        );
    }

    #[gpui::test]
    fn the_bar_asks_until_signed_in_or_not_now(cx: &mut gpui::TestAppContext) {
        let page = |url: &str, cx: &mut gpui::TestAppContext| {
            cx.new(|cx| BrowserPage::new(url.into(), String::new(), 100, "/tmp".into(), cx))
        };
        let youtube = page("https://www.youtube.com/", cx);
        youtube.update(cx, |page, cx| {
            page.set_user_email(Some("me@gmail.com".into()), cx);
            // No CDP session to read the cookies with: nothing.
            page.sign_in_follow_address("https://www.youtube.com/", cx);
            assert_eq!(page.sign_in_offer_for_test(), None);
            page.sign_in_checked_for_test(true, cx);
            assert_eq!(page.sign_in_offer_for_test(), None, "signed in");
            page.sign_in_checked_for_test(false, cx);
            assert_eq!(
                page.sign_in_offer_for_test(),
                Some(("youtube.com".into(), "me@gmail.com".into()))
            );
            // Another site of the page's: the bar goes.
            page.sign_in_follow_address("https://example.com/", cx);
            assert_eq!(page.sign_in_offer_for_test(), None);
            page.url = "https://m.youtube.com/".into();
            page.sign_in_checked_for_test(false, cx);
            page.sign_in_declined(cx);
            assert_eq!(page.sign_in_offer_for_test(), None);
            page.sign_in_checked_for_test(false, cx);
            assert_eq!(page.sign_in_offer_for_test(), None, "not now, this run");
            // The user's email forgotten: never.
            page.url = "https://mail.google.com/".into();
            page.sign_in_checked_for_test(false, cx);
            assert!(page.sign_in_offer_for_test().is_some(), "another site");
            page.set_user_email(None, cx);
            assert_eq!(page.sign_in_offer_for_test(), None);
        });
    }

    #[test]
    fn the_email_is_offered_for_a_user_name_field_without_saved_logins() {
        let email = Some("me@gmail.com");
        assert!(offers_email_fill(true, email, 0, true));
        // A password field: never.
        assert!(!offers_email_fill(false, email, 0, true));
        // No email.
        assert!(!offers_email_fill(true, None, 0, true));
        assert!(!offers_email_fill(true, Some(""), 0, true));
        // Saved logins are offered instead, or may be once the vault opens.
        assert!(!offers_email_fill(true, email, 1, true));
        assert!(!offers_email_fill(true, email, 0, false));
    }
}
