//! The public editor belongs to My card. Its draft starts from the public
//! snapshot alone. The Contacts plugin owns conflict checks and publication.
use super::*;

pub const HINT: &str =
    "n name   b bio   o provider   c choose photo   r remove   p publish   Esc back";
const LABELS: [&str; 3] = ["Display name", "Bio", "Provider (optional)"];
const MAX_JPEG: usize = 100 * 1024;
const PHOTO_HELP: &str = "Choose a JPEG of at most 100 KiB.";
type Snapshot = (String, String, String, String, String);

#[derive(Default)]
pub struct Panel {
    owner: String,
    chain: String,
    epoch: u64,
    token: String,
    original: [String; 3],
    fields: [String; 3],
    editing: Option<(usize, String)>,
    has_photo: bool,
    photo: Option<Vec<u8>>,
    remove: bool,
    confirm: bool,
    busy: bool,
    message: String,
}

enum Action {
    Back,
    Pick,
    Publish,
    None,
}

impl Panel {
    fn current(&self) -> bool {
        self.owner == host::user() && self.chain == host::chain()
    }
    fn changed(&self) -> bool {
        self.photo.is_some() || self.remove || self.fields != self.original
    }

    fn select(&mut self, key: &Key) -> Action {
        if !self.current() {
            return Action::Back;
        }
        let code = key.code.as_str();
        if self.busy || self.token.is_empty() {
            return if self.token.is_empty() && code == "Esc" {
                Action::Back
            } else {
                Action::None
            };
        }
        self.message.clear();
        if let Some((i, draft)) = &mut self.editing {
            match code {
                "Esc" => self.editing = None,
                "Enter" => {
                    self.fields[*i] = std::mem::take(draft);
                    self.editing = None;
                }
                "u" if key.ctrl => draft.clear(),
                _ if !code.chars().any(char::is_control) => {
                    let mut next = draft.clone();
                    if typed(&mut next, key) {
                        let max = [50, 300, 128][*i];
                        let bytes = *i == 2;
                        let len = if bytes {
                            next.len()
                        } else {
                            next.chars().count()
                        };
                        if len <= max {
                            *draft = next
                        } else {
                            self.message = format!(
                                "Limit: {max} {}.",
                                if bytes { "bytes" } else { "characters" }
                            );
                        }
                    }
                }
                _ => {}
            }
        } else if self.confirm {
            match code {
                "n" | "Esc" => self.confirm = false,
                "y" => {
                    self.confirm = false;
                    self.busy = true;
                    self.message = "Publishing…".into();
                    return Action::Publish;
                }
                _ => {}
            }
        } else {
            match code {
                "Esc" => return Action::Back,
                "n" | "b" | "o" => {
                    let i = match code {
                        "n" => 0,
                        "b" => 1,
                        _ => 2,
                    };
                    self.editing = Some((i, self.fields[i].clone()));
                }
                "c" => {
                    self.busy = true;
                    self.message = "Choosing photo…".into();
                    return Action::Pick;
                }
                "r" => {
                    self.photo = None;
                    self.remove = self.has_photo;
                }
                "u" => {
                    self.photo = None;
                    self.remove = false;
                }
                "p" if self.changed() => self.confirm = true,
                "p" => self.message = "No changes to publish.".into(),
                _ => {}
            }
        }
        Action::None
    }

    pub fn draw(
        &self,
        area: Rect,
        lines: &mut Vec<Line<'static>>,
        cursor: &mut Option<(u16, u16)>,
        hits: &mut Vec<(usize, String)>,
    ) {
        if !self.current() {
            lines.push(Line::from("Account changed. Press Esc."));
            return;
        }
        let title = Style::new().fg(Color::Cyan).add_modifier(Modifier::BOLD);
        let warn = Style::new().fg(Color::Yellow);
        let width = (area.width as usize).saturating_sub(1).max(2);
        lines.push(Line::styled(
            format!("Public profile · @{}", self.owner),
            title,
        ));
        let mut message = vec![];
        if !self.message.is_empty() {
            cards::wrap(&mut message, &self.message, width);
            lines.extend(message.into_iter().map(|s| Line::styled(s, warn)));
        }
        if self.busy || self.token.is_empty() {
            return;
        }
        if let Some((i, draft)) = &self.editing {
            lines.push(Line::styled(LABELS[*i], title));
            if *i == 2 {
                lines.push(Line::from("Example: https://node.example"));
            }
            lines.push(Line::from("Enter done   Ctrl+u clear   Esc cancel"));
            let mut rows = vec![];
            cards::wrap(&mut rows, draft, width);
            let available = (area.height as usize).saturating_sub(lines.len()).max(1);
            let skip = rows.len().saturating_sub(available);
            for text in rows.into_iter().skip(skip) {
                let line = Line::from(text);
                *cursor = Some((
                    (line.width() as u16).min(area.width.saturating_sub(1)),
                    lines.len() as u16,
                ));
                lines.push(line);
            }
            return;
        }
        if self.confirm {
            lines.push(Line::styled(
                "Publish these changes for everyone to see?",
                warn,
            ));
            hits.push((lines.len(), "y".into()));
            lines.push(Line::from("y Publish   n Go back"));
        } else {
            hits.push((lines.len(), "p".into()));
            lines.push(Line::styled("p Publish changes    Esc Discard", title));
            hits.push((lines.len(), "c".into()));
            lines.push(Line::from("c Choose photo (JPEG, up to 100 KiB)"));
            hits.push((lines.len(), "r".into()));
            lines.push(Line::from("r Remove photo    u Undo photo change"));
        }
        let photo = match &self.photo {
            Some(image) => format!("Selected JPEG ({} KiB)", image.len().div_ceil(1024)),
            None if self.remove => "Remove".into(),
            None if self.has_photo => "Keep".into(),
            None => "None".into(),
        };
        let mut rows = vec![];
        cards::wrap(&mut rows, &format!("  Photo   {photo}"), width);
        lines.extend(rows.into_iter().map(Line::from));
        if self.photo.is_some() {
            lines.push(Line::styled(
                "The original JPEG, including metadata, will be public.",
                warn,
            ));
        }
        for (i, field) in self.fields.iter().enumerate() {
            let code = ["n", "b", "o"][i];
            if !self.confirm {
                hits.push((lines.len(), code.into()));
            }
            let mut rows = vec![];
            let label = if self.confirm { " " } else { code };
            let value = if field.is_empty() { "—" } else { field };
            cards::wrap(
                &mut rows,
                &format!("{label} {}   {value}", LABELS[i]),
                width,
            );
            let style = if self.fields[i] != self.original[i] {
                title
            } else {
                Style::default()
            };
            lines.extend(rows.into_iter().map(|s| Line::styled(s, style)));
        }
    }
}

// Late replies from a previous account, network or closed editor are inert.
fn update<T>(epoch: u64, f: impl FnOnce(&mut Panel) -> T) -> Option<T> {
    with(|b| {
        b.public
            .as_mut()
            .filter(|p| p.epoch == epoch && p.current())
            .map(f)
    })
}

pub async fn start() {
    let owner = host::user();
    if owner.is_empty() {
        return;
    }
    enter(Mode::PublicProfile);
    let epoch = with(|b| {
        b.card_epoch = b.card_epoch.wrapping_add(1);
        b.report.clear();
        b.message.clear();
        b.public = Some(Panel {
            owner: owner.clone(),
            chain: host::chain(),
            epoch: b.card_epoch,
            message: "Loading…   Esc cancel".into(),
            busy: true,
            ..Default::default()
        });
        b.card_epoch
    });
    redraw();
    let result = plugin()
        .edit_my_profile(psio::to_pssz(&owner))
        .await
        .and_then(|answer| Ok(psio::from_pssz::<Snapshot>(&answer)?));
    update(epoch, |p| {
        p.busy = false;
        match result {
            Ok((name, bio, path, token, provider)) => {
                p.token = token;
                p.fields = [name, bio, provider];
                p.original = p.fields.clone();
                p.has_photo = !path.is_empty();
                p.message.clear();
            }
            Err(e) => p.message = format!("{}   Esc back", e.text()),
        }
    });
}

async fn pick(epoch: u64) -> Result<Option<Vec<u8>>> {
    let Some(account) = update(epoch, |p| p.owner.clone()) else {
        return Ok(None);
    };
    // The app plugin, not the view, may open clpsi's host file chooser.
    let image = api::api::Proxy(Remote::to(host::service()).timeout(0))
        .choose_my_photo(account)
        .await?;
    if image.is_empty() {
        return Ok(None);
    }
    if image.len() > MAX_JPEG
        || !image.starts_with(&[255, 216, 255])
        || !image.ends_with(&[255, 217])
    {
        return Err(pcp::Error::new(PHOTO_HELP));
    }
    Ok(Some(image))
}

pub async fn key(key: &Key) {
    let Some((epoch, action)) = with(|b| {
        let p = b.public.as_mut()?;
        Some((p.epoch, p.select(key)))
    }) else {
        return;
    };
    match action {
        Action::None => {}
        Action::Back => open_my_card(),
        Action::Pick => {
            redraw();
            let picked = pick(epoch).await;
            update(epoch, |p| {
                p.busy = false;
                p.message.clear();
                match picked {
                    Ok(Some(photo)) => {
                        p.photo = Some(photo);
                        p.remove = false;
                    }
                    Ok(None) => {}
                    Err(e) => p.message = e.text().into(),
                }
            });
        }
        Action::Publish => {
            redraw();
            let Some((account, words, name, bio, picture, image, token, change_provider, provider)) =
                update(epoch, |p| {
                    let words = p.fields[..2] != p.original[..2];
                    let change_provider = p.fields[2] != p.original[2];
                    let (picture, image) = match &p.photo {
                        Some(bytes) => (1, bytes.clone()),
                        None => (if p.remove { 2 } else { 0 }, Vec::new()),
                    };
                    (
                        p.owner.clone(),
                        words,
                        if words {
                            p.fields[0].clone()
                        } else {
                            String::new()
                        },
                        if words {
                            p.fields[1].clone()
                        } else {
                            String::new()
                        },
                        picture,
                        image,
                        p.token.clone(),
                        change_provider,
                        if change_provider {
                            p.fields[2].clone()
                        } else {
                            String::new()
                        },
                    )
                })
            else {
                return;
            };
            let result = api::api::Proxy(Remote::to(host::service()).timeout(0))
                .save_my_profile(
                    account,
                    words,
                    name,
                    bio,
                    picture,
                    image,
                    token,
                    change_provider,
                    provider,
                )
                .await;
            match result {
                Ok(_) if update(epoch, |_| ()).is_some() => {
                    open_my_card();
                    say(Ok("Public profile published.".into()));
                }
                Err(e) => {
                    update(epoch, |p| {
                        p.busy = false;
                        p.message = e.text().into()
                    });
                }
                _ => {}
            }
        }
    }
}
