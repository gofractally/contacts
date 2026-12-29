//! Local private cards. Data lives in the Contacts plugin. A draft stays in
//! this view until Save. A request only ever previews the saved My card.
use super::*;
use api::cards::{self as op, live_query, DeviceCard, PrivateReply, PrivateRequest};

pub const HINT: &str = "↑↓ select   Enter edit   s save   i import vCard   x export   Esc back";
const REVIEW: &str = "↑↓ scroll   a share once after review   d decline";
const LABELS: [&str; 8] = [
    "Name",
    "Phone",
    "Email",
    "Street",
    "City",
    "Region",
    "Postal code",
    "Country",
];
const LIMITS: [usize; 8] = [254, 64, 254, 512, 120, 120, 32, 120];

fn fields(c: &DeviceCard) -> [&str; 8] {
    [
        &c.name, &c.phone, &c.email, &c.street, &c.city, &c.region, &c.postal, &c.country,
    ]
}
fn field(c: &mut DeviceCard, index: usize) -> &mut String {
    match index {
        0 => &mut c.name,
        1 => &mut c.phone,
        2 => &mut c.email,
        3 => &mut c.street,
        4 => &mut c.city,
        5 => &mut c.region,
        6 => &mut c.postal,
        _ => &mut c.country,
    }
}

#[derive(Default)]
enum Page {
    #[default]
    Details,
    Edit(String),
    File(String),
    Search(String),
    Pick(PrivateReply, usize),
    Clear,
    Discard,
}

#[derive(Default)]
pub struct Panel {
    owner: String,
    chain: String,
    account: String,
    epoch: u64,
    my_card: bool,
    watch: Option<live::Watch>,
    native: bool,
    saved: Option<PrivateReply>,
    draft: Option<(u64, DeviceCard)>,
    selected: usize,
    page: Page,
    status: String,
    busy: bool,
    request: Option<Asking>,
    expired: bool,
    top: usize,
    last: usize,
    can_share: bool,
}

enum Action {
    Stay,
    Back,
    ReadFile(String),
    Request(PrivateRequest),
    Decline(String),
}

fn request(op: u8) -> PrivateRequest {
    PrivateRequest {
        op,
        ..Default::default()
    }
}

// Never interpret address lines or a request purpose as terminal controls.
fn plain(value: &str) -> String {
    value.chars().map(|c| if c.is_control() || matches!(c, '\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}') { ' ' } else { c }).collect()
}

pub(super) fn wrap(out: &mut Vec<String>, value: &str, width: usize) {
    let mut line = String::new();
    let mut cells = 0;
    for ch in plain(value).chars() {
        let n = Line::from(ch.to_string()).width();
        if cells + n > width {
            out.push(std::mem::take(&mut line));
            cells = 0;
        }
        line.push(ch);
        cells += n;
    }
    out.push(line);
}

impl Panel {
    fn active(&self) -> bool {
        self.owner == host::user() && self.chain == host::chain()
    }
    pub fn check_pending(&mut self, waiting: &[Asking]) {
        if self.request.as_ref().is_some_and(|a| !waiting.contains(a)) {
            self.expired = true;
            self.can_share = false;
            self.saved = None;
            self.watch = None;
        }
    }

    fn snapshot(&mut self, state: PrivateReply) {
        if self.expired
            || self
                .saved
                .as_ref()
                .is_some_and(|s| s.revision > state.revision)
        {
            return;
        }
        if self
            .saved
            .as_ref()
            .is_some_and(|s| s.revision != state.revision)
        {
            self.top = 0;
            self.can_share = false;
            if !self.busy {
                if self.request.is_some() {
                    self.status = "My card changed. Review the new values.".into();
                } else {
                    self.page = Page::Details;
                    self.status = "This card changed elsewhere.".into();
                }
            }
        }
        self.saved = Some(state);
    }
    fn value(&self) -> Option<&DeviceCard> {
        self.draft
            .as_ref()
            .map(|(_, c)| c)
            .or_else(|| self.saved.as_ref()?.cards.first())
    }
    fn stale(&self) -> bool {
        self.draft
            .as_ref()
            .is_some_and(|(rev, _)| self.saved.as_ref().is_none_or(|s| s.revision != *rev))
    }
    fn edit(&mut self) -> &mut DeviceCard {
        let s = self.saved.as_ref().expect("a loaded card");
        &mut self
            .draft
            .get_or_insert_with(|| (s.revision, s.cards.first().cloned().unwrap_or_default()))
            .1
    }

    fn pick(&mut self, c: DeviceCard, revision: u64) {
        self.page = Page::Details;
        self.selected = 0;
        self.draft = Some((revision, c));
        self.status = "Review the replacement. Press s to save locally.".into();
    }
    fn select(&mut self, key: &Key) -> Action {
        let code = key.code.as_str();
        if !self.active() || self.expired {
            return Action::Back;
        }
        if self.busy {
            return Action::Stay;
        }
        if let Some(ask) = &self.request {
            match code {
                "Esc" | "d" => return Action::Decline(ask.id.clone()),
                "Up" | "k" => self.top = self.top.saturating_sub(1),
                "Down" | "j" => self.top = (self.top + 1).min(self.last),
                "a" if self.can_share && self.top == self.last => {
                    if let Some(s) = &self.saved {
                        return Action::Request(PrivateRequest {
                            text: ask.id.clone(),
                            revision: s.revision,
                            ..request(op::APPROVE)
                        });
                    }
                }
                _ => {}
            }
            return Action::Stay;
        }

        let Some(saved) = &self.saved else {
            return if code == "Esc" {
                Action::Back
            } else {
                Action::Stay
            };
        };
        let revision = saved.revision;
        let stored = !saved.cards.is_empty();
        let scoped = |op| PrivateRequest {
            account: self.account.clone(),
            revision,
            ..request(op)
        };
        self.status.clear();
        let (limit, multiline) = match self.page {
            Page::File(_) => (4096, false),
            Page::Search(_) => (120, false),
            _ => (LIMITS[self.selected], self.selected == 3),
        };
        match &mut self.page {
            Page::Edit(text) | Page::File(text) | Page::Search(text) => {
                if code == "Esc" {
                    self.page = Page::Details;
                    return Action::Stay;
                }
                if code == "Enter" && !key.alt {
                    match std::mem::take(&mut self.page) {
                        Page::File(path) if !path.trim().is_empty() => {
                            return Action::ReadFile(path)
                        }
                        Page::Search(term) if !term.trim().is_empty() => {
                            return Action::Request(PrivateRequest {
                                text: term.trim().into(),
                                ..request(op::SEARCH)
                            })
                        }
                        Page::Edit(value) => {
                            let i = self.selected;
                            *field(self.edit(), i) = value;
                            self.selected = (i + 1) % LABELS.len();
                        }
                        _ => {}
                    }
                } else {
                    let mut next = text.clone();
                    if key.ctrl && code == "u" {
                        next.clear();
                    } else if multiline && key.alt && code == "Enter" {
                        next.push('\n');
                    } else if !code.chars().any(char::is_control) {
                        typed(&mut next, key);
                    }
                    if next.len() <= limit {
                        *text = next;
                    } else {
                        self.status = format!("Use at most {limit} UTF-8 bytes.");
                    }
                }
            }
            Page::Pick(result, i) => match code {
                "Up" | "k" => *i = i.saturating_sub(1),
                "Down" | "j" => *i = (*i + 1).min(result.cards.len().saturating_sub(1)),
                "Enter" => {
                    if let Some(c) = result.cards.get(*i).cloned() {
                        self.pick(c, revision);
                    }
                }
                "Esc" => self.page = Page::Details,
                _ => {}
            },
            Page::Clear | Page::Discard => match code {
                "y" if matches!(self.page, Page::Clear) => {
                    return Action::Request(scoped(op::CLEAR))
                }
                "y" => {
                    self.draft = None;
                    self.page = Page::Details;
                }
                "Esc" | "n" => self.page = Page::Details,
                _ => {}
            },
            Page::Details => match code {
                "Esc" | "q" if self.draft.is_some() => self.page = Page::Discard,
                "Esc" | "q" => return Action::Back,
                "Up" | "k" | "BackTab" => self.selected = self.selected.saturating_sub(1),
                "Down" | "j" | "Tab" => self.selected = (self.selected + 1).min(LABELS.len() - 1),
                _ if self.stale() => {}
                "Enter" | "e" => {
                    self.page = Page::Edit(
                        self.value()
                            .map(|c| fields(c)[self.selected].to_owned())
                            .unwrap_or_default(),
                    )
                }
                "s" => {
                    if let Some((_, draft)) = &self.draft {
                        return Action::Request(PrivateRequest {
                            card: draft.clone(),
                            ..scoped(op::SAVE)
                        });
                    }
                }
                "u" if self.value().is_some_and(|c| !c.os_id.is_empty()) => {
                    self.edit().os_id.clear();
                    self.status = "Link removed from draft. Press s to save.".into();
                }
                _ if self.draft.is_some() => {
                    self.status = "Save the draft or discard it with Esc first.".into()
                }
                "c" if stored => self.page = Page::Clear,
                "x" if stored => return Action::Request(scoped(op::SAVE_FILE)),
                "i" => self.page = Page::File(String::new()),
                "f" if self.native => self.page = Page::Search(String::new()),
                "m" if self.native && self.owner == self.account => {
                    return Action::Request(request(op::MY_CARD))
                }
                "r" if self.native => {
                    if let Some(c) = self.value().filter(|c| !c.os_id.is_empty()) {
                        let mut req = request(op::REFRESH);
                        req.card.os_id = c.os_id.clone();
                        return Action::Request(req);
                    }
                }
                s if s.starts_with("field:") => {
                    if let Ok(i) = s[6..].parse::<usize>() {
                        if i < LABELS.len() {
                            self.selected = i;
                        }
                    }
                }
                _ => {}
            },
        }
        Action::Stay
    }
}

impl Panel {
    fn draw_review(
        &mut self,
        area: Rect,
        lines: &mut Vec<Line<'static>>,
        hits: &mut Vec<(usize, String)>,
    ) {
        self.can_share = false;
        let ask = self.request.as_ref().unwrap();
        let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
        let warn = Style::new().fg(Color::Yellow);
        lines.push(Line::styled("Share once from My card?", head));
        if self.expired {
            lines.push(Line::from("This request has ended. Press Esc to leave."));
            return;
        }
        let (which, purpose) = ask.text.split_once('\n').unwrap_or_default();
        let width = (area.width as usize).saturating_sub(1).max(2);
        let mut rows = Vec::new();
        wrap(&mut rows, &format!("Requesting app   {}", ask.app), width);
        wrap(&mut rows, &format!("Purpose   {}", purpose), width);
        wrap(&mut rows, "The app can keep a copy of these values.", width);
        let mut ready = self.saved.is_some() && !purpose.trim().is_empty() && ask.app == ask.origin;
        let empty = DeviceCard::default();
        let values = fields(self.value().unwrap_or(&empty));
        for group in which.split(',') {
            let span = match group {
                "name" => 0..1,
                "phone" => 1..2,
                "email" => 2..3,
                "address" => 3..8,
                _ => {
                    ready = false;
                    continue;
                }
            };
            if values[span.start].trim().is_empty() {
                ready = false;
            }
            for n in span {
                let text = values[n];
                if n > 3 && text.is_empty() {
                    continue;
                }
                wrap(
                    &mut rows,
                    &format!(
                        "{}   {}",
                        LABELS[n],
                        if text.is_empty() { "Missing" } else { text }
                    ),
                    width,
                );
            }
        }
        if !ready {
            let reason = if self.saved.is_none() {
                "Waiting for My card."
            } else {
                "Cannot share. Fill in the missing details first."
            };
            wrap(&mut rows, reason, width);
        }
        if !self.status.is_empty() {
            wrap(&mut rows, &self.status, width);
        }
        let page = (area.height as usize).saturating_sub(4);
        self.last = rows.len().saturating_sub(page);
        self.top = self.top.min(self.last);
        lines.extend(rows.into_iter().skip(self.top).take(page).map(Line::from));
        if page == 0 || width < 20 {
            lines.push(Line::styled("Enlarge the terminal.", warn));
        } else if self.top < self.last {
            lines.push(Line::styled("↓ Review all details", warn));
        } else if ready && !self.busy {
            self.can_share = true;
            hits.push((lines.len(), "a".into()));
            lines.push(Line::styled("a   Share once", head));
        }
        if !self.busy {
            hits.push((lines.len(), "d".into()));
            lines.push(Line::from("d   Decline"));
        }
    }

    pub fn draw(
        &mut self,
        area: Rect,
        lines: &mut Vec<Line<'static>>,
        cursor: &mut Option<(u16, u16)>,
        hits: &mut Vec<(usize, String)>,
    ) {
        if !self.active() {
            lines.push(Line::from("Account changed. Press Esc."));
            return;
        }
        if self.request.is_some() {
            self.draw_review(area, lines, hits);
            return;
        }
        let width = (area.width as usize).saturating_sub(2);
        let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
        let warn = Style::new().fg(Color::Yellow);
        let bold = Style::new().add_modifier(Modifier::BOLD);
        lines.push(Line::styled(
            format!("Private details · @{}", self.account),
            head,
        ));
        if let Some(state) = &self.saved {
            let empty = DeviceCard::default();
            let card = self.value().unwrap_or(&empty);
            let values = fields(card);
            let label = if self.stale() {
                "Changed elsewhere. Esc to discard draft."
            } else if self.draft.is_some() {
                "Unsaved draft · s save   Esc discard"
            } else if state.cards.is_empty() {
                "No saved details. Enter to add."
            } else if !card.os_id.is_empty() {
                "Saved locally · linked to device contact"
            } else {
                "Saved on this device"
            };
            lines.push(Line::styled(
                label,
                if self.draft.is_some() {
                    warn
                } else {
                    Style::new()
                },
            ));
            match &self.page {
                Page::Pick(reply, i) => {
                    lines.push(Line::styled(
                        "Choose a draft   ↑↓ select   Enter review   Esc cancel",
                        bold,
                    ));
                    let count = (area.height as usize).saturating_sub(6).max(1);
                    for (at, c) in reply
                        .cards
                        .iter()
                        .enumerate()
                        .skip(i / count * count)
                        .take(count)
                    {
                        let label = format!(
                            "{} {}   {}   {}",
                            if at == *i { "▸" } else { " " },
                            c.name,
                            c.phone,
                            c.email
                        );
                        lines.push(Line::styled(
                            cut(&plain(&label), width),
                            if at == *i { head } else { Style::new() },
                        ));
                    }
                    if reply.more {
                        lines.push(Line::styled(
                            "More matches. Narrow the search or split the vCard file.",
                            warn,
                        ));
                    }
                }
                Page::Clear => {
                    lines.push(Line::styled("Delete private details on this device?", warn));
                    lines.push(Line::from("The original address book is unchanged."));
                    lines.push(Line::from("y Delete    n Keep"));
                }
                Page::Discard => {
                    lines.push(Line::styled("Discard your unsaved changes?", warn));
                    lines.push(Line::from("y Discard   n Continue editing"));
                }
                Page::File(text) | Page::Search(text) | Page::Edit(text) => {
                    let label = match self.page {
                        Page::File(_) => "Path to a UTF-8 vCard file",
                        Page::Search(_) => "Name to find in device contacts",
                        _ => LABELS[self.selected],
                    };
                    lines.push(Line::styled(label, bold));
                    if matches!(self.page, Page::Search(_)) {
                        lines.push(Line::styled("Your system may ask for access.", warn));
                    }
                    lines.push(Line::from("Enter accept   Ctrl+u clear   Esc cancel"));
                    if matches!(self.page, Page::Edit(_)) && self.selected == 3 {
                        lines.push(Line::from("Alt+Enter adds an address line."));
                    }
                    let mut wrapped = Vec::new();
                    wrap(&mut wrapped, &text.replace('\n', " ↵ "), width.max(2));
                    let count = (area.height as usize)
                        .saturating_sub(lines.len() + 2)
                        .max(1);
                    let at = wrapped.len().saturating_sub(count);
                    for line in wrapped.into_iter().skip(at) {
                        let l = Line::from(line);
                        *cursor = Some((
                            (l.width() as u16).min(area.width.saturating_sub(1)),
                            lines.len() as u16,
                        ));
                        lines.push(l);
                    }
                }
                Page::Details => {
                    let page = (area.height as usize).saturating_sub(9).max(1);
                    for (i, v) in values
                        .iter()
                        .enumerate()
                        .skip(self.selected / page * page)
                        .take(page)
                    {
                        let current = i == self.selected;
                        let text = format!(
                            "{} {:<12} {}",
                            if current { "▸" } else { " " },
                            LABELS[i],
                            if v.is_empty() { "—".into() } else { plain(v) }
                        );
                        hits.push((lines.len(), format!("field:{i}")));
                        lines.push(Line::styled(
                            cut(&text, width),
                            if current { head } else { Style::new() },
                        ));
                    }
                    lines.push(Line::from("↑↓ select   Enter edit   s save"));
                    if self.draft.is_none() {
                        lines.push(Line::from("i Import vCard   x Export vCard   c Clear"));
                        if self.native {
                            let own = if self.owner == self.account {
                                "   m Load My Card"
                            } else {
                                ""
                            };
                            lines.push(Line::from(format!("f Find device contact{own}")));
                            lines.push(Line::styled("Your system may ask for access.", warn));
                        }
                    }
                    if !card.os_id.is_empty() {
                        lines.push(Line::from(if self.native && self.draft.is_none() {
                            "r Refresh from device   u Unlink"
                        } else {
                            "u Unlink"
                        }));
                    }
                }
            }
        }
        if !self.status.is_empty() {
            lines.push(Line::styled(cut(&plain(&self.status), width), warn));
        } else if self.saved.is_none() {
            lines.push(Line::from("Loading…"));
        }
    }
}

fn update(epoch: u64, f: impl FnOnce(&mut Panel)) -> bool {
    with(|b| {
        if let Some(panel) = b.card.as_mut().filter(|p| p.epoch == epoch && p.active()) {
            f(panel);
            true
        } else {
            false
        }
    })
}

// File dialogs and OS permission sheets can wait for a human. All calls
// including capability detection go only to the Contacts plugin.
pub(super) async fn call(req: PrivateRequest) -> Result<PrivateReply> {
    let answer = api::api::Proxy(Remote::to(host::service()).timeout(0))
        .private_cards(psio::to_pssz(&req))
        .await?;
    Ok(psio::from_pssz(&answer)?)
}

pub fn start(account: String, my_card: bool) {
    open(account, my_card, None);
}
pub fn review(ask: Asking) {
    open(host::user(), false, Some(ask));
}

fn open(account: String, my_card: bool, ask: Option<Asking>) {
    if host::user().is_empty() {
        return;
    }
    enter(Mode::PrivateCard);
    let review = ask.is_some();
    if review {
        term::client().hint(REVIEW.into());
    }
    let query = live_query(&account);
    let epoch = with(|b| {
        b.card_epoch = b.card_epoch.wrapping_add(1);
        b.message.clear();
        b.report.clear();
        b.card = Some(Panel {
            account,
            my_card,
            request: ask,
            epoch: b.card_epoch,
            owner: host::user(),
            chain: host::chain(),
            ..Default::default()
        });
        b.card_epoch
    });
    let watch = live::watch(&host::service(), query, move |item| {
        update(epoch, |p| {
            match item.and_then(|item| Ok(psio::from_pssz::<PrivateReply>(&item.answer)?)) {
                Ok(state) => p.snapshot(state),
                Err(error) => {
                    p.saved = None;
                    p.draft = None;
                    p.page = Page::Details;
                    p.can_share = false;
                    p.status = error.text().into();
                }
            }
        });
        redraw();
    });
    update(epoch, |p| p.watch = Some(watch));
    if !review {
        pcp::spawn(async move {
            if update(epoch, |_| {}) {
                let available = call(request(op::AVAILABLE))
                    .await
                    .is_ok_and(|r| r.available);
                update(epoch, |p| p.native = available);
                redraw();
            }
            Ok(())
        });
    }
}

async fn import(path: String, epoch: u64) -> Result<PrivateReply> {
    let bytes = term::ask_client().file(path.trim().to_owned()).await?;
    if bytes.len() > api::MAX_IMPORT {
        return Err(pcp::Error::new("Choose a file up to 512 KiB."));
    }
    let text =
        String::from_utf8(bytes).map_err(|_| pcp::Error::new("Choose a UTF-8 vCard file."))?;
    if !update(epoch, |_| {}) {
        return Err(pcp::Error::new("Card closed."));
    }
    call(PrivateRequest {
        text,
        ..request(op::IMPORT)
    })
    .await
}

pub async fn key(key: &Key) {
    let Some((epoch, action, my_card, revision)) = with(|b| {
        let p = b.card.as_mut()?;
        let action = p.select(key);
        Some((
            p.epoch,
            action,
            p.my_card && p.active(),
            p.saved.as_ref().map(|s| s.revision),
        ))
    }) else {
        return;
    };
    match action {
        Action::Stay => return,
        Action::Back => {
            if my_card {
                open_my_card();
            } else {
                enter(Mode::List);
            }
            return;
        }
        _ => {}
    }
    update(epoch, |p| {
        p.busy = true;
        p.can_share = false;
        p.status = "Working…".into();
    });
    redraw();
    let (op, result) = match action {
        Action::Request(req) => (req.op, call(req).await),
        Action::ReadFile(path) => (op::IMPORT, import(path, epoch).await),
        Action::Decline(id) => (
            op::APPROVE,
            plugin()
                .answer_request(id, false)
                .await
                .map(|_| PrivateReply::default()),
        ),
        _ => return,
    };
    let mut done = false;
    update(epoch, |p| {
        p.busy = false;
        p.page = Page::Details;
        match result {
            Err(e) => p.status = e.text().to_owned(),
            Ok(_) if op == op::APPROVE => done = true,
            Ok(_) if op == op::SAVE_FILE => p.status = "vCard saved.".into(),
            Ok(_) if op == op::SAVE || op == op::CLEAR => {
                p.draft = None;
                p.status = if op == op::CLEAR {
                    "Private details cleared."
                } else {
                    "Saved on this device."
                }
                .into();
            }
            Ok(_) if revision != p.saved.as_ref().map(|s| s.revision) || revision.is_none() => {
                p.status = "This card changed. Import again.".into();
            }
            Ok(mut r) => match r.cards.len() {
                0 => p.status = "No matching cards.".into(),
                1 if !r.more => p.pick(r.cards.remove(0), revision.unwrap_or_default()),
                _ => {
                    p.page = Page::Pick(r, 0);
                    p.status.clear();
                }
            },
        }
    });
    if done {
        enter(Mode::List);
        say(Ok(if key.code == "a" {
            "Shared once."
        } else {
            "Request declined."
        }
        .into()));
    }
}
