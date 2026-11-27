//! Choosing which applications a remote source shows — the owner's ask of 2026-08-31.
//!
//! > "Choose multiple apps such as `nurtur-identity-server` and either interleave them or run each
//! > in a separate log window."
//!
//! Both halves of that already worked in the sense that mattered least: a source's `query` is raw
//! LogQL, so a person who knows LogQL could type `{environment="live", app=~"a|b"}` into the source
//! editor and get exactly it. What was missing is the part a person should not have to do — knowing
//! which values exist, spelling them correctly, and writing the alternation by hand for seventy
//! services whose names differ by a hyphen.
//!
//! ## The selector is rewritten, not replaced
//!
//! **A source's query belongs to the user.** It carries the environment they chose, whatever other
//! labels they narrowed by, and any pipeline stages after the selector. So an app choice is *merged*
//! into it: [`with_apps`] finds the **first** `{...}` -- a metric query with two of them gets the
//! app matcher in the first -- splits its matchers, drops whatever `app` matcher was there, and
//! writes one in its place. Every other matcher survives, as does whatever pipeline follows the
//! selector; only the spacing between matchers is renormalised.
//!
//! That also makes the two things the owner asked for the same function called differently:
//! *interleaved* is one call with every chosen name, and *one window each* is one call per name.
//! There is no second code path for the second behaviour, which is why neither can drift from the
//! other.
//!
//! ## What this deliberately does not do
//!
//! - **It does not parse LogQL.** It finds one balanced `{…}` and splits its contents on commas
//!   that are outside quotes. A selector that is not well-formed is refused rather than guessed at,
//!   because a half-understood selector sent to a server is how a user ends up reading the wrong
//!   log without knowing it.
//! - **It does not know which apps exist.** The values come from the server through
//!   [`crate::loki::label_values_from_json`]; nothing here invents, caches or filters them by what
//!   has already been seen in a spill.

/// The most label values a picker will hold.
///
/// The estate this was written against has about seventy `app` values and Loki will answer with
/// every value it has seen in the window, which on a shared deployment is a number nobody controls.
/// A dialog that has to render ten thousand rows is a dialog that stops answering, so the list is
/// cut here and [`AppList::cut`] says it was — §6's rule that what is missing is said.
pub const MAX_APPS: usize = 512;

/// The most documents *Separate windows* will open at once.
///
/// **Each one is a tail**: its own five-second poll against a shared server, its own worker, and its
/// own bounded spill of up to `stdin::SPILL_BYTES`. Ticking every application in an estate of
/// seventy and asking for a window each is therefore not a big request — it is seventy tails, some
/// gigabytes of `%TEMP%` and fourteen queries a second on somebody else's Loki, from one keystroke.
/// Eight is what a person can actually watch at once.
pub const MAX_SEPARATE: usize = 8;

/// Why *Separate windows* will not open this many, or `None` when it will.
///
/// **A refusal with the remedy in it, rather than opening the first eight.** Silently truncating a
/// choice is the failure this project keeps naming: the user would get eight windows, believe they
/// had asked for eight, and never learn which sixty-two were missing.
pub fn too_many_windows(chosen: usize) -> Option<String> {
    (chosen > MAX_SEPARATE).then(|| {
        format!(
            "{chosen} applications is more than Tailhawk will open in separate windows at once \
             ({MAX_SEPARATE}), because each one is a tail of its own. Tick fewer, or use Interleave \
             to see them in one window."
        )
    })
}

/// Why a selector could not be rewritten.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectorFault {
    /// There is no `{` in the query at all. A Loki query needs a stream selector; a source whose
    /// query is empty gets one written for it, but a source whose query is `| json` is malformed
    /// and this is not the place to decide what it meant.
    NoSelector,
    /// A `{` with no matching `}`, or a quote that never closes.
    Unbalanced,
    /// The label is not a name LogQL would accept — empty, a leading digit, or a character that
    /// could close the brace it sits inside. Label names come from the server exactly as values do,
    /// so this is a server answering strangely rather than a reader typing, and it is refused.
    NotALabelName,
    /// A chosen name has a character that cannot appear inside a quoted LogQL label value without
    /// escaping — a quote or a backslash. Values come from the server, so this is a server that
    /// answered with something strange rather than a user who typed it, and it is refused rather
    /// than escaped: a value nobody can type is a value the picker should not offer.
    UnquotableName,
}

/// The label this estate's services are named by, and the only label the rest of the product treats
/// specially: a remote tab is keyed and titled by its applications, and Interleave and Separate
/// regroup by them.
///
/// **It is one label among the server's, and the product had started to forget that.** The owner,
/// 2026-10-21: *"the applications field is specifically a nurtur feature so I would think we need to
/// offer the user a set of fields and possible values that could be used to constrain the output
/// based on an initial fetch from the source once connected."* Another Loki keys on `service_name`
/// or `namespace`; a dialog with an **Applications** box on the front of it had quietly made this a
/// tool for one estate.
pub const APP_LABEL: &str = "app";

/// The selector `query` becomes when `label` is asked for exactly `values`.
///
/// An empty `values` leaves the query alone — "nothing chosen" means the source's own selector, not
/// an empty one. One value becomes `label="that"`, several become `label=~"a|b"`, because an exact
/// matcher is what a reader expects for a single choice and Loki indexes it better.
///
/// A query with no selector at all is refused unless it is *empty*, which is a legitimate source
/// meaning "everything this credential can see" — that gets a selector written for it.
pub fn with_label(query: &str, label: &str, values: &[&str]) -> Result<String, SelectorFault> {
    if values.is_empty() {
        return Ok(query.to_owned());
    }
    if !is_label_name(label) {
        return Err(SelectorFault::NotALabelName);
    }
    for app in values {
        if app.contains('"') || app.contains('\\') {
            return Err(SelectorFault::UnquotableName);
        }
    }
    let matcher = label_matcher(label, values);

    if query.trim().is_empty() {
        return Ok(format!("{{{matcher}}}"));
    }
    let (open, close) = selector_span(query)?;
    let inside = &query[open + 1..close];
    let mut kept: Vec<&str> = Vec::new();
    for part in split_matchers(inside)? {
        let part = part.trim();
        if part.is_empty() || names_label(part, label) {
            continue;
        }
        kept.push(part);
    }
    kept.push(&matcher);
    Ok(format!(
        "{}{{{}}}{}",
        &query[..open],
        kept.join(", "),
        &query[close + 1..]
    ))
}

/// The selector `query` becomes when it is asked for exactly `apps` — [`with_label`] with
/// [`APP_LABEL`] passed in, which is all that was ever special about it.
pub fn with_apps(query: &str, apps: &[&str]) -> Result<String, SelectorFault> {
    with_label(query, APP_LABEL, apps)
}

/// Whether `name` is a label name LogQL will accept, so a name from anywhere cannot become a
/// matcher that changes what a selector means.
///
/// The same rule [`crate::loki::label_values`] holds a label to before it reaches a URL path, read
/// one layer along: there, a name that could choose a path segment; here, one that could close the
/// brace it sits inside.
fn is_label_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with(|c: char| c.is_ascii_digit())
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// `app="one"` for a single choice, `app=~"one|two"` for several.
fn label_matcher(label: &str, values: &[&str]) -> String {
    if let [only] = values {
        return format!("{label}=\"{only}\"");
    }
    // **The names are joined, not escaped into a regex.** A Loki label value is matched by RE2 and
    // a name carrying `.` or `+` would match more than itself — but these names come from the
    // server's own label values, and anchoring each alternative is what keeps `api` from matching
    // `api-v2`. Loki anchors the whole match, so alternation of literals is exact as long as no
    // alternative carries a metacharacter; the ones that could are quoted here.
    let joined = values
        .iter()
        .map(|value| quote_meta(value))
        .collect::<Vec<_>>()
        .join("|");
    format!("{label}=~\"{joined}\"")
}

/// The characters that mean something to RE2 and must be escaped to match themselves.
///
/// `|` is here because it separates alternatives: a name carrying one would otherwise become two.
fn is_meta(c: char) -> bool {
    matches!(
        c,
        '.' | '+' | '*' | '?' | '(' | ')' | '|' | '[' | ']' | '{' | '}' | '^' | '$' | '\\'
    )
}

/// Escapes a name so it matches itself, **in the query text** rather than in the value.
///
/// **Two backslashes, and the reason is a layer nobody sees until Loki answers 400.** A matcher's
/// value is a Go-quoted string: the parser unquotes it *before* the result is compiled as a regex,
/// and `\.` is not a valid Go escape — a query carrying it is refused with a parse error, which
/// reaches the user as "Loki answered 400" with nothing to say that Tailhawk wrote the query. So
/// the text needs `\\.`, which unquotes to `\.`, which is the regex for a literal dot.
///
/// Missed in review-by-reading and caught by a reviewer who knew the lexer; the test that named the
/// property could not catch it, because it asserted the string this produces rather than that a
/// server would accept it.
fn quote_meta(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for c in value.chars() {
        if is_meta(c) {
            out.push_str("\\\\");
        }
        out.push(c);
    }
    out
}

/// The literal names an alternation stands for, or `None` if it is a pattern rather than a list.
///
/// The exact inverse of [`quote_meta`], and it has to be: what it cannot read back as a list of
/// names is a regex the user wrote, and a picker that ticked boxes for `api.*` would be claiming
/// the user chose two applications when they chose a pattern.
fn alternatives(value: &str) -> Option<Vec<String>> {
    let mut names = Vec::new();
    let mut name = String::new();
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                // Written by `quote_meta` as two backslashes and one metacharacter. Anything else
                // is an escape this did not write, so the value is not a list of names.
                if chars.next()? != '\\' {
                    return None;
                }
                let escaped = chars.next()?;
                if !is_meta(escaped) {
                    return None;
                }
                name.push(escaped);
            }
            '|' => names.push(std::mem::take(&mut name)),
            c if is_meta(c) => return None,
            c => name.push(c),
        }
    }
    names.push(name);
    names.retain(|name| !name.is_empty());
    Some(names)
}

/// Sets each row's tick from `ticks`, positionally, and reports whether anything changed.
///
/// **The decision behind the dialog's read-back**, so that the shell only carries ticks out of a
/// list view and hands them here. A `ticks` shorter than the list leaves the rest alone, which is
/// the case that matters: a list view part-way through being filled has fewer items than the model
/// has rows, and reading a missing row as "unticked" is how a pre-ticked selection disappears
/// before the user ever sees it.
pub fn sync(list: &mut AppList, ticks: &[bool]) -> bool {
    let mut changed = false;
    for (row, ticked) in list.rows.iter_mut().zip(ticks) {
        if row.chosen != *ticked {
            row.chosen = *ticked;
            changed = true;
        }
    }
    changed
}

/// Sets the tick of each row `shown` names from `ticks`, in step, and reports whether anything
/// changed — [`sync`] for a list view that holds only the rows a filter kept.
///
/// **A row the filter hides is not touched.** Filtering is looking, not choosing: a reader who
/// ticks `billing`, then types `iden` to find `identity`, still has `billing` chosen.
pub fn sync_shown(list: &mut AppList, shown: &[usize], ticks: &[bool]) -> bool {
    let mut changed = false;
    for (&at, ticked) in shown.iter().zip(ticks) {
        if let Some(row) = list.rows.get_mut(at) {
            if row.chosen != *ticked {
                row.chosen = *ticked;
                changed = true;
            }
        }
    }
    changed
}

/// Whether one matcher is about the `app` label — `app="x"`, `app =~ "y"`, `app!="z"`.
fn names_label(matcher: &str, label: &str) -> bool {
    let name: String = matcher
        .chars()
        .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
        .collect();
    name == label
}

/// The byte positions of the outermost `{` and its matching `}`.
fn selector_span(query: &str) -> Result<(usize, usize), SelectorFault> {
    let bytes = query.as_bytes();
    let open = bytes
        .iter()
        .position(|b| *b == b'{')
        .ok_or(SelectorFault::NoSelector)?;
    let mut quoted = false;
    let mut escaped = false;
    for (at, b) in bytes.iter().enumerate().skip(open + 1) {
        match b {
            _ if escaped => escaped = false,
            b'\\' if quoted => escaped = true,
            b'"' => quoted = !quoted,
            b'}' if !quoted => return Ok((open, at)),
            _ => {}
        }
    }
    Err(SelectorFault::Unbalanced)
}

/// The matchers inside a selector, split on the commas that are not inside a quoted value.
fn split_matchers(inside: &str) -> Result<Vec<&str>, SelectorFault> {
    let mut parts = Vec::new();
    let mut start = 0;
    let mut quoted = false;
    let mut escaped = false;
    for (at, c) in inside.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            ',' if !quoted => {
                parts.push(&inside[start..at]);
                start = at + 1;
            }
            _ => {}
        }
    }
    if quoted {
        return Err(SelectorFault::Unbalanced);
    }
    parts.push(&inside[start..]);
    Ok(parts)
}

/// One offered application, and whether the user has chosen it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppRow {
    pub name: String,
    pub chosen: bool,
}

/// The picker as one frame should draw it — `UI-DESIGN.md`'s view-model shape, and the reason none
/// of this needs a window to test.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AppList {
    rows: Vec<AppRow>,
    /// Whether the server offered more values than [`MAX_APPS`], so the dialog can say so.
    cut: bool,
}

impl AppList {
    /// Builds the list from the values the server gave, in the order it gave them, with any that
    /// the source's query already names pre-chosen.
    ///
    /// **Duplicates are dropped and blanks refused.** Loki returns the values of one label and has
    /// no reason to repeat itself, but a picker is a place where a repeated row reads as two
    /// different services, and an empty name reads as a service with no name.
    pub fn new(values: &[String], already: &[String]) -> AppList {
        let mut rows: Vec<AppRow> = Vec::new();
        let mut cut = false;
        for value in values {
            let name = value.trim();
            if name.is_empty() || rows.iter().any(|row| row.name == name) {
                continue;
            }
            if rows.len() == MAX_APPS {
                cut = true;
                break;
            }
            rows.push(AppRow {
                name: name.to_owned(),
                chosen: already.iter().any(|a| a == name),
            });
        }
        AppList { rows, cut }
    }

    pub fn rows(&self) -> &[AppRow] {
        &self.rows
    }

    /// Whether the server had more to offer than the list holds. §6: what is missing is said.
    pub fn cut(&self) -> bool {
        self.cut
    }

    /// Turns the choice at `at` on or off. Out of range is ignored rather than panicking: a list
    /// redrawn while a click was in flight is a real sequence, not a bug in the caller.
    pub fn toggle(&mut self, at: usize) {
        if let Some(row) = self.rows.get_mut(at) {
            row.chosen = !row.chosen;
        }
    }

    /// Every chosen name, in the order the server offered them.
    pub fn chosen(&self) -> Vec<&str> {
        self.rows
            .iter()
            .filter(|row| row.chosen)
            .map(|row| row.name.as_str())
            .collect()
    }

    /// Whether anything is chosen. What the dialog's buttons are enabled by.
    pub fn any(&self) -> bool {
        self.rows.iter().any(|row| row.chosen)
    }

    /// Chooses everything, or nothing — the "all" box a seventy-row list needs.
    pub fn choose_all(&mut self, chosen: bool) {
        for row in &mut self.rows {
            row.chosen = chosen;
        }
    }

    /// The rows `filter` keeps, by position, in the server's order: those whose name holds every
    /// word of the filter, ignoring case. A blank filter keeps everything.
    ///
    /// **Words, not a pattern.** Someone narrowing several hundred service names types fragments —
    /// `bill api` for `billing-api-worker` — and a regular expression would turn the `.` and `-`
    /// that service names are full of into traps.
    pub fn shown(&self, filter: &str) -> Vec<usize> {
        let words: Vec<String> = filter.split_whitespace().map(str::to_lowercase).collect();
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, row)| {
                let name = row.name.to_lowercase();
                words.iter().all(|word| name.contains(word.as_str()))
            })
            .map(|(at, _)| at)
            .collect()
    }

    /// Chooses, or unchooses, only the rows `shown` names — what *All* and *None* do while a filter
    /// is typed, because "type a word, tick the lot" is the reason to filter at all.
    pub fn choose_shown(&mut self, shown: &[usize], chosen: bool) {
        for &at in shown {
            if let Some(row) = self.rows.get_mut(at) {
                row.chosen = chosen;
            }
        }
    }
}

/// The values a query already constrains `label` to, so reopening a picker shows what was chosen
/// last time.
///
/// Only an exact `label="x"` or an alternation `label=~"a|b"` is read back; anything else — a
/// negation, a pattern with real regex in it — is left alone and reported as nothing chosen,
/// because showing a tick beside `api` for a query that says `app!="api"` would be a lie about the
/// user's own selector.
pub fn values_in(query: &str, label: &str) -> Vec<String> {
    let Ok((open, close)) = selector_span(query) else {
        return Vec::new();
    };
    let Ok(parts) = split_matchers(&query[open + 1..close]) else {
        return Vec::new();
    };
    for part in parts {
        let part = part.trim();
        if !names_label(part, label) {
            continue;
        }
        // **`label.len()`, not three.** It was `part[3..]` while `app` was the only label this
        // could be asked about, and a longer name would have left the tail of it in the operator.
        let rest = part[label.len()..].trim_start();
        let (exact, value) = if let Some(rest) = rest.strip_prefix("=~") {
            (false, rest.trim())
        } else if let Some(rest) = rest.strip_prefix('=') {
            (true, rest.trim())
        } else {
            continue;
        };
        let Some(value) = value
            .strip_prefix('"')
            .and_then(|value| value.strip_suffix('"'))
        else {
            continue;
        };
        if exact {
            return vec![value.to_owned()];
        }
        // **A pattern is the user's and is not read back as a set of ticks.** `alternatives` is
        // the exact inverse of what `quote_meta` writes, so anything it cannot read is a regex
        // somebody typed rather than a list this produced.
        return alternatives(value).unwrap_or_default();
    }
    Vec::new()
}

/// The applications a query already names — [`values_in`] with [`APP_LABEL`] passed in.
///
/// **Kept as its own name because it is what the rest of the product means.** A tab is keyed by
/// its applications, titled by them and regrouped by them; those callers are asking about `app`
/// specifically, not about a label they chose.
pub fn apps_in(query: &str) -> Vec<String> {
    values_in(query, APP_LABEL)
}

/// One open tab, as the regroup decision needs to see it.
///
/// **The source's *name*, not its label.** The label on a tab is `live · api, worker`, which is
/// display text; the name is the settings key the credential is stored under, and it is the only
/// thing that says two windows are looking at the same place. A tab with no source is a local file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tab {
    pub source: Option<String>,
    /// The applications this tab's query names, in the order the query names them.
    pub apps: Vec<String>,
}

impl Tab {
    /// A tab showing `query` from the source called `source`.
    pub fn remote(source: &str, query: &str) -> Tab {
        Tab {
            source: Some(source.to_owned()),
            apps: apps_in(query),
        }
    }

    /// A tab that is an ordinary file, and so takes no part in this.
    pub fn local() -> Tab {
        Tab {
            source: None,
            apps: Vec::new(),
        }
    }
}

/// What `Interleave` / `Separate` would do to the tabs as they stand, or `None` when it would do
/// nothing and the menu should say so by greying the item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Regroup {
    /// The active tab names several applications: close it and open one window per application.
    Separate { tab: usize, apps: Vec<String> },
    /// **Every** window of the active tab's source, folded into one: close them all and open one
    /// naming every application between them, each named once.
    ///
    /// Usually those windows name an application each, because that is what separating leaves
    /// behind — but one of them naming several is not a reason to leave it out. "Interleave" means
    /// one window for this source, whatever shape the windows are in now.
    Interleave { tabs: Vec<usize>, apps: Vec<String> },
}

/// The owner's ask of 2026-09-09: *"a command to separate if interleaved, and interleave if
/// separate"*.
///
/// **Which of the two it is is read from the window in front of the user, never set.** A tab naming
/// two or more applications is an interleaved one and separates; a tab naming one is a separated
/// one and joins **every** window of its source — including one that names several, since the
/// result is one window either way. That is why this is one command and not two: at any moment
/// exactly one of them is the opposite of what is on screen.
///
/// It answers `None` — and the menu greys the item — for a local file, for a source opened with no
/// narrowing (whose applications nobody has asked the server for), and for the only window of its
/// source, which has nothing to be joined to.
pub fn regroup_of(tabs: &[Tab], active: usize) -> Option<Regroup> {
    let here = tabs.get(active)?;
    let source = here.source.as_deref()?;
    if here.apps.is_empty() {
        return None;
    }
    if here.apps.len() > 1 {
        return Some(Regroup::Separate {
            tab: active,
            apps: here.apps.clone(),
        });
    }
    let mut gathered: Vec<usize> = Vec::new();
    let mut apps: Vec<String> = Vec::new();
    for (at, tab) in tabs.iter().enumerate() {
        if tab.source.as_deref() != Some(source) || tab.apps.is_empty() {
            continue;
        }
        gathered.push(at);
        for app in &tab.apps {
            if !apps.contains(app) {
                apps.push(app.clone());
            }
        }
    }
    // One window naming one application is what it already is; joining it to itself is not a
    // command, it is a repaint.
    (apps.len() > 1).then_some(Regroup::Interleave {
        tabs: gathered,
        apps,
    })
}

/// What to ask before carrying out `plan`, or `None` when there is nothing worth asking about.
///
/// **Interleaving closes windows, and until 2026-09-21 it could not be observed doing so.** The
/// command folds *every* open window of the source into one — that is what it is for — but the
/// windows it takes may have been separated deliberately, and it closes them without a step in
/// between. Nobody saw that while the identity bug meant `Interleave` was never offered; the
/// moment it works, a reader with four windows on `live` can lose three of them to one click.
///
/// So the question is asked once, and only when it is a real question: folding a single window is
/// a repaint, and separating one closes nothing that is not immediately reopened.
pub fn regroup_question(plan: &Regroup) -> Option<String> {
    match plan {
        Regroup::Separate { .. } => None,
        Regroup::Interleave { tabs, .. } if tabs.len() > 1 => Some(format!(
            "Close {} windows and open one showing all of them together?",
            tabs.len()
        )),
        Regroup::Interleave { .. } => None,
    }
}

/// How many applications a remote source's name lists before it counts them instead.
///
/// Three is what a title bar and a taskbar button can carry beside the source's own name. It is a
/// legibility threshold, not a limit on how many may be chosen — the same rule, and the same
/// number, the status line already uses for filter chips.
pub const NAMED_APPS: usize = 3;

/// What a remote document is called when applications were chosen for it.
///
/// **The owner, 2026-09-21: "the title bar is useless then there are multiple remote sources
/// selected."** It was `format!("{source} · {}", chosen.join(", "))`, so picking twenty services
/// produced a title of twenty service names — which the window truncates, the taskbar truncates
/// harder, and which is identical for its first sixty characters to the title of any other
/// selection starting with the same service. Nothing in it could be read and nothing in it
/// distinguished one window from another.
///
/// Named while they fit, counted once they do not — [`NAMED_APPS`]. One or two services are worth
/// spelling out; twenty are worth counting, because the count is the only part anyone can read at
/// that size and the source's own name is what tells the windows apart.
///
/// **The count is always plural**, and that is not an oversight: the naming branch covers every
/// selection up to [`NAMED_APPS`], so the counted branch cannot be reached with one.
/// The longest a saved entry's name may be.
///
/// **This is `secrets::NAME_MAX`, and the duplication is deliberate**: a source's name is also the
/// key its credential is filed under, so a generated name that the store would refuse is a source
/// that cannot hold a secret. Core cannot see the shell's constant, so the number is repeated here
/// and the test below is what keeps them honest about it.
pub const ENTRY_NAME_MAX: usize = 64;

/// A name for a new entry saved from a chosen set of applications.
///
/// **Generated rather than asked for.** The entry appears in the cloud menu immediately, and
/// renaming it is already a thing the sources dialog does — so a prompt would be a dialog in the
/// way of the one gesture the owner asked for: *"a button in the picker"*.
///
/// **Only characters a source name may hold.** The name is also the credential key, so anything
/// outside letters, digits, space and `- _ .` is dropped rather than carried into a store that
/// would refuse it. That is why this cannot simply reuse [`source_label`], whose `·` is for reading.
///
/// A collision takes a numeric suffix, because two sources sharing a name share a credential
/// silently — the fault `sourceset` already refuses, and one this must not create.
pub fn saved_entry_name(base: &str, apps: &[&str], taken: &[String]) -> String {
    let keep = |text: &str| -> String {
        text.chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' ') {
                    c
                } else {
                    ' '
                }
            })
            .collect::<String>()
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
    };
    let base = keep(base);
    let listed = keep(&apps.join(" "));
    let mut candidate = if apps.is_empty() {
        base.clone()
    } else if apps.len() <= NAMED_APPS && base.len() + listed.len() < ENTRY_NAME_MAX {
        format!("{base} {listed}")
    } else {
        format!("{base} {} apps", apps.len())
    };
    if candidate.len() > ENTRY_NAME_MAX {
        candidate.truncate(ENTRY_NAME_MAX);
    }
    let candidate = candidate.trim().to_owned();
    if !taken.iter().any(|t| t == &candidate) {
        return candidate;
    }
    for n in 2..1000 {
        let suffix = format!(" {n}");
        let room = ENTRY_NAME_MAX.saturating_sub(suffix.len());
        let mut stem = candidate.clone();
        if stem.len() > room {
            stem.truncate(room);
        }
        let next = format!("{}{suffix}", stem.trim_end());
        if !taken.iter().any(|t| t == &next) {
            return next;
        }
    }
    candidate
}

pub fn source_label(source: &str, chosen: &[&str]) -> String {
    match chosen.len() {
        0 => source.to_owned(),
        n if n <= NAMED_APPS => format!("{source} · {}", chosen.join(", ")),
        n => format!("{source} · {n} applications"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// **A generated name has to be one a source may actually hold**, because it is also the key
    /// the credential is filed under — so anything outside letters, digits, space and `- _ .` would
    /// produce an entry the store refuses, and a secret that cannot be saved.
    #[test]
    fn a_saved_entry_is_named_something_a_source_can_be_called() {
        let legal = |name: &str| {
            !name.is_empty()
                && name.len() <= ENTRY_NAME_MAX
                && name.trim() == name
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ' '))
        };

        let plain = saved_entry_name("live", &["Worker", "Api"], &[]);
        assert_eq!(plain, "live Worker Api");
        assert!(legal(&plain));

        // **`source_label`'s `·` is for reading and would be refused here**, which is why this is a
        // separate function rather than a reuse of it.
        let awkward = saved_entry_name("live · prod", &["nurtur/gateway"], &[]);
        assert!(legal(&awkward), "{awkward}");
        assert!(
            !awkward.contains('·') && !awkward.contains('/'),
            "{awkward}"
        );

        // Named while they fit, counted once they do not — `source_label`'s own rule.
        let many = saved_entry_name("live", &["a", "b", "c", "d"], &[]);
        assert_eq!(many, "live 4 apps");

        // A long base plus long applications still fits, because the store has a limit.
        let long = saved_entry_name(&"b".repeat(60), &["application-with-a-long-name"], &[]);
        assert!(legal(&long), "{} chars: {long}", long.len());
    }

    /// **A collision takes a suffix, because two sources sharing a name share a credential**
    /// silently — a fault `sourceset` refuses, and one this must not create.
    #[test]
    fn a_saved_entry_never_takes_a_name_already_in_use() {
        let taken = vec!["live Worker".to_owned(), "live Worker 2".to_owned()];
        assert_eq!(
            saved_entry_name("live", &["Worker"], &taken),
            "live Worker 3"
        );
        assert_eq!(
            saved_entry_name("live", &["Worker"], &[]),
            "live Worker",
            "nothing in the way, no suffix"
        );

        // Suffixing must not push it past the limit, so the stem gives way to the number.
        let full = "x".repeat(ENTRY_NAME_MAX);
        let next = saved_entry_name(&full, &[], std::slice::from_ref(&full));
        assert!(next.len() <= ENTRY_NAME_MAX, "{} chars", next.len());
        assert_ne!(next, full);
    }

    /// **The user's own selector survives.** A source's query carries the environment they chose
    /// and whatever else they narrowed by; an app choice that replaced it would silently widen the
    /// window to every environment at once, which is the failure this project keeps calling the
    /// worst kind — more data than asked for, with nothing to say so.
    #[test]
    fn every_other_matcher_survives_the_rewrite() {
        let out =
            with_apps(r#"{environment="live", cluster="ukwest"}"#, &["identity"]).expect("ok");
        assert_eq!(
            out,
            r#"{environment="live", cluster="ukwest", app="identity"}"#
        );
    }

    #[test]
    fn one_app_is_an_exact_matcher_and_several_are_an_alternation() {
        assert_eq!(
            with_apps(r#"{environment="live"}"#, &["identity"]).expect("ok"),
            r#"{environment="live", app="identity"}"#
        );
        assert_eq!(
            with_apps(r#"{environment="live"}"#, &["identity", "gateway"]).expect("ok"),
            r#"{environment="live", app=~"identity|gateway"}"#
        );
    }

    /// Reopening the picker and choosing again must not leave two `app` matchers, which Loki reads
    /// as "both must hold" — an intersection that matches nothing and looks like an empty source.
    #[test]
    fn choosing_again_replaces_the_app_matcher_rather_than_adding_one() {
        let once = with_apps(r#"{environment="live"}"#, &["identity"]).expect("ok");
        let twice = with_apps(&once, &["gateway", "media"]).expect("ok");
        assert_eq!(twice, r#"{environment="live", app=~"gateway|media"}"#);
        assert_eq!(twice.matches("app").count(), 1);
    }

    /// The pipeline after the selector is the user's too, and it is not the picker's business.
    #[test]
    fn the_pipeline_after_the_selector_is_untouched() {
        let out =
            with_apps(r#"{environment="live"} | json | level = "error""#, &["api"]).expect("ok");
        assert_eq!(
            out,
            r#"{environment="live", app="api"} | json | level = "error""#
        );
    }

    /// An empty query is a legitimate source meaning "everything this credential can see", so it
    /// gets a selector written for it rather than being refused.
    #[test]
    fn an_empty_query_gains_a_selector() {
        assert_eq!(with_apps("", &["api"]).expect("ok"), r#"{app="api"}"#);
        assert_eq!(with_apps("   ", &["api"]).expect("ok"), r#"{app="api"}"#);
    }

    #[test]
    fn no_choice_leaves_the_query_exactly_as_it_was() {
        let query = r#"{environment="live", app="identity"} | json"#;
        assert_eq!(with_apps(query, &[]).expect("ok"), query);
    }

    /// A comma inside a quoted value is not a matcher boundary, and a selector that never closes
    /// is refused rather than guessed at.
    #[test]
    fn a_malformed_or_quoted_selector_is_refused_rather_than_guessed_at() {
        let out = with_apps(r#"{message="a, b", environment="live"}"#, &["api"]).expect("ok");
        assert_eq!(out, r#"{message="a, b", environment="live", app="api"}"#);

        assert_eq!(
            with_apps(r#"{environment="live""#, &["api"]),
            Err(SelectorFault::Unbalanced)
        );
        assert_eq!(
            with_apps(r#"| json"#, &["api"]),
            Err(SelectorFault::NoSelector)
        );
        assert_eq!(
            with_apps(r#"{environment="live"}"#, &["a\"b"]),
            Err(SelectorFault::UnquotableName)
        );
    }

    /// **`api` must not match `api-v2`.** Loki anchors a label regex, so alternation of literals is
    /// exact — but a name carrying a metacharacter would not be a literal, and this estate has none
    /// today and cannot promise to have none tomorrow.
    ///
    /// **And the escape needs two backslashes, not one**, which is the layer this got wrong until a
    /// reviewer named it: a matcher's value is Go-unquoted before it is compiled as a regex, so the
    /// text `"dw\.api"` is a parse error rather than a pattern. What must be on the wire is
    /// `"dw\\.api"`, and the assertion below is written against the bytes for that reason.
    #[test]
    fn a_name_with_a_metacharacter_matches_only_itself() {
        let out = with_apps("{}", &["property-data-api-v2", "dw.api"]).expect("ok");
        assert_eq!(
            out, "{app=~\"property-data-api-v2|dw\\\\.api\"}",
            "the query text carries two backslashes, which unquote to the regex escape"
        );
        assert!(
            out.contains("dw\\\\.api"),
            "spelled out: two backslash characters, then the dot: {out}"
        );

        // And the round trip, over the name that would have broken it. Written through `with_apps`
        // rather than as a literal, so the two halves cannot drift apart.
        assert_eq!(apps_in(&out), ["property-data-api-v2", "dw.api"]);
    }

    /// Every metacharacter survives the round trip, not only the dot. The old reader bailed on some
    /// of them and dropped the *whole* selection — including the names that were fine.
    #[test]
    fn every_escapable_name_survives_the_round_trip() {
        for name in [
            "a.b", "a+b", "a*b", "a?b", "a(b)", "a[b]", "a{b}", "a^b", "a$b", "a|b",
        ] {
            let query = with_apps("{environment=\"live\"}", &[name, "gateway"])
                .unwrap_or_else(|e| panic!("{name}: {e:?}"));
            assert_eq!(
                apps_in(&query),
                [name, "gateway"],
                "{name} did not survive: {query}"
            );
        }
    }

    /// **A refusal, not a truncation.** Opening the first eight of seventy would give the user
    /// eight windows and no way to learn which sixty-two were missing.
    #[test]
    fn separate_windows_refuses_a_choice_it_cannot_honour() {
        assert_eq!(too_many_windows(0), None);
        assert_eq!(
            too_many_windows(MAX_SEPARATE),
            None,
            "the limit itself is allowed"
        );
        let refusal = too_many_windows(MAX_SEPARATE + 1).expect("a refusal");
        assert!(
            refusal.contains(&format!("{}", MAX_SEPARATE + 1)),
            "it says how many were asked for: {refusal}"
        );
        assert!(
            refusal.contains("Interleave"),
            "and what to do instead: {refusal}"
        );
    }

    #[test]
    fn a_list_drops_blanks_and_repeats_and_marks_what_the_query_already_asks_for() {
        let values = vec![
            "gateway".to_owned(),
            "identity".to_owned(),
            "gateway".to_owned(),
            "   ".to_owned(),
        ];
        let list = AppList::new(&values, &["identity".to_owned()]);
        assert_eq!(list.rows().len(), 2);
        assert_eq!(list.rows()[0].name, "gateway");
        assert!(!list.rows()[0].chosen);
        assert!(
            list.rows()[1].chosen,
            "what the query names is already ticked"
        );
        assert!(!list.cut());
    }

    #[test]
    fn a_list_longer_than_the_cap_is_cut_and_says_so() {
        let values: Vec<String> = (0..MAX_APPS + 10).map(|n| format!("app-{n}")).collect();
        let list = AppList::new(&values, &[]);
        assert_eq!(list.rows().len(), MAX_APPS);
        assert!(
            list.cut(),
            "a picker that quietly drops values is a picker that lies"
        );
    }

    #[test]
    fn choosing_and_unchoosing_is_what_the_dialog_acts_on() {
        let values = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        let mut list = AppList::new(&values, &[]);
        assert!(!list.any());
        list.toggle(0);
        list.toggle(2);
        assert_eq!(list.chosen(), ["a", "c"]);
        assert!(list.any());
        list.toggle(0);
        assert_eq!(list.chosen(), ["c"]);
        list.choose_all(true);
        assert_eq!(list.chosen(), ["a", "b", "c"]);
        list.choose_all(false);
        assert!(!list.any());
        list.toggle(99);
        assert!(
            !list.any(),
            "a click past the end of a redrawn list does nothing"
        );
    }

    /// Reopening the picker shows what was chosen last time, and **only when the query really says
    /// so** — a tick beside a name a negation excludes would be a lie about the user's own query.
    #[test]
    fn the_query_says_which_apps_are_already_chosen() {
        assert_eq!(
            apps_in(r#"{environment="live", app="identity"}"#),
            ["identity"]
        );
        assert_eq!(
            apps_in(r#"{app=~"identity|gateway", environment="live"}"#),
            ["identity", "gateway"]
        );
        assert_eq!(
            apps_in("{app=~\"property-data-api-v2|dw\\\\.api\"}"),
            ["property-data-api-v2", "dw.api"],
            "the escaping with_apps wrote is read back as the name it stood for"
        );
        assert!(
            apps_in("{app=~\"dw\\.api\"}").is_empty(),
            "a single backslash is not an escape this wrote, so it is not read back as a name"
        );
        assert!(apps_in(r#"{environment="live"}"#).is_empty());
        assert!(
            apps_in(r#"{app!="identity"}"#).is_empty(),
            "a negation names no chosen app"
        );
        assert!(
            apps_in(r#"{app=~"api.*"}"#).is_empty(),
            "a real pattern is the user's and is not read back as a set of ticks"
        );
        assert!(apps_in("| json").is_empty());
    }

    /// The round trip the dialog actually performs: read what the source asks for, offer the
    /// server's values with those ticked, change the choice, write it back.
    #[test]
    fn a_choice_survives_being_written_and_read_again() {
        let query = r#"{environment="live"} | json"#;
        let values = vec![
            "gateway".to_owned(),
            "identity".to_owned(),
            "media".to_owned(),
        ];

        let mut list = AppList::new(&values, &apps_in(query));
        assert!(!list.any());
        list.toggle(1);
        list.toggle(2);
        let asked = with_apps(query, &list.chosen()).expect("ok");

        let again = AppList::new(&values, &apps_in(&asked));
        assert_eq!(again.chosen(), ["identity", "media"]);
    }

    /// **The bug this exists for: a list view part-way through being filled.** Each row the dialog
    /// ticks raises a notification that reads every row back, and a row the list view has not
    /// reached yet answers "not ticked". Reading that as a choice turned off every pre-ticked
    /// application below the one being filled, so a source already narrowed to two applications
    /// opened with nothing ticked. Ticks that do not reach a row leave it alone.
    #[test]
    fn ticks_that_do_not_cover_a_row_leave_it_alone() {
        let values = vec!["a".to_owned(), "b".to_owned(), "c".to_owned()];
        let mut list = AppList::new(&values, &["b".to_owned(), "c".to_owned()]);
        assert_eq!(list.chosen(), ["b", "c"]);

        // What a half-filled list view answers: row zero exists and matches its model; the rows
        // below it do not exist yet and answer nothing.
        assert!(!sync(&mut list, &[false]));
        assert_eq!(
            list.chosen(),
            ["b", "c"],
            "the rows the list view has not reached keep their choice"
        );

        assert!(sync(&mut list, &[true, false, true]));
        assert_eq!(list.chosen(), ["a", "c"], "and a full read is obeyed");
        assert!(
            !sync(&mut list, &[true, false, true]),
            "an unchanged read is reported as unchanged, so the dialog can skip its redraw"
        );
    }

    fn services() -> AppList {
        let values: Vec<String> = [
            "billing-api",
            "Billing-Worker",
            "identity",
            "media-api",
            "gateway",
        ]
        .map(str::to_owned)
        .to_vec();
        AppList::new(&values, &[])
    }

    /// The owner, 2026-11-27: *"when adding a remote tail, the list is really long, it would be
    /// good to be able to type a search expression to filter the list."*
    #[test]
    fn a_filter_keeps_the_rows_holding_every_word_ignoring_case() {
        let list = services();
        assert_eq!(
            list.shown(""),
            [0, 1, 2, 3, 4],
            "a blank filter keeps everything"
        );
        assert_eq!(list.shown("  "), [0, 1, 2, 3, 4]);
        assert_eq!(list.shown("billing"), [0, 1]);
        assert_eq!(list.shown("BILL"), [0, 1], "case does not matter");
        assert_eq!(list.shown("api"), [0, 3]);
        assert_eq!(list.shown("bill api"), [0], "every word must be there");
        assert_eq!(list.shown("api bill"), [0], "in any order");
        assert_eq!(list.shown("a.i"), Vec::<usize>::new(), "a dot is a dot");
        assert_eq!(list.shown("nothing"), Vec::<usize>::new());
    }

    /// **Filtering is looking, not choosing.** The list view holds only the rows the filter kept, so
    /// its ticks are read back against those rows, and a row it hides keeps its tick.
    #[test]
    fn a_row_the_filter_hides_keeps_its_choice() {
        let mut list = services();
        list.toggle(2);
        let shown = list.shown("bill");
        assert!(sync_shown(&mut list, &shown, &[false, true]));
        assert_eq!(
            list.chosen(),
            ["Billing-Worker", "identity"],
            "the ticks land on the rows shown, and identity, hidden, stays chosen"
        );
        assert!(
            !sync_shown(&mut list, &shown, &[false, true]),
            "an unchanged read is reported as unchanged"
        );
        assert!(
            !sync_shown(&mut list, &shown, &[]),
            "a list view not yet filled says nothing about any row"
        );
        assert_eq!(list.chosen(), ["Billing-Worker", "identity"]);
        assert!(
            !sync_shown(&mut list, &[99], &[true]),
            "a stale index is ignored"
        );
    }

    #[test]
    fn all_and_none_act_on_the_rows_the_filter_shows() {
        let mut list = services();
        list.toggle(2);
        let shown = list.shown("api");
        list.choose_shown(&shown, true);
        assert_eq!(list.chosen(), ["billing-api", "identity", "media-api"]);
        list.choose_shown(&shown, false);
        assert_eq!(
            list.chosen(),
            ["identity"],
            "None clears only what is shown"
        );
        list.choose_shown(&[99], true);
        assert_eq!(list.chosen(), ["identity"], "a stale index is ignored");
    }
    /// **The command the owner asked for, from the state it has to read.** A window showing several
    /// applications separates into one each; several windows of the same source interleave into
    /// one. Which of the two is offered is not a mode the user sets — it is what the window in
    /// front of them already is.
    #[test]
    fn a_window_of_several_apps_separates_and_several_windows_interleave() {
        let many = vec![Tab::remote(
            "live",
            r#"{environment="live", app=~"api|worker"}"#,
        )];
        assert_eq!(
            regroup_of(&many, 0),
            Some(Regroup::Separate {
                tab: 0,
                apps: vec!["api".to_owned(), "worker".to_owned()],
            })
        );

        let split = vec![
            Tab::remote("live", r#"{environment="live", app="api"}"#),
            Tab::remote("live", r#"{environment="live", app="worker"}"#),
        ];
        assert_eq!(
            regroup_of(&split, 1),
            Some(Regroup::Interleave {
                tabs: vec![0, 1],
                apps: vec!["api".to_owned(), "worker".to_owned()],
            }),
            "the tabs in the order they are open, and the apps with them"
        );
    }

    /// **A source is not another source**, however alike the two look. Interleaving across sources
    /// would put dev records in a live window, which is the one mistake this whole feature must not
    /// make: the tabs gathered are those whose *source name* matches, and the name is the settings
    /// key rather than the label on the tab.
    #[test]
    fn tabs_of_a_different_source_are_never_gathered() {
        let tabs = vec![
            Tab::remote("live", r#"{environment="live", app="api"}"#),
            Tab::remote("dev", r#"{environment="dev", app="worker"}"#),
            Tab::remote("live", r#"{environment="live", app="worker"}"#),
        ];
        assert_eq!(
            regroup_of(&tabs, 0),
            Some(Regroup::Interleave {
                tabs: vec![0, 2],
                apps: vec!["api".to_owned(), "worker".to_owned()],
            })
        );
    }

    /// Nothing to do is `None`, and the menu shows the item greyed rather than offering a command
    /// that would do nothing: a local file, the only window of a source, and a source that was
    /// opened with no narrowing at all — the last because "every application" cannot be separated
    /// into windows without asking the server which applications there are.
    #[test]
    fn there_is_nothing_to_regroup_alone_or_unnarrowed() {
        assert_eq!(regroup_of(&[Tab::local()], 0), None, "a local file");
        assert_eq!(
            regroup_of(
                &[Tab::remote("live", r#"{environment="live", app="api"}"#)],
                0
            ),
            None,
            "one window, one application, nothing to join it to"
        );
        assert_eq!(
            regroup_of(&[Tab::remote("live", r#"{environment="live"}"#)], 0),
            None,
            "the source as configured names no application"
        );
        assert_eq!(
            regroup_of(&[Tab::local(), Tab::remote("live", r#"{app="api"}"#)], 0),
            None,
            "the active tab is the one that decides, and it is local"
        );
        assert_eq!(regroup_of(&[], 0), None);
        assert_eq!(
            regroup_of(&[Tab::remote("live", r#"{app="api"}"#)], 7),
            None,
            "an active tab that is not there"
        );
    }

    /// The same application in two windows is one application when they are joined, and the order
    /// is the order the windows are open in — which is the order the picker offered them in.
    #[test]
    fn interleaving_does_not_repeat_an_application() {
        let tabs = vec![
            Tab::remote("live", r#"{app=~"api|worker"}"#),
            Tab::remote("live", r#"{app="api"}"#),
        ];
        assert_eq!(
            regroup_of(&tabs, 1),
            Some(Regroup::Interleave {
                tabs: vec![0, 1],
                apps: vec!["api".to_owned(), "worker".to_owned()],
            })
        );
    }

    /// **The owner's report of 2026-09-21, as a test.**
    ///
    /// A real selection from his estate: twenty-odd services whose names share a prefix. Joined,
    /// they make a title that is truncated everywhere it is shown and identical to any other
    /// selection's for as far as anyone can read. The count is the part that survives.
    #[test]
    fn many_applications_are_counted_rather_than_listed() {
        let many: Vec<&str> = vec![
            "nurtur-accounting-api",
            "nurtur-admin-ui-api",
            "nurtur-analytics-ui-api",
            "nurtur-automation-api",
            "nurtur-automation-job-manager",
            "nurtur-identity-server",
            "nurtur-gateway",
        ];
        assert_eq!(source_label("live", &many), "live · 7 applications");
    }

    /// One or two are worth spelling out — that is what tells two windows apart.
    #[test]
    fn a_few_applications_are_named() {
        assert_eq!(
            source_label("live", &["nurtur-gateway"]),
            "live · nurtur-gateway"
        );
        assert_eq!(
            source_label("live", &["nurtur-gateway", "nurtur-identity-server"]),
            "live · nurtur-gateway, nurtur-identity-server"
        );
    }

    /// The boundary, both sides of it, so the threshold is pinned rather than implied.
    #[test]
    fn the_threshold_is_where_naming_gives_way_to_counting() {
        let three = ["a", "b", "c"];
        assert_eq!(source_label("live", &three), "live · a, b, c");
        let four = ["a", "b", "c", "d"];
        assert_eq!(source_label("live", &four), "live · 4 applications");
    }

    /// A source with nothing chosen is just the source, with no trailing separator.
    #[test]
    fn no_choice_leaves_the_source_alone() {
        assert_eq!(source_label("live", &[]), "live");
    }

    /// **Interleaving several windows closes them, so it asks first — and says how many.**
    ///
    /// A count is the whole of what makes this a useful question. "Close some windows?" tells a
    /// reader nothing they did not already know; "Close 4 windows" is the fact that decides it.
    #[test]
    fn folding_several_windows_asks_first_and_counts_them() {
        let plan = Regroup::Interleave {
            tabs: vec![0, 1, 2, 3],
            apps: vec!["a".to_owned(), "b".to_owned()],
        };
        let asked = regroup_question(&plan).expect("closing four windows is worth a question");
        assert!(asked.contains('4'), "the count is the point: {asked}");
    }

    /// **Any label, not just `app`.** The owner, 2026-10-21: *"the applications field is
    /// specifically a nurtur feature so I would think we need to offer the user a set of fields and
    /// possible values that could be used to constrain the output"*. `app` was the only label this
    /// could narrow a selector by, and the product had made that look like a feature rather than
    /// one estate's label.
    #[test]
    fn any_of_the_servers_labels_can_narrow_a_selector() {
        assert_eq!(
            with_label("{environment=\"live\"}", "service_name", &["gateway"]).expect("a selector"),
            "{environment=\"live\", service_name=\"gateway\"}"
        );
        assert_eq!(
            with_label("", "namespace", &["a", "b"]).expect("a selector"),
            "{namespace=~\"a|b\"}",
            "an empty query gets a selector written for it, as it always did"
        );
        // Asking again for the same label replaces its matcher and leaves every other alone.
        assert_eq!(
            with_label(
                "{environment=\"live\", service_name=\"gateway\"}",
                "service_name",
                &["worker"]
            )
            .expect("a selector"),
            "{environment=\"live\", service_name=\"worker\"}"
        );

        // **The label name is checked before it is pasted into a selector.** It comes from the
        // server exactly as the values do.
        assert_eq!(
            with_label("{a=\"b\"}", "svc\"}, x=\"", &["gateway"]),
            Err(SelectorFault::NotALabelName)
        );
        assert_eq!(
            with_label("{a=\"b\"}", "", &["gateway"]),
            Err(SelectorFault::NotALabelName)
        );
        assert_eq!(
            with_label("{a=\"b\"}", "9lives", &["gateway"]),
            Err(SelectorFault::NotALabelName)
        );
        assert_eq!(
            with_label("{a=\"b\"}", "service_name", &[]).expect("unchanged"),
            "{a=\"b\"}",
            "nothing chosen is the source's own selector, not an empty one"
        );
    }

    /// **Reading a selector back works for a label of any length**, which is the half that was
    /// quietly wrong: the matcher was sliced at `part[3..]` because `app` is three letters, so a
    /// longer name would have left its own tail in front of the operator and matched nothing.
    #[test]
    fn the_values_of_any_label_read_back_out_of_a_selector() {
        let query = "{environment=\"live\", service_name=~\"gateway|worker\"}";
        assert_eq!(values_in(query, "service_name"), ["gateway", "worker"]);
        assert_eq!(values_in(query, "environment"), ["live"]);
        assert_eq!(values_in(query, "app"), Vec::<String>::new());
        assert_eq!(
            values_in("{app=\"job-dispatcher\"}", "app"),
            ["job-dispatcher"],
            "and the Nurtur-shaped wrapper still reads what it always did"
        );
        assert_eq!(apps_in("{app=\"job-dispatcher\"}"), ["job-dispatcher"]);

        // A name that is a prefix of another must not be answered by it.
        assert_eq!(
            values_in("{service_name_short=\"x\"}", "service_name"),
            Vec::<String>::new(),
            "service_name is not service_name_short"
        );
    }

    /// The cases that are not a question: nothing is lost, so nothing is asked.
    #[test]
    fn a_command_that_closes_nothing_asks_nothing() {
        assert_eq!(
            regroup_question(&Regroup::Separate {
                tab: 0,
                apps: vec!["a".to_owned(), "b".to_owned()],
            }),
            None,
            "separating reopens everything it closes"
        );
        assert_eq!(
            regroup_question(&Regroup::Interleave {
                tabs: vec![2],
                apps: vec!["a".to_owned(), "b".to_owned()],
            }),
            None,
            "folding one window into one window is a repaint"
        );
    }
}
