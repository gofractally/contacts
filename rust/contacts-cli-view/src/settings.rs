//! App-owned local controls. This is a view of Contacts, with no direct
//! access to any provider, app table, network query or command parser.
use super::*;
use api::contact_settings::{self as cs, Edit, Field, Schema, Snapshot, Value};

pub const HINT: &str =
    "↑↓ select   Enter open/edit/save   ←→ adjust   r restore default   Esc back";

#[derive(Default)]
struct Consent {
    top: usize,
    last: usize,
    can_allow: bool,
    checks: bool,
}

#[derive(Default)]
pub struct Panel {
    account: String,
    owner: String,
    chain: String,
    apps: Vec<String>,
    inventory: Option<live::Watch>,
    session: u64,
    selected: usize,
    app: String,
    consent: Option<Consent>,
    schema: Schema,
    current: Option<Snapshot>,
    field: usize,
    draft: Option<Edit>,
    watch: Option<live::Watch>,
    busy: bool,
    epoch: u64,
    status: String,
}

enum Intent {
    Open(String),
    Allow(String, bool),
    Commit(String, Edit),
    Launch(String),
    Back,
    None,
}

fn editable(f: &Field) -> bool {
    matches!(f.kind, cs::TOGGLE | cs::TEXT | cs::SLIDER | cs::CHOICE)
}

fn description(f: &Field, v: &Value, app: &str) -> String {
    match f.kind {
        cs::TOGGLE => {
            if v.number == 0 {
                "Off".into()
            } else {
                "On".into()
            }
        }
        cs::SLIDER => v.number.to_string(),
        cs::CHOICE => f
            .choices
            .get(v.number as usize)
            .cloned()
            .unwrap_or_default(),
        cs::METRIC => format!("{} / {}", v.number, f.max),
        cs::LINK => format!("Open {app}"),
        _ => v.text.clone(),
    }
}

impl Panel {
    fn active(&self) -> bool {
        self.owner == host::user() && self.chain == host::chain()
    }
    fn close_app(&mut self) {
        self.busy = false;
        self.consent = None;
        self.watch = None;
        self.app.clear();
        self.schema = Schema::default();
        self.current = None;
        self.field = 0;
        self.draft = None;
        self.status.clear();
    }

    // A second Contacts window can revoke access while this panel is open.
    pub fn permissions_changed(&mut self, before: &[Granted], after: &[Granted]) {
        let granted = |list: &[Granted]| {
            list.iter().any(|g| {
                matches!(g.what.as_str(), what::ANNOTATE | what::ANNOTATE_BLOCKS)
                    && g.app.strip_suffix("/annotate") == Some(self.app.as_str())
            })
        };
        if granted(before) && !granted(after) {
            self.close_app();
            self.epoch = 0;
            self.status = "Card access revoked.".into();
        }
    }

    fn select(&mut self, key: &Key) -> Intent {
        let code = key.code.as_str();
        if !self.active() {
            return Intent::Back;
        }
        if self.busy {
            return if code == "Esc" {
                Intent::Back
            } else {
                Intent::None
            };
        }
        if let Some(consent) = self.consent.as_mut() {
            match code {
                "Esc" | "n" => self.close_app(),
                "Up" | "k" => consent.top = consent.top.saturating_sub(1),
                "Down" | "j" => consent.top = (consent.top + 1).min(consent.last),
                "y" if consent.can_allow => return Intent::Allow(self.app.clone(), consent.checks),
                _ => {}
            }
            return Intent::None;
        }
        if self.app.is_empty() {
            match code {
                "Esc" | "q" => return Intent::Back,
                "Up" | "k" => self.selected = self.selected.saturating_sub(1),
                "Down" | "j" => {
                    self.selected = (self.selected + 1).min(self.apps.len().saturating_sub(1))
                }
                "Enter" => match self.apps.get(self.selected) {
                    Some(app) => return Intent::Open(app.clone()),
                    None => {}
                },
                _ => {}
            }
            return Intent::None;
        }
        if code == "Esc" {
            if self.draft.take().is_none() {
                self.close_app();
            }
            self.status.clear();
            return Intent::None;
        }
        let Some(snapshot) = &self.current else {
            return Intent::None;
        };
        let Some(field) = self.schema.fields.get(self.field) else {
            return Intent::None;
        };
        let Some(value) = snapshot.values.iter().find(|v| v.id == field.id) else {
            return Intent::None;
        };
        if let Some(draft) = self.draft.as_mut() {
            if draft.revision != snapshot.revision {
                self.status = "Changed elsewhere. Press Esc to see the latest value.".into();
                return Intent::None;
            }
            if code == "Enter" {
                return Intent::Commit(self.app.clone(), draft.clone());
            }
            if field.kind == cs::TEXT {
                let mut text = draft.value.text.clone();
                if typed(&mut text, key) && !text.chars().any(char::is_control) {
                    if text.len() <= field.max as usize {
                        draft.value.text = text;
                        self.status.clear();
                    } else {
                        self.status = format!("Use at most {} UTF-8 bytes.", field.max);
                    }
                }
            } else {
                let direction: i64 = match code {
                    "Left" | "-" => -1,
                    "Right" | "+" => 1,
                    _ => 0,
                };
                let (min, max, step) = if field.kind == cs::CHOICE {
                    (0, field.choices.len().saturating_sub(1) as i32, 1)
                } else {
                    (field.min, field.max, field.step)
                };
                draft.value.number = (i64::from(draft.value.number) + direction * i64::from(step))
                    .clamp(i64::from(min), i64::from(max))
                    as i32;
            }
            return Intent::None;
        }
        self.status.clear();
        let edit = |value| Edit {
            account: self.account.clone(),
            revision: snapshot.revision,
            value,
        };
        match code {
            "Up" | "k" => self.field = self.field.saturating_sub(1),
            "Down" | "j" => {
                self.field = (self.field + 1).min(self.schema.fields.len().saturating_sub(1))
            }
            "r" if editable(field) && !value.inherited => {
                return Intent::Commit(
                    self.app.clone(),
                    edit(Value {
                        id: field.id,
                        inherited: true,
                        ..Default::default()
                    }),
                )
            }
            "Enter" if field.kind == cs::LINK => return Intent::Launch(self.app.clone()),
            "Enter" if editable(field) => {
                let mut value = value.clone();
                value.inherited = false;
                if field.kind == cs::TOGGLE {
                    value.number = 1 - value.number;
                    return Intent::Commit(self.app.clone(), edit(value));
                }
                self.draft = Some(edit(value));
            }
            _ => {}
        }
        Intent::None
    }

    pub fn draw(
        &mut self,
        area: Rect,
        lines: &mut Vec<Line<'static>>,
        cursor: &mut Option<(u16, u16)>,
    ) {
        if !self.active() {
            lines.push(Line::from("Session changed. Press Esc."));
            return;
        }
        let head = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
        let dim = Style::new().fg(Color::DarkGray);
        let width = (area.width as usize).saturating_sub(2);
        let size = (area.height as usize).saturating_sub(8).max(1);
        if let Some(consent) = self.consent.as_mut() {
            lines.push(Line::styled("Allow card access?", head));
            let mut body = Vec::new();
            for line in [
                format!(
                    "{} will see the account IDs of cards you open in its panel.",
                    self.app
                ),
                "You will see its fields and controls on this device.".into(),
                "This gives no access to your list, private details or contact notes.".into(),
                if consent.checks {
                    "It can check if an account is blocked, but cannot read your reasons.".into()
                } else {
                    "It does not allow general membership checks.".into()
                },
                "Revoke in App permissions (g), then press x.".into(),
            ] {
                cards::wrap(&mut body, &line, width.max(1));
            }
            let space = (area.height as usize).saturating_sub(2);
            consent.last = body.len().saturating_sub(space);
            consent.top = consent.top.min(consent.last);
            consent.can_allow = space > 0 && consent.top == consent.last;
            lines.extend(
                body.into_iter()
                    .skip(consent.top)
                    .take(space)
                    .map(Line::from),
            );
            lines.push(Line::styled(
                if consent.can_allow {
                    "y Allow card access    n Cancel"
                } else {
                    "↓ Read more    n Cancel"
                },
                head,
            ));
            return;
        }
        let header = if self.app.is_empty() {
            "App settings"
        } else {
            &self.app
        };
        lines.push(Line::styled(
            format!("{header} · @{} · this device", self.account),
            head,
        ));
        if self.app.is_empty() {
            lines.push(Line::styled(
                if self.apps.is_empty() {
                    "No installed apps offer contact settings."
                } else {
                    "Choose an app to see its fields and controls."
                },
                dim,
            ));
        } else {
            lines.push(Line::styled(
                "Live fields and personal controls · other contact fields stay private",
                dim,
            ));
        }
        lines.push(Line::from(""));
        let mut row = |selected: bool, text: String| {
            let (mark, style) = if selected {
                ("▸", head)
            } else {
                (" ", Style::new())
            };
            lines.push(Line::styled(format!("{mark} {}", cut(&text, width)), style));
        };
        if self.app.is_empty() {
            let start = (self.selected / size) * size;
            for i in (start..self.apps.len()).take(size) {
                row(i == self.selected, self.apps[i].clone());
            }
        } else if let Some(snapshot) = self.current.as_ref() {
            let start = (self.field / size) * size;
            for (i, field) in self.schema.fields.iter().enumerate().skip(start).take(size) {
                if let Some(v) = snapshot.values.iter().find(|v| v.id == field.id) {
                    let default = if editable(field) && v.inherited {
                        " · default"
                    } else if matches!(field.kind, cs::STATUS | cs::METRIC) {
                        " · read only"
                    } else {
                        ""
                    };
                    row(
                        i == self.field,
                        format!(
                            "{}   {}{default}",
                            field.label,
                            description(field, v, &self.app)
                        ),
                    );
                }
            }
            if let Some(field) = self.schema.fields.get(self.field) {
                lines.push(Line::from(""));
                lines.push(Line::styled(cut(&field.help, width), dim));
                if let Some(edit) = &self.draft {
                    let display = description(field, &edit.value, &self.app);
                    let text = if field.kind == cs::TEXT {
                        let skip = display
                            .chars()
                            .count()
                            .saturating_sub(width.saturating_sub(9));
                        format!(
                            "  Edit   {}",
                            display.chars().skip(skip).collect::<String>()
                        )
                    } else {
                        format!("  ← {} →   Enter to save", display)
                    };
                    if field.kind == cs::TEXT {
                        *cursor = Some((text.chars().count() as u16, lines.len() as u16));
                    }
                    lines.push(Line::styled(text, head));
                }
            }
        }
        if !self.status.is_empty() {
            lines.push(Line::styled(
                cut(&self.status, width),
                Style::new().fg(Color::Yellow),
            ));
        }
    }
}

// Guard every asynchronous completion, including an answer racing withdrawal.
fn update(epoch: u64, f: impl FnOnce(&mut Panel)) {
    with(|b| {
        if let Some(panel) = b
            .settings
            .as_mut()
            .filter(|p| p.epoch == epoch && p.active())
        {
            f(panel);
        }
    });
}
pub async fn start(account: String) {
    enter(Mode::Settings);
    let epoch = with(|b| {
        b.settings_epoch = b.settings_epoch.wrapping_add(1);
        b.message.clear();
        b.report.clear();
        b.settings = Some(Panel {
            epoch: b.settings_epoch,
            session: b.settings_epoch,
            account,
            owner: host::user(),
            chain: host::chain(),
            busy: true,
            status: "Loading apps…".into(),
            ..Default::default()
        });
        b.settings_epoch
    });
    redraw();
    let watch = live::watch(&host::service(), b"CI01".to_vec(), move |item| {
        let result = item.and_then(|r| Ok(psio::from_pssz::<Vec<String>>(&r.answer)?));
        with(|b| {
            let Some(p) = b
                .settings
                .as_mut()
                .filter(|p| p.session == epoch && p.active())
            else {
                return;
            };
            let selected = p.apps.get(p.selected).cloned();
            // A same-name replacement can have a new disclosure. Discard the
            // old draft and require a fresh selection before any user action.
            let changed = !p.app.is_empty();
            p.close_app();
            p.epoch = 0;
            p.apps.clear();
            p.selected = 0;
            match result {
                Ok(apps) => {
                    p.selected = apps
                        .iter()
                        .position(|app| Some(app) == selected.as_ref())
                        .unwrap_or_default();
                    p.apps = apps;
                    if changed {
                        p.status = "Installed apps changed. Choose an app to continue.".into();
                    }
                }
                Err(err) => p.status = err.text().to_string(),
            }
        });
        redraw();
    });
    with(|b| {
        if let Some(p) = b
            .settings
            .as_mut()
            .filter(|p| p.session == epoch && p.active())
        {
            p.inventory = Some(watch);
        }
    });
}
pub async fn key(key: &Key) {
    let (intent, epoch) = with(|b| {
        let Some(p) = b.settings.as_mut() else {
            return (Intent::Back, 0);
        };
        let intent = p.select(key);
        if matches!(intent, Intent::Open(_) | Intent::Allow(..)) || (p.app.is_empty() && !p.busy) {
            b.settings_epoch = b.settings_epoch.wrapping_add(1);
            p.epoch = b.settings_epoch;
        }
        (intent, p.epoch)
    });
    let allowing = matches!(intent, Intent::Allow(..));
    let include_checks = matches!(intent, Intent::Allow(_, true));
    match intent {
        Intent::None => {}
        Intent::Back => enter(Mode::List),
        Intent::Launch(app) => {
            term::client().open(app);
        }
        Intent::Open(app) | Intent::Allow(app, _) => {
            update(epoch, |p| {
                p.app = app.clone();
                p.consent = None;
                p.busy = true;
                p.status = "Checking card access…".into();
            });
            redraw();
            // No provider call or account disclosure until the local grant is confirmed.
            let permission = if include_checks {
                let body = psio::to_pssz(&(&app, true, true));
                plugin()
                    .card_access(body)
                    .await
                    .and_then(|bytes| Ok(psio::from_pssz::<bool>(&bytes)?))
            } else if allowing {
                plugin().set_annotation_access(app.clone(), true).await
            } else {
                plugin().annotation_access(app.clone()).await
            };
            let mut checks = false;
            let permission = if matches!(permission, Ok(false)) {
                let mut query = vec![4];
                query.extend(psio::to_pssz(&app));
                plugin().app_panel(query).await.and_then(|bytes| {
                    checks = psio::from_pssz::<(String, bool)>(&bytes)?.1;
                    Ok(false)
                })
            } else {
                permission
            };
            let mut allowed = false;
            update(epoch, |p| match permission {
                Ok(true) => {
                    allowed = true;
                    p.status = "Opening settings…".into();
                }
                Ok(false) => {
                    p.busy = false;
                    p.status.clear();
                    p.consent = Some(Consent {
                        checks,
                        ..Default::default()
                    });
                }
                Err(error) => {
                    p.busy = false;
                    p.status = error.text().to_owned();
                }
            });
            if !allowed {
                return;
            }
            redraw();
            let schema = plugin().app_schema(app.clone()).await;
            let mut query = None;
            update(epoch, |p| {
                p.busy = false;
                match schema.and_then(|s| s.check().map(|_| s)) {
                    Ok(s) => {
                        p.schema = s;
                        query = Some(cs::watch_query(&app, &p.account));
                    }
                    Err(error) => p.status = error.text().to_string(),
                }
            });
            if let Some(query) = query {
                let watch = live::watch(&host::service(), query, move |item| {
                    update(epoch, |p| {
                        match item.and_then(|live| {
                            let s: Snapshot = psio::from_pssz(&live.answer)?;
                            p.schema.validate(&s)?;
                            Ok(s)
                        }) {
                            Ok(s) => {
                                if p.draft.as_ref().is_some_and(|e| e.revision != s.revision)
                                    && !p.busy
                                {
                                    p.status =
                                        "Changed elsewhere. Press Esc to see the latest value."
                                            .into();
                                } else if p.current.is_none() {
                                    p.status.clear();
                                }
                                p.current = Some(s);
                            }
                            Err(error) => {
                                p.close_app();
                                p.epoch = 0;
                                p.status = error.text().to_string();
                            }
                        }
                    });
                    redraw();
                });
                update(epoch, |p| p.watch = Some(watch));
            }
        }
        Intent::Commit(app, edit) => {
            update(epoch, |p| {
                p.busy = true;
                p.status = "Saving…".into();
            });
            redraw();
            let reset = edit.value.inherited;
            let result = plugin().set_app_setting(app, edit).await;
            update(epoch, |p| {
                p.busy = false;
                match result {
                    Ok(_) => {
                        p.draft = None;
                        p.status = if reset {
                            "Default restored.".into()
                        } else {
                            "Saved on this device.".into()
                        };
                    }
                    Err(err) => p.status = err.text().to_string(),
                }
            });
        }
    }
}
