//! Contacts owns the block list. Watch the account names together, but
//! decrypt the optional reason only while that individual entry is open.
use super::*;
use api::cards::{blocked_query, PrivateReply, PrivateRequest, BLOCK, UNBLOCK};

pub const HINT: &str = "a add account   ↑↓ list   Enter review   e reason   u unblock   Esc back";

#[derive(Default)]
struct Detail {
    account: String,
    saved: Option<PrivateReply>,
    reason: String,
    draft: Option<String>,
    removing: bool,
    watch: Option<live::Watch>,
}

#[derive(Default)]
pub struct Panel {
    owner: String,
    chain: String,
    epoch: u64,
    current: Option<String>,
    list: Option<live::Watch>,
    rows: Vec<String>,
    selected: usize,
    typing: Option<String>,
    detail: Option<Detail>,
    message: String,
    busy: bool,
}

enum Intent {
    None,
    Back,
    Review(String),
    Save(PrivateRequest),
}

fn input(text: &mut String, key: &Key, limit: usize) -> bool {
    if key.ctrl && key.code == "u" {
        text.clear();
        return true;
    }
    let mut next = text.clone();
    if !key.code.chars().any(char::is_control) {
        typed(&mut next, key);
    }
    if next.len() > limit {
        return false;
    }
    *text = next;
    true
}

impl Panel {
    fn active(&self) -> bool {
        self.owner == host::user() && self.chain == host::chain()
    }

    fn select(&mut self, key: &Key) -> Intent {
        if !self.active() {
            return Intent::Back;
        }
        if self.busy {
            return Intent::None;
        }
        let code = key.code.as_str();
        self.message.clear();
        if let Some(text) = &mut self.typing {
            match code {
                "Esc" => self.typing = None,
                "Enter" => {
                    let account = text.trim().trim_start_matches('@').to_string();
                    if account == self.owner || account.is_empty() {
                        self.message = "Enter another account’s name.".into();
                    } else {
                        return Intent::Review(account);
                    }
                }
                _ => {
                    if !input(text, key, 65) {
                        self.message = "Enter an account of at most 64 bytes.".into();
                    }
                }
            }
        } else if let Some(detail) = &mut self.detail {
            let Some(snapshot) = &detail.saved else {
                if code == "Esc" {
                    self.detail = None;
                }
                return Intent::None;
            };
            if let Some(draft) = &mut detail.draft {
                match code {
                    "Esc" => detail.draft = None,
                    "Enter" => detail.reason = detail.draft.take().unwrap_or_default(),
                    _ => {
                        if !input(draft, key, 280) {
                            self.message = "Use at most 280 UTF-8 bytes.".into();
                        }
                    }
                }
            } else if detail.removing {
                match code {
                    "n" | "Esc" => detail.removing = false,
                    "y" => {
                        return Intent::Save(PrivateRequest {
                            op: UNBLOCK,
                            account: detail.account.clone(),
                            revision: snapshot.revision,
                            ..Default::default()
                        })
                    }
                    _ => {}
                }
            } else {
                match code {
                    "Esc" | "q" => self.detail = None,
                    "e" => detail.draft = Some(detail.reason.clone()),
                    "u" if snapshot.available => detail.removing = true,
                    "b" if !snapshot.available => {
                        return Intent::Save(detail.write(snapshot.revision))
                    }
                    "s" if snapshot.available && detail.reason != snapshot.text => {
                        return Intent::Save(detail.write(snapshot.revision))
                    }
                    _ => {}
                }
            }
        } else {
            match code {
                "Esc" | "q" => return Intent::Back,
                "a" => self.typing = Some(String::new()),
                "Up" | "k" => self.selected = self.selected.saturating_sub(1),
                "Down" | "j" => {
                    self.selected = (self.selected + 1).min(self.rows.len().saturating_sub(1))
                }
                "Enter" => {
                    if let Some(account) = self.rows.get(self.selected) {
                        return Intent::Review(account.clone());
                    }
                }
                "s" => {
                    if let Some(account) = &self.current {
                        return Intent::Review(account.clone());
                    }
                }
                _ => {
                    if let Some(row) = code
                        .strip_prefix("block:")
                        .and_then(|n| n.parse::<usize>().ok())
                        .and_then(|n| self.rows.get(n))
                    {
                        return Intent::Review(row.clone());
                    }
                }
            }
        }
        Intent::None
    }

    pub fn draw(
        &self,
        area: Rect,
        lines: &mut Vec<Line<'static>>,
        cursor: &mut Option<(u16, u16)>,
        hits: &mut Vec<(usize, String)>,
    ) {
        if !self.active() {
            lines.push(Line::from("Account changed. Press Esc."));
            return;
        }
        let width = (area.width as usize).saturating_sub(2).max(2);
        let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
        let warn = Style::new().fg(Color::Yellow);
        lines.push(Line::styled("Blocked · this device", head));
        if let Some(detail) = &self.detail {
            lines.push(Line::from(format!("@{}", detail.account)));
            if let Some(snapshot) = &detail.saved {
                if detail.removing {
                    lines.push(Line::styled("Unblock and erase the private reason?", warn));
                    lines.push(Line::from("y Unblock    n Cancel"));
                } else if detail.draft.is_none() {
                    if snapshot.available {
                        lines.push(Line::from("e Edit reason   u Unblock   Esc Back"));
                        if snapshot.text != detail.reason {
                            lines.push(Line::styled("s Save changed reason", head));
                        }
                    } else {
                        lines.push(Line::from("Compatible apps can hide incoming text"));
                        lines.push(Line::from("from this account. The list and private"));
                        lines.push(Line::from("reasons stay on this device."));
                        lines.push(Line::from("Your contacts stay unchanged."));
                        lines.push(Line::from("e Add private reason   Esc Cancel"));
                        hits.push((lines.len(), "b".into()));
                        lines.push(Line::styled("b Block account", head));
                    }
                    let mut rows = vec![];
                    cards::wrap(
                        &mut rows,
                        &format!(
                            "Private reason   {}",
                            if detail.reason.is_empty() {
                                "None"
                            } else {
                                &detail.reason
                            }
                        ),
                        width,
                    );
                    lines.extend(rows.into_iter().map(Line::from));
                }
            } else if self.message.is_empty() {
                lines.push(Line::from("Loading…"));
            }
        } else if self.typing.is_none() {
            hits.push((lines.len(), "a".into()));
            lines.push(Line::from("a Add any account"));
            if let Some(contact) = &self.current {
                hits.push((lines.len(), "s".into()));
                lines.push(Line::from(format!(
                    "s Review selected contact   @{contact}"
                )));
            }
            if self.rows.is_empty() {
                lines.push(Line::from("No blocked accounts."));
            }
            let count = (area.height as usize).saturating_sub(6).max(1);
            for (i, name) in self
                .rows
                .iter()
                .enumerate()
                .skip(self.selected / count * count)
                .take(count)
            {
                hits.push((lines.len(), format!("block:{i}")));
                lines.push(if i == self.selected {
                    Line::styled(format!("▸ @{name}"), head)
                } else {
                    Line::from(format!("  @{name}"))
                });
            }
        }
        let reason = self.detail.as_ref().and_then(|d| d.draft.as_ref());
        if let Some(text) = self.typing.as_ref().or(reason) {
            lines.push(Line::styled(
                if reason.is_some() {
                    "Private reason · optional"
                } else {
                    "Account name"
                },
                head,
            ));
            lines.push(Line::from("Enter review   Ctrl+u clear   Esc cancel"));
            let mut rows = vec![];
            cards::wrap(&mut rows, text, width);
            let skip = rows.len().saturating_sub(
                (area.height as usize)
                    .saturating_sub(lines.len() + 2)
                    .max(1),
            );
            for row in rows.into_iter().skip(skip) {
                let line = Line::from(row);
                *cursor = Some((
                    (line.width() as u16).min(area.width.saturating_sub(1)),
                    lines.len() as u16,
                ));
                lines.push(line);
            }
        }
        if !self.message.is_empty() {
            lines.push(Line::styled(cut(&self.message, width), warn));
        }
    }
}
impl Detail {
    fn write(&self, revision: u64) -> PrivateRequest {
        PrivateRequest {
            op: BLOCK,
            account: self.account.clone(),
            text: self.reason.clone(),
            revision,
            ..Default::default()
        }
    }
}

fn update(epoch: u64, f: impl FnOnce(&mut Panel)) {
    with(|b| {
        if let Some(panel) = b
            .blocked
            .as_mut()
            .filter(|p| p.epoch == epoch && p.active())
        {
            f(panel);
        }
    })
}
pub fn start(current: Option<String>) {
    enter(Mode::Blocked);
    let epoch = with(|b| {
        b.card_epoch = b.card_epoch.wrapping_add(1);
        b.message.clear();
        b.report.clear();
        b.blocked = Some(Panel {
            owner: host::user(),
            chain: host::chain(),
            epoch: b.card_epoch,
            current,
            ..Default::default()
        });
        b.card_epoch
    });
    let watch = live::watch(&host::service(), blocked_query(""), move |item| {
        update(epoch, |p| {
            match item.and_then(|i| Ok(psio::from_pssz::<Vec<String>>(&i.answer)?)) {
                Ok(rows) => {
                    let selected = p
                        .rows
                        .get(p.selected)
                        .and_then(|name| rows.iter().position(|row| row == name));
                    p.selected =
                        selected.unwrap_or_else(|| p.selected.min(rows.len().saturating_sub(1)));
                    p.rows = rows;
                }
                Err(e) => {
                    p.rows.clear();
                    p.message = e.text().into();
                }
            }
        });
        redraw();
    });
    update(epoch, |p| p.list = Some(watch));
}

fn review(epoch: u64, account: String) {
    update(epoch, |p| {
        p.typing = None;
        p.detail = Some(Detail {
            account: account.clone(),
            ..Default::default()
        });
    });
    let watch = live::watch(&host::service(), blocked_query(&account), move |item| {
        update(epoch, |p| {
            let Some(d) = p.detail.as_mut().filter(|d| d.account == account) else {
                return;
            };
            match item.and_then(|i| Ok(psio::from_pssz::<PrivateReply>(&i.answer)?)) {
                Ok(row) => {
                    if d.saved.is_some() && !p.busy {
                        p.message = "Block changed. Review the current details.".into();
                    }
                    d.reason = row.text.clone();
                    d.saved = Some(row);
                    d.draft = None;
                    d.removing = false;
                }
                Err(e) => {
                    d.saved = None;
                    p.message = format!("{}   Esc back", e.text());
                }
            }
        });
        redraw();
    });
    update(epoch, |p| {
        if let Some(d) = &mut p.detail {
            d.watch = Some(watch);
        }
    });
}

pub async fn key(key: &Key) {
    let Some((epoch, action)) = with(|b| {
        let p = b.blocked.as_mut()?;
        Some((p.epoch, p.select(key)))
    }) else {
        return;
    };
    match action {
        Intent::Back => enter(Mode::List),
        Intent::None => {}
        Intent::Review(account) => review(epoch, account),
        Intent::Save(req) => {
            let msg = if req.op == UNBLOCK {
                "Account unblocked."
            } else if req.revision == 0 {
                "Account blocked."
            } else {
                "Private reason saved."
            };
            update(epoch, |p| {
                p.busy = true;
                p.message = "Saving…".into();
            });
            redraw();
            let result = cards::call(req).await;
            update(epoch, |p| {
                p.busy = false;
                match result {
                    Ok(_) => {
                        p.detail = None;
                        p.message = msg.into();
                    }
                    Err(e) => p.message = e.text().into(),
                }
            })
        }
    }
}
