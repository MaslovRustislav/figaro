use serde::{Deserialize, Serialize};

const MOST: usize = 20;
const KEPT_FOR: u64 = 7 * 24 * 3600;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Page {
    pub url: String,
    pub title: String,
    pub own: bool,
    pub at: u64,
}

/// Where the tab in front stands: in which window, which one, and of how many.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub window: usize,
    pub nth: usize,
    pub of: usize,
}

impl Stand {
    /// Another tab came to the front that had been there: not a page the tab went on to, and not
    /// one a link opened beside it.
    fn switched(self, to: Stand) -> bool {
        self.window != to.window || (self.nth != to.nth && to.of != self.of + 1)
    }
}

#[derive(Default, Debug)]
pub struct Own {
    at: Option<String>,
    sure: bool,
    /// Where the tab of `at` stood when it was last looked at.
    stood: Option<Stand>,
    pages: Vec<Page>,
}

fn place(url: &str) -> Option<&str> {
    let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
    rest.split(['/', '?', '#']).next()?.rsplit('@').next()
}

fn host(url: &str) -> Option<String> {
    let place = place(url)?.to_lowercase();
    let name = place.split(':').next()?;
    let name = name.strip_prefix("www.").unwrap_or(name);
    if name.is_empty() {
        return None;
    }
    Some(if on_this_computer(name) { place } else { name.to_string() })
}

fn on_this_computer(name: &str) -> bool {
    name == "localhost" || name == "0.0.0.0" || name.ends_with(".localhost") || (name.starts_with("127.") && name.split('.').all(|n| n.parse::<u8>().is_ok()))
}

fn same_site(a: &str, b: &str) -> bool {
    host(a).is_some_and(|a| host(b) == Some(a))
}

pub fn same_address(a: &str, b: &str) -> bool {
    let bare = |url: &str| {
        let rest = url.strip_prefix("https://").or_else(|| url.strip_prefix("http://"))?;
        let place = place(url)?.to_lowercase();
        let tail = rest[rest.find(['/', '?', '#']).unwrap_or(rest.len())..].trim_end_matches(['#', '?']);
        let (path, more) = tail.split_at(tail.find(['?', '#']).unwrap_or(tail.len()));
        Some((place.strip_prefix("www.").unwrap_or(&place).to_string(), path.trim_end_matches('/').to_string(), more.to_string()))
    };
    bare(a).is_some_and(|a| bare(b) == Some(a))
}

pub fn is_tab_of(tab: &str, window: &str) -> bool {
    let tab = tab.trim();
    !tab.is_empty() && window.trim().strip_prefix(tab).is_some_and(|rest| rest.is_empty() || [" - ", " – ", " — "].iter().any(|d| rest.starts_with(d)))
}

impl Own {
    pub const fn none() -> Own {
        Own { at: None, sure: false, stood: None, pages: Vec::new() }
    }

    pub fn load(&mut self, file: &std::path::Path, now: u64) {
        let kept: Vec<Page> = std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
        self.pages = kept.into_iter().filter(|p| p.own && now.saturating_sub(p.at) < KEPT_FOR).collect();
    }

    pub fn save(&self, file: &std::path::Path) {
        let own: Vec<&Page> = self.pages.iter().filter(|p| p.own).collect();
        if let Ok(b) = serde_json::to_vec(&own) {
            let _ = crate::datadir::write_whole(file, &b, true);
        }
    }

    fn put(&mut self, page: Page) {
        self.pages.retain(|p| p.url != page.url);
        self.pages.push(page);
        let over = self.pages.len().saturating_sub(MOST);
        self.pages.drain(..over);
    }

    pub fn opened(&mut self, url: &str, now: u64) -> bool {
        self.put(Page { url: url.into(), title: String::new(), own: true, at: now });
        (self.at, self.sure, self.stood) = (Some(url.to_string()), true, None);
        true
    }

    pub fn moved(&mut self, from: &str, url: &str, now: u64) -> bool {
        self.pages.retain(|p| p.url != from);
        self.opened(url, now)
    }

    pub fn new_task(&mut self) {
        self.sure = false;
    }

    fn is_last(&self, page: &str) -> bool {
        self.sure && self.at.as_deref().is_some_and(|at| same_site(at, page))
    }

    /// A page looked at before is whose it was then; a new one of the same site is Figaro's.
    fn is(&self, page: &str) -> bool {
        self.pages.iter().find(|p| p.url == page).map_or_else(|| self.is_last(page), |p| p.own)
    }

    /// `stands` is asked only when the page may be Figaro's: it reads the tabs of the window.
    /// `Err`: another page is in front by now, so nothing is learned of this one.
    pub fn seen(&mut self, page: &str, title: &str, now: u64, stands: impl FnOnce() -> Result<Option<Stand>, ()>) -> bool {
        let placed = self.stood.is_some() || self.at.as_deref() != Some(page);
        if host(page).is_none() || placed && self.pages.last().is_some_and(|p| p.url == page && p.title == title) {
            return false;
        }
        let whose = self.pages.iter().find(|p| p.url == page).map(|p| p.own);
        let stand = match if whose == Some(true) || self.is_last(page) { stands() } else { Ok(None) } {
            Ok(s) => s,
            Err(()) => return false,
        };
        // the person's tab of the same site is theirs, whoever went to it
        let goes_on = self.is_last(page)
            && match (self.stood, stand) {
                (Some(was), Some(is)) => !was.switched(is),
                // this browser does not tell its tabs: a page not met before is taken for the next one
                (None, None) => whose != Some(false),
                _ => false,
            };
        let own = whose == Some(true) || goes_on;
        if goes_on {
            let last = self.at.take();
            self.pages.retain(|p| Some(&p.url) != last.as_ref());
        }
        if own {
            (self.at, self.sure, self.stood) = (Some(page.to_string()), true, stand);
        }
        self.put(Page { url: page.into(), title: title.into(), own, at: now });
        own
    }

    /// May the page in front give way to `url`? It is looked at first if a step before in the same
    /// plan brought it, and the same address in a tab of the person's is theirs.
    pub fn gives_way(&mut self, url: &str, page: &str, now: u64, stands: impl Fn() -> Result<Option<Stand>, ()>) -> bool {
        if !self.pages.iter().any(|p| p.url == page) {
            self.seen(page, "", now, &stands);
        }
        let there = |was: Stand| match stands() {
            Ok(Some(is)) => was.window == is.window && (was.nth == is.nth || was.of != is.of),
            Ok(None) => true,
            Err(()) => false,
        };
        self.takes(url, page) && self.stands_at(page).is_none_or(there)
    }

    /// Where its tab stood when it showed this page.
    pub fn stands_at(&self, page: &str) -> Option<Stand> {
        self.stood.filter(|_| self.at.as_deref() == Some(page))
    }

    fn takes(&self, url: &str, page: &str) -> bool {
        same_site(url, page) && self.is(page)
    }

    pub fn elsewhere(&self, url: &str) -> Vec<Page> {
        let titled = || self.pages.iter().rev().filter(|p| !p.title.is_empty());
        let there = titled().filter(|p| same_address(&p.url, url));
        there.chain(titled().filter(|p| p.own && same_site(&p.url, url) && !same_address(&p.url, url))).cloned().collect()
    }
}

pub fn asked_for_new(what: &str) -> (&str, bool) {
    match what.trim().strip_suffix(" in a new tab") {
        Some(rest) => (rest.trim(), true),
        None => (what, false),
    }
}

pub fn is_address(typed: &str, url: &str) -> bool {
    let bare = |s: &str| s.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_string();
    !bare(url).is_empty() && bare(typed) == bare(url)
}

#[cfg(test)]
mod tests {
    use super::*;

    const UPLOAD: &str = "https://www.tiktok.com/tiktokstudio/upload?from=webapp";
    const CONTENT: &str = "https://www.tiktok.com/tiktokstudio/content";

    #[test]
    fn a_tab_it_opened_takes_the_next_page_of_the_same_site() {
        let mut own = Own::none();
        assert!(!own.takes(CONTENT, UPLOAD), "the person's own tab");
        own.opened("https://tiktok.com/tiktokstudio/upload", 1);
        assert!(own.takes(CONTENT, UPLOAD), "the site added www and a query");
        assert!(own.takes(UPLOAD, UPLOAD));
        assert!(!own.takes("https://www.google.com/search?q=a", UPLOAD), "another site gets a tab of its own");
        assert!(!own.takes(CONTENT, "https://mail.google.com/mail"), "another tab came to the front");
        assert!(!own.takes(CONTENT, ""));
    }

    #[test]
    fn in_the_next_task_only_the_very_page_it_left_is_its_own() {
        let mut own = Own::none();
        own.opened(UPLOAD, 1);
        own.seen(CONTENT, "Studio", 1, || Ok(None));
        own.new_task();
        assert!(!own.takes(UPLOAD, UPLOAD), "the person may have opened this one");
        own.seen(UPLOAD, "Studio", 1, || Ok(None));
        assert!(!own.takes(UPLOAD, UPLOAD));
        assert!(own.takes(UPLOAD, CONTENT));
        own.seen(CONTENT, "Studio", 1, || Ok(None));
        assert!(!own.takes(CONTENT, UPLOAD), "that one is still the person's");
        own.seen(UPLOAD, "Studio", 1, || Ok(None));
        assert!(!own.takes(CONTENT, UPLOAD), "whose tab shows it now is not known");
    }

    #[test]
    fn a_page_open_already_is_known_by_its_address() {
        for (a, b) in [("https://a.com", "https://www.a.com/"), ("http://localhost:3000/x/", "http://localhost:3000/x#"), ("https://a.com/x?id=1", "https://a.com/x?id=1")] {
            assert!(same_address(a, b), "{a} {b}");
        }
        for (a, b) in [("https://a.com/x", "https://a.com/y"), ("https://a.com/x?id=1", "https://a.com/x?id=2"), ("http://localhost:3000", "http://localhost:5173"), ("https://a.com/#/one", "https://a.com/#/two"), ("", "")] {
            assert!(!same_address(a, b), "{a} {b}");
        }
    }

    #[test]
    fn a_program_under_test_on_this_computer_keeps_one_tab() {
        let mut own = Own::none();
        assert!(!own.takes("http://localhost:3000/settings", "http://localhost:3000/login"), "the person's own page");
        own.opened("http://localhost:3000/login", 1);
        assert!(own.takes("http://localhost:3000/settings", "http://localhost:3000/login"));
        assert!(!own.takes("http://localhost:5173/", "http://localhost:3000/"));
        assert!(!own.takes("http://localhost.evil.com/a", "http://localhost.evil.com/b"));
        assert!(!own.takes("http://127.evil.com/a", "http://127.evil.com/b"));
        assert!(!own.takes("https://a.com/b", "https://a.com/letter"), "the person's own page is not replaced");
    }

    #[test]
    fn the_persons_tab_of_the_same_site_stays_theirs() {
        let at = |nth, of| move || Ok(Some(Stand { window: 1, nth, of }));
        let (mine, theirs, next) = ("https://a.com/mine", "https://a.com/letter", "https://a.com/next");
        let mut own = Own::none();
        own.opened(mine, 1);
        own.seen(mine, "Mine", 1, at(2, 3));
        assert!(!own.seen(theirs, "Letter", 1, at(0, 3)), "it went to the person's tab");
        assert!(!own.takes(next, theirs) && own.takes(next, mine));
        assert!(!own.seen("https://a.com/sent", "Sent", 1, at(0, 3)), "and on in it");
        assert!(own.seen(mine, "Mine", 1, at(2, 3)));
        assert!(own.seen(next, "Next", 1, at(2, 3)), "its own tab went on");
        assert!(own.seen("https://a.com/beside", "Beside", 1, at(3, 4)), "a link opened a tab");
        let other = || Ok(Some(Stand { window: 2, nth: 3, of: 4 }));
        assert!(!own.seen("https://a.com/elsewhere", "Else", 1, other), "another window");
        assert!(own.elsewhere(next).iter().all(|p| p.url != theirs));
    }

    #[test]
    fn a_page_met_as_the_persons_is_not_taken_for_its_own() {
        let at = |nth, of| move || Ok(Some(Stand { window: 1, nth, of }));
        let (theirs, mine) = ("https://a.com/one", "https://a.com/three");
        let mut own = Own::none();
        own.seen(theirs, "One", 1, || Ok(None));
        own.opened(mine, 1);
        // the picture was taken before the new tab came to the front
        assert!(!own.seen(theirs, "One", 1, || Err(())) && !own.seen(theirs, "One", 1, || Ok(None)));
        // the tabs were not told at first: asked again on the same page
        own.seen(mine, "Three", 1, || Ok(None));
        own.seen(mine, "Three", 1, at(4, 5));
        assert!(!own.seen(theirs, "One", 1, at(0, 5)));
        assert!(!own.takes("https://a.com/two", theirs) && own.takes("https://a.com/two", mine));
        assert!(own.seen(mine, "Three", 1, at(4, 5)));
        assert!(own.seen(theirs, "One", 1, at(4, 5)), "its own tab went to that page");
    }

    #[test]
    fn a_page_brought_by_the_step_before_is_looked_at_first() {
        let at = |nth| move || Ok(Some(Stand { window: 1, nth, of: 5 }));
        let (mine, theirs, next) = ("https://a.com/three", "https://a.com/letter", "https://a.com/next");
        let mut own = Own::none();
        own.opened(mine, 1);
        own.seen(mine, "Three", 1, at(4));
        assert!(!own.gives_way(next, theirs, 1, at(1)), "the person's tab, not looked at yet");
        assert!(!own.gives_way(next, mine, 1, at(3)), "the person has the same page open");
        assert!(own.gives_way(next, mine, 1, at(4)));
    }

    #[test]
    fn the_next_run_finds_the_tab_the_last_one_opened() {
        let file = std::env::temp_dir().join(format!("figaro-tabs-{}.json", std::process::id()));
        let mut own = Own::none();
        own.seen("https://bank.com/me", "My bank", 1, || Ok(None));
        own.opened("https://a.com/login", 1);
        own.seen("https://a.com/home", "Home - Google Chrome", 1, || Ok(None));
        own.save(&file);
        let mut next = Own::none();
        next.load(&file, 2);
        assert_eq!(next.elsewhere("https://a.com/home").iter().map(|p| p.url.as_str()).collect::<Vec<_>>(), ["https://a.com/home"]);
        assert_eq!(next.elsewhere("https://a.com/other").len(), 1);
        assert!(next.elsewhere("https://bank.com/me").is_empty(), "the person's pages are not written down");
        assert!(!std::fs::read_to_string(&file).unwrap().contains("bank"));
        assert!(next.takes("https://a.com/other", "https://a.com/home") && !next.takes("https://a.com/other", "https://a.com/login"));
        next.load(&file, 2 + KEPT_FOR);
        assert!(next.elsewhere("https://a.com/home").is_empty());
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn a_tab_is_known_by_the_window_title() {
        assert!(is_tab_of("Home", "Home") && is_tab_of("Home", "Home - Google Chrome – Work"));
        assert!(!is_tab_of("Home", "Homepage - Google Chrome") && !is_tab_of("", "Home"));
    }

    #[test]
    fn a_site_is_its_host() {
        assert!(same_site("http://a.com:8080/x", "https://www.A.com/y?z"));
        assert!(!same_site("https://docs.google.com/a", "https://mail.google.com/a"));
        assert!(!same_site("https://bank.com@evil.com/", "https://bank.com/"));
        assert!(!same_site("chrome://newtab", "chrome://newtab"));
        assert!(!same_site("http://localhost:3000/a", "http://localhost:5173/a"));
    }

    #[test]
    fn a_new_tab_is_had_by_asking_for_it() {
        assert_eq!(asked_for_new("https://a.com/x in a new tab"), ("https://a.com/x", true));
        assert_eq!(asked_for_new("https://a.com/x in Firefox in a new tab"), ("https://a.com/x in Firefox", true));
        assert_eq!(asked_for_new("https://a.com/x in Firefox"), ("https://a.com/x in Firefox", false));
    }

    #[test]
    fn return_is_pressed_only_on_the_whole_address() {
        assert!(is_address("tiktok.com/a", "https://tiktok.com/a"));
        assert!(is_address("https://tiktok.com/", "https://tiktok.com"));
        assert!(!is_address("tiktok.com/abc", "https://tiktok.com/a"));
        assert!(!is_address("", "https://"));
    }
}
