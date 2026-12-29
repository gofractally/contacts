//! The contacts view without a client: its screen is delivered a size and
//! keys by hand, and the frames it sends are read back as text. ITS APP'S
//! PLUGIN IS PLAYED HERE: the view's live queries are answered by the
//! plugin's own schema over the rows a test names (the bytes the view
//! reads are the bytes the plugin writes), again whenever those rows
//! change; what the view asks the plugin to DO is written down and answered
//! by hand.

use contacts_cli_view::__dispatcher as view;
use contacts_cli_view::{queries, NOT_FOLLOWED, PAGE};
use contacts_client_api::cards::{self, DeviceCard, PrivateReply, PrivateRequest};
use contacts_client_api::{self as api, api::args, contact_settings as cs, what};
use contacts_client_plugin as plugin;
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK};
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::testing as client;
use psibase_client_plugin::term::{Frame, Key};

const PLUGIN: &str = "contacts";

fn text(frame: &Frame) -> String {
    let mut rows = vec![vec![' '; frame.cols as usize]; frame.rows as usize];
    for run in &frame.runs {
        for (i, ch) in run.text.chars().enumerate() {
            if let Some(cell) = rows[run.y as usize].get_mut(run.x as usize + i) {
                *cell = ch;
            }
        }
    }
    rows.into_iter()
        .map(|r| r.into_iter().collect::<String>().trim_end().to_string())
        .collect::<Vec<_>>()
        .join("\n")
}

/// A contact the played plugin holds, and the name its account shows.
#[derive(Clone, Default)]
struct Person {
    account: String,
    nickname: String,
    note: String,
    display_name: String,
}

/// A live query the view has open.
struct Watched {
    request: u64,
    query: Vec<u8>,
    /// The item it was answered with last.
    last: Vec<u8>,
}

/// The plugin, played: what it holds and what the view asked of it.
#[derive(Default)]
struct Played {
    user: Option<String>,
    contacts: Vec<Person>,
    waiting: Vec<api::live::Asking>,
    granted: Vec<api::live::Granted>,
    providers: Vec<String>,
    pinned: Option<bool>,
    profiles_on: bool,
    profiles_refused: bool,
    /// What is shown of Profiles is not kept current.
    not_followed: bool,
    /// What `add` and `edit` answer.
    outcome: api::Outcome,
    /// What `show_profiles` fails with, if it does.
    profiles_say: Option<String>,
    /// The plugin does what it is asked, and its queries are not answered
    /// again until `pushed`.
    silent: bool,
    /// The file the client gives for any path.
    file: Vec<u8>,
    // Device fixtures. No real OS or file dialogs are touched.
    local: PrivateReply,
    native: bool,
    found: Vec<DeviceCard>,
    cards: Vec<PrivateRequest>,
    blocked: std::collections::BTreeMap<String, PrivateReply>,
    /// (method, its arguments in words) for everything the view had the plugin do.
    asked: Vec<(String, String)>,
    /// The live queries that are open, and how many were opened ever.
    open: Vec<Watched>,
    opened: usize,
    hint: String,
    quit: bool,
    screen: String,
}

impl Played {
    fn user(&self) -> String {
        self.user.clone().unwrap_or_else(|| "alice".to_string())
    }

    fn panel_values(&self) -> cs::Snapshot {
        let mut pin = cs::Value::number(2, self.pinned.unwrap_or(false).into());
        pin.inherited = self.pinned.is_none();
        cs::Snapshot {
            revision: if pin.inherited { 0 } else { 1 },
            values: vec![
                cs::Value::text(1, "Club member"),
                pin,
                cs::Value::text(3, ""),
            ],
        }
    }

    /// What the plugin answers a prepared query with, now.
    fn answer(&self, query: &[u8]) -> Vec<u8> {
        if query == b"CI01" {
            return psio::to_pssz(&Live {
                block: 0, pending: false, followed: true,
                answer: psio::to_pssz(&self.providers),
            });
        }
        if query.starts_with(cs::PANEL) {
            return psio::to_pssz(&Live {
                block: 0,
                pending: false,
                followed: true,
                answer: psio::to_pssz(&self.panel_values()),
            });
        }
        if let Some(bytes) = query.strip_prefix(cards::BLOCKED) {
            let name = std::str::from_utf8(bytes).unwrap();
            let answer = if name.is_empty() {
                psio::to_pssz(&self.blocked.keys().cloned().collect::<Vec<_>>())
            } else {
                psio::to_pssz(&self.blocked.get(name).cloned().unwrap_or_default())
            };
            return psio::to_pssz(&Live {
                block: 0,
                pending: false,
                followed: true,
                answer,
            });
        }
        if query.starts_with(cards::LIVE) {
            return psio::to_pssz(&Live {
                block: 0,
                pending: false,
                followed: true,
                answer: psio::to_pssz(&self.local),
            });
        }
        let mut held = plugin::Held::default();
        for person in &self.contacts {
            held.put(plugin::Kept {
                account: person.account.clone(),
                nickname: person.nickname.clone(),
                note: person.note.clone(),
                added_at: 1_780_000_000,
            });
        }
        for ask in &self.waiting {
            held.asked.insert(
                ask.id.clone(),
                plugin::Asked {
                    id: ask.id.clone(),
                    app: ask.app.clone(),
                    origin: ask.origin.clone(),
                    what: ask.what.clone(),
                    text: ask.text.clone(),
                    asked_at: ask.asked_at,
                },
            );
        }
        for granted in &self.granted {
            held.permissions.insert(
                granted.app.clone(),
                plugin::Permission {
                    app: granted.app.clone(),
                    what: granted.what.clone(),
                    since: granted.since,
                },
            );
        }
        held.profiles_on = self.profiles_on;
        let names: Vec<(&str, &str)> = self
            .contacts
            .iter()
            .filter(|p| !p.display_name.is_empty())
            .map(|p| (p.account.as_str(), p.display_name.as_str()))
            .collect();
        plugin::hold(held, &names, self.profiles_refused);
        let root = plugin::query::Root::new(self.user());
        psio::to_pssz(&Live {
            block: 0,
            pending: false,
            followed: !self.not_followed,
            answer: psio::graphql::service::answer(&root, query, &psio::graphql::Limits::default()),
        })
    }

    /// THE PLUGIN ANSWERS ITS OPEN QUERIES AGAIN: each whose answer is
    /// another than the one it gave last.
    fn pushed(&mut self) {
        for at in 0..self.open.len() {
            let item = self.answer(&self.open[at].query);
            if item != self.open[at].last {
                client::reply(view, self.open[at].request, NEXT, item.clone());
                self.open[at].last = item;
            }
        }
        self.serve();
    }

    /// Answers what the view sent until it sends nothing more.
    fn serve(&mut self) {
        for _ in 0..200 {
            let sent = client::sent();
            if sent.is_empty() {
                return;
            }
            for envelope in sent {
                assert!(envelope.to == HOST || envelope.to == PLUGIN, "a view sends to its own app's plugin and to the screen, nothing else: {envelope:?}");
                if envelope.to == HOST {
                    match envelope.method.as_str() {
                        "frame" => {
                            self.screen =
                                text(&psio::from_pssz::<(Frame,)>(&envelope.body).unwrap().0)
                        }
                        "hint" => {
                            self.hint = psio::from_pssz::<(String,)>(&envelope.body).unwrap().0
                        }
                        "quit" => self.quit = true,
                        "file" => {
                            client::reply(view, envelope.request, OK, psio::to_pssz(&self.file))
                        }
                        // (The view let go of a live query.)
                        CANCEL => {
                            let gone: u64 = psio::from_pssz(&envelope.body).unwrap();
                            self.open.retain(|w| w.request != gone);
                        }
                        other => panic!("the view asked the client for {other}"),
                    }
                    continue;
                }
                if envelope.method == "live" {
                    let (query,): (Vec<u8>,) = psio::from_pssz(&envelope.body).unwrap();
                    let item = self.answer(&query);
                    self.opened += 1;
                    client::reply(view, envelope.request, NEXT, item.clone());
                    self.open.push(Watched {
                        request: envelope.request,
                        query,
                        last: item,
                    });
                    continue;
                }
                self.answer_intent(&envelope);
                if !self.silent {
                    for at in 0..self.open.len() {
                        let item = self.answer(&self.open[at].query);
                        if item != self.open[at].last {
                            client::reply(view, self.open[at].request, NEXT, item.clone());
                            self.open[at].last = item;
                        }
                    }
                }
            }
        }
        panic!("the view never came to rest");
    }

    /// What the view asks the plugin to do, including panel discovery and consent.
    fn answer_intent(&mut self, envelope: &Envelope) {
        let mut said = |method: &str, words: String| self.asked.push((method.to_string(), words));
        let (method, body) = match envelope.method.as_str() {
            "choose_my_photo" => {
                let a: args::choose_my_photo = psio::from_pssz(&envelope.body).unwrap();
                assert_eq!(a.account, "alice");
                (OK, psio::to_pssz(&self.file))
            }
            "edit_my_profile" => {
                let a: args::edit_my_profile = psio::from_pssz(&envelope.body).unwrap();
                assert_eq!(psio::from_pssz::<String>(&a.request).unwrap(), "alice");
                let data = psio::to_pssz(&("", "", "/avatar/alice", "edit-token", ""));
                (OK, psio::to_pssz(&data))
            }
            "save_my_profile" => {
                let a: args::save_my_profile = psio::from_pssz(&envelope.body).unwrap();
                assert_eq!(a.account, "alice");
                assert_eq!(a.token, "edit-token");
                if a.picture == 1 {
                    assert_eq!(a.image, self.file);
                } else {
                    assert!(a.image.is_empty());
                }
                said("save_my_profile", format!("{}|{}|{}|{}|{}|{}", a.change_words,
                    a.display_name, a.bio, a.picture, a.change_provider, a.provider));
                (OK, psio::to_pssz(&String::from("tx-id")))
            }
            "app_panel" => {
                let a: args::app_panel = psio::from_pssz(&envelope.body).unwrap();
                assert_eq!(a.request[0], 4);
                let app:String = psio::from_pssz(&a.request[1..]).unwrap();
                assert!(self.providers.contains(&app));
                (OK,psio::to_pssz(&psio::to_pssz(&(app,false))))
            }
            "app_providers" => (OK, psio::to_pssz(&self.providers)),
            "annotation_access" => {
                let a: args::annotation_access = psio::from_pssz(&envelope.body).unwrap();
                let id = format!("{}/annotate", a.app);
                said("annotation_access", a.app);
                let allowed = self
                    .granted
                    .iter()
                    .any(|g| g.app == id && g.what == what::ANNOTATE);
                (OK, psio::to_pssz(&allowed))
            }
            "set_annotation_access" => {
                let a: args::set_annotation_access = psio::from_pssz(&envelope.body).unwrap();
                let id = format!("{}/annotate", a.app);
                said("set_annotation_access", format!("{}|{}", a.app, a.allow));
                self.granted.retain(|g| g.app != id);
                if a.allow {
                    self.granted.push(api::live::Granted {
                        app: id,
                        what: what::ANNOTATE.into(),
                        since: 1_780_000_000,
                    });
                }
                (OK, psio::to_pssz(&a.allow))
            }
            "app_schema" => {
                let a: args::app_schema = psio::from_pssz(&envelope.body).unwrap();
                assert!(self
                    .granted
                    .iter()
                    .any(|g| g.app == format!("{}/annotate", a.app)));
                said("app_schema", a.app);
                let field = |id, kind, label: &str| cs::Field {
                    id,
                    kind,
                    label: label.into(),
                    ..Default::default()
                };
                (
                    OK,
                    psio::to_pssz(&cs::Schema {
                        version: cs::VERSION,
                        fields: vec![
                            field(1, cs::STATUS, "Standing"),
                            field(2, cs::TOGGLE, "Pin locally"),
                            cs::Field {
                                max: 32,
                                ..field(3, cs::TEXT, "Alias")
                            },
                        ],
                    }),
                )
            }
            "set_app_setting" => {
                let a: args::set_app_setting = psio::from_pssz(&envelope.body).unwrap();
                assert_eq!(a.edit.value.id, 2);
                said("set_app_setting", format!("{}|{}", a.app, a.edit.account));
                self.pinned = (!a.edit.value.inherited).then_some(a.edit.value.number == 1);
                (OK, psio::to_pssz(&self.panel_values()))
            }
            "private_cards" => {
                let a: args::private_cards = psio::from_pssz(&envelope.body).unwrap();
                let req: PrivateRequest = psio::from_pssz(&a.request).unwrap();
                let mut reply = PrivateReply::default();
                match req.op {
                    cards::BLOCK | cards::UNBLOCK => {
                        let prior = self.blocked.remove(&req.account).unwrap_or_default();
                        assert_eq!(prior.revision, req.revision);
                        if req.op == cards::BLOCK {
                            reply.available = true;
                            reply.revision = prior.revision + 1;
                            reply.text = req.text.clone();
                            self.blocked.insert(req.account.clone(), reply.clone());
                        }
                    }
                    cards::AVAILABLE => reply.available = self.native,
                    cards::SAVE | cards::CLEAR => {
                        assert_eq!(self.local.revision, req.revision);
                        self.local.revision += 1;
                        self.local.cards = if req.op == cards::SAVE {
                            vec![req.card.clone()]
                        } else {
                            vec![]
                        };
                        reply = self.local.clone();
                    }
                    cards::SAVE_FILE => {
                        assert_eq!(self.local.revision, req.revision);
                        reply.text = "vCard saved.".into();
                    }
                    cards::IMPORT | cards::MY_CARD | cards::SEARCH | cards::REFRESH => {
                        assert!(self.native || req.op == cards::IMPORT);
                        reply.cards = self.found.clone();
                    }
                    cards::APPROVE => {
                        assert_eq!(self.local.revision, req.revision);
                        assert!(self.waiting.iter().any(|a| a.id == req.text));
                        self.waiting.retain(|a| a.id != req.text);
                    }
                    other => panic!("Unexpected card operation {other}"),
                }
                self.cards.push(req);
                (OK, psio::to_pssz(&psio::to_pssz(&reply)))
            }
            "add" | "edit" => {
                let a: args::add = psio::from_pssz(&envelope.body).unwrap();
                said(
                    &envelope.method,
                    format!("{}|{}|{}", a.account, a.nickname, a.note),
                );
                if self.outcome.done() {
                    self.contacts.retain(|c| c.account != a.account);
                    self.contacts.push(Person {
                        account: a.account,
                        nickname: a.nickname,
                        note: a.note,
                        display_name: String::new(),
                    });
                }
                (OK, psio::to_pssz(&self.outcome))
            }
            "remove" => {
                let a: args::remove = psio::from_pssz(&envelope.body).unwrap();
                self.contacts.retain(|c| c.account != a.account);
                said("remove", a.account);
                (OK, psio::to_pssz(&api::Outcome::default()))
            }
            "export_list" => (
                OK,
                psio::to_pssz(&"{\n  \"format\": \"psibase-contacts\"\n}\n".to_string()),
            ),
            "import_list" => {
                let a: args::import_list = psio::from_pssz(&envelope.body).unwrap();
                said("import_list", format!("{}|{}", a.text, a.replace));
                let skipped = vec![api::Skipped {
                    account: "nobody".to_string(),
                    problem: api::problem::NO_SUCH_ACCOUNT.to_string(),
                    text: "There is no account named nobody on this network.".to_string(),
                }];
                (
                    OK,
                    psio::to_pssz(&api::Imported {
                        added: 2,
                        kept: 1,
                        skipped,
                        ..Default::default()
                    }),
                )
            }
            "show_profiles" => {
                let a: args::show_profiles = psio::from_pssz(&envelope.body).unwrap();
                said("show_profiles", a.on.to_string());
                match &self.profiles_say {
                    Some(failure) => (ERROR, psio::to_pssz(failure)),
                    None => {
                        self.profiles_on = a.on;
                        (OK, Vec::new())
                    }
                }
            }
            "choose" => {
                let a: args::choose = psio::from_pssz(&envelope.body).unwrap();
                self.waiting.retain(|w| w.id != a.id);
                said("choose", format!("{}|{}", a.id, a.account));
                (OK, Vec::new())
            }
            "answer_request" => {
                let a: args::answer_request = psio::from_pssz(&envelope.body).unwrap();
                self.waiting.retain(|w| w.id != a.id);
                said("answer_request", format!("{}|{}", a.id, a.allow));
                (OK, Vec::new())
            }
            "answer_suggestion" => {
                let a: args::answer_suggestion = psio::from_pssz(&envelope.body).unwrap();
                self.waiting.retain(|w| w.id != a.id);
                said(
                    "answer_suggestion",
                    format!("{}|{}|{}", a.id, a.add, a.nickname),
                );
                (OK, psio::to_pssz(&api::Outcome::default()))
            }
            "revoke" => {
                let a: args::revoke = psio::from_pssz(&envelope.body).unwrap();
                self.granted.retain(|g| g.app != a.app);
                said("revoke", a.app);
                (OK, Vec::new())
            }
            other => panic!("the view asked its plugin for {other}"),
        };
        client::reply(view, envelope.request, method, body);
    }

    /// Opens the view at 120x30. (Once in a test: the view's own state is
    /// its thread's.)
    fn open(mut self) -> Played {
        client::reset();
        client::login(view, &self.user(), PLUGIN, "c0ffee");
        client::request(view, HOST, 0, "resize", psio::to_pssz(&(120u16, 30u16)));
        self.serve();
        self
    }

    fn key(&mut self, code: &str) -> &str {
        let key = Key {
            code: code.to_string(),
            ctrl: false,
            alt: false,
        };
        client::request(view, HOST, 0, "key", psio::to_pssz(&(key,)));
        self.serve();
        &self.screen
    }

    fn keys(&mut self, text: &str) -> &str {
        for ch in text.chars() {
            self.key(&ch.to_string());
        }
        &self.screen
    }

    fn asked(&mut self) -> Vec<(String, String)> {
        std::mem::take(&mut self.asked)
    }

    /// The window of the list the view watches now: the one query that is
    /// open besides the two it keeps.
    fn window(&self) -> Vec<u8> {
        let kept = [
            queries::requests::Variables {}.request().unwrap(),
            queries::permissions::Variables {}.request().unwrap(),
        ];
        let mut lists = self.open.iter().filter(|w| !kept.contains(&w.query));
        let list = lists.next().expect("the list is watched").query.clone();
        assert!(lists.next().is_none(), "one window is watched at a time");
        list
    }
}

/// The request of a window of the list, as the view prepares it.
fn window(skip: u32, prefix: Option<&str>) -> Vec<u8> {
    queries::list::Variables {
        skip,
        first: PAGE,
        prefix: prefix.map(str::to_string),
    }
    .request()
    .unwrap()
}

fn contact(account: &str, nickname: &str, note: &str) -> Person {
    Person {
        account: account.to_string(),
        nickname: nickname.to_string(),
        note: note.to_string(),
        display_name: String::new(),
    }
}

fn people() -> Vec<Person> {
    let mut bob = contact("bob", "Buddy", "owes me lunch");
    bob.display_name = "Robert Paulson".to_string();
    vec![bob, contact("carol", "", ""), contact("dave", "Zed", "")]
}

/// The list on the screen has a row of this account.
fn listed(screen: &str, account: &str) -> bool {
    screen.lines().any(|line| {
        line.trim_start_matches(['▸', ' '])
            .split_whitespace()
            .nth(1)
            == Some(account)
            && line.starts_with(['▸', ' '])
            && !line.contains(" is ")
    })
}

fn said(method: &str, words: &str) -> (String, String) {
    (method.to_string(), words.to_string())
}

#[test]
fn an_empty_list_says_how_to_begin_and_that_the_old_list_is_not_carried_over() {
    let played = Played::default().open();
    let screen = &played.screen;
    assert!(
        screen.contains("Your contacts   0 contacts · kept on this device only"),
        "{screen}"
    );
    assert!(screen.contains("No contacts yet."), "{screen}");
    assert!(
        screen.contains("a adds one: an account, and the name you call it by."),
        "{screen}"
    );
    assert!(
        screen.contains("i brings in a list you saved on another device"),
        "{screen}"
    );
    assert!(
        screen.contains("Contacts you kept with the old Profiles page are not carried over"),
        "{screen}"
    );
    assert!(
        played.hint.contains("m My card")
            && played.hint.contains("s app settings")
            && played.hint.contains("a add"),
        "{}",
        played.hint
    );
}

#[test]
fn the_list_shows_name_account_what_it_says_of_itself_and_the_note() {
    let played = Played {
        contacts: people(),
        profiles_on: true,
        ..Default::default()
    }
    .open();
    let screen = &played.screen;
    assert!(screen.contains("3 contacts"), "{screen}");
    assert!(
        screen.contains("My card") && screen.contains("App settings"),
        "{screen}"
    );
    let lines: Vec<&str> = screen.lines().collect();
    assert_eq!(
        lines[3].split_whitespace().collect::<Vec<_>>().join(" "),
        "▸ Buddy bob Robert Paulson owes me lunch"
    );
    assert_eq!(
        lines[4].split_whitespace().collect::<Vec<_>>().join(" "),
        "carol carol",
        "no nickname: the account is the name shown"
    );
    assert_eq!(
        lines[5].split_whitespace().collect::<Vec<_>>().join(" "),
        "Zed dave"
    );
    assert!(
        screen.contains("What accounts say of themselves comes from Profiles.  p hides it"),
        "{screen}"
    );
    assert!(!screen.contains(NOT_FOLLOWED), "{screen}");
}

#[test]
fn what_accounts_say_of_themselves_is_not_shown_where_the_person_turned_that_off() {
    let played = Played {
        contacts: people(),
        ..Default::default()
    }
    .open();
    let screen = &played.screen;
    assert!(
        screen
            .contains("What accounts say of themselves (from Profiles) is not shown.  p shows it")
            && !screen.contains("Robert Paulson"),
        "{screen}"
    );
}

#[test]
fn adding_changing_and_removing_are_the_plugins_and_its_words_are_shown() {
    let mut played = Played {
        contacts: people(),
        ..Default::default()
    }
    .open();
    played.key("a");
    assert!(played.screen.contains("Add a contact"), "{}", played.screen);
    played.keys("erin");
    played.key("Tab");
    played.keys("Rin");
    played.key("Tab");
    played.keys("a note");
    // The plugin says what is wrong: the form stays, with its sentence.
    played.outcome = api::Outcome {
        problem: api::problem::NO_SUCH_ACCOUNT.to_string(),
        text: "There is no account named erin on this network.".to_string(),
    };
    let screen = played.key("Enter").to_string();
    assert!(
        screen.contains("There is no account named erin on this network.")
            && screen.contains("Add a contact"),
        "{screen}"
    );
    assert_eq!(played.asked(), [said("add", "erin|Rin|a note")]);
    played.outcome = api::Outcome::default();
    let screen = played.key("Enter").to_string();
    assert!(
        screen.contains("erin is in your contacts.")
            && !screen.contains("Add a contact")
            && screen.contains("4 contacts")
            && screen.contains("Rin"),
        "{screen}"
    );
    assert_eq!(played.asked(), [said("add", "erin|Rin|a note")]);

    // Changing: the account is not typed over; the nickname is.
    played.key("Down");
    played.key("e");
    assert!(
        played.screen.contains("Change a contact"),
        "{}",
        played.screen
    );
    played.keys("Caz");
    played.key("Enter");
    assert_eq!(played.asked(), [said("edit", "carol|Caz|")]);

    // Removing asks first.
    let screen = played.key("d").to_string();
    assert!(
        screen.contains("Remove carol (Caz) from your contacts?"),
        "{screen}"
    );
    played.key("n");
    assert!(played.asked().is_empty());
    played.key("d");
    let screen = played.key("y").to_string();
    assert_eq!(played.asked(), [said("remove", "carol")]);
    assert!(
        screen.contains("carol is removed from your contacts.")
            && screen.contains("3 contacts")
            && !screen.contains("Caz"),
        "{screen}"
    );
}

#[test]
fn finding_watches_the_window_of_what_begins_with_what_was_typed() {
    let mut played = Played {
        contacts: people(),
        ..Default::default()
    }
    .open();
    assert_eq!((played.window(), played.opened), (window(0, None), 3));
    played.key("/");
    let screen = played.keys("ze").to_string();
    // One window is watched at a time: the one before is let go of.
    assert_eq!(
        (played.window(), played.opened, played.open.len()),
        (window(0, Some("ze")), 6, 3)
    );
    assert!(played.asked().is_empty(), "finding is not something done");
    assert!(
        screen.contains("Nicknames beginning with: ze")
            && screen.contains("Zed")
            && !screen.contains("Buddy"),
        "{screen}"
    );
    let screen = played.key("x").to_string();
    assert!(
        screen.contains("No contact's nickname begins with “zex”."),
        "{screen}"
    );
    // Esc shows everybody again.
    let screen = played.key("Esc").to_string();
    assert!(
        screen.contains("Buddy") && !screen.contains("beginning with"),
        "{screen}"
    );
    assert_eq!(played.window(), window(0, None));
    assert!(!played.quit);
}

#[test]
fn the_list_is_shown_as_a_text_and_a_saved_one_is_brought_in_from_a_file() {
    let mut played = Played {
        contacts: people(),
        file: b"erin, Rin\n".to_vec(),
        ..Default::default()
    }
    .open();
    let screen = played.key("x").to_string();
    assert!(
        screen.contains("Your contacts as a text")
            && screen.contains("\"format\": \"psibase-contacts\""),
        "{screen}"
    );
    assert!(
        screen.contains("On another device: Contacts, i."),
        "{screen}"
    );
    played.key("Esc");
    assert!(!played.quit);

    played.key("i");
    played.keys("~/people.txt");
    let screen = played.key("Tab").to_string();
    assert!(
        screen.contains("Contacts you already have: changed to what the file says"),
        "{screen}"
    );
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), [said("import_list", "erin, Rin\n|true")]);
    assert!(
        screen.contains("2 added, 1 you already had, 1 left out"),
        "{screen}"
    );
    assert!(
        screen.contains("nobody: There is no account named nobody on this network."),
        "{screen}"
    );
}

#[test]
fn names_from_profiles_are_turned_on_here_and_a_refusal_is_said_in_plain_words() {
    let mut played = Played {
        contacts: people(),
        ..Default::default()
    }
    .open();
    played.profiles_say = Some("needs-user: profiles contacts-1: whether contacts may read profiles is yours to decide, in profiles".to_string());
    let screen = played.key("p").to_string();
    assert_eq!(played.asked(), [said("show_profiles", "true")]);
    assert!(screen.contains("Profiles has to let Contacts read names first: open Profiles and allow it there, then press p here."), "{screen}");
    assert!(
        screen.contains("is not shown.  p shows it"),
        "nothing changed: {screen}"
    );
    played.profiles_say = None;
    let screen = played.key("p").to_string();
    assert_eq!(
        played.asked(),
        [said("show_profiles", "true")],
        "asked again: the user allowed it in Profiles meanwhile"
    );
    assert!(
        screen.contains("What accounts say of themselves comes from Profiles.  p hides it")
            && screen.contains("Robert Paulson"),
        "{screen}"
    );
    // Shown, and Profiles does not let Contacts read: said under the list.
    played.profiles_refused = true;
    played.pushed();
    assert!(
        played.screen.contains(
            "Profiles does not let Contacts read names: allow it in Profiles, then press p."
        ),
        "{}",
        played.screen
    );
    played.profiles_refused = false;
    played.pushed();
    let screen = played.key("p").to_string();
    assert_eq!(played.asked(), [said("show_profiles", "false")]);
    assert!(screen.contains("is not shown.  p shows it"), "{screen}");
}

#[test]
fn another_app_asking_for_a_contact_is_shown_by_this_view_and_the_user_chooses() {
    let asking = api::live::Asking {
        id: "shop-pick-1".to_string(),
        app: "shop".to_string(),
        origin: "shop".to_string(),
        what: what::PICK.to_string(),
        ..Default::default()
    };
    let mut played = Played {
        contacts: people(),
        waiting: vec![asking.clone()],
        ..Default::default()
    }
    .open();
    assert!(
        played
            .screen
            .contains("shop asks you to choose a contact   (r: choose)"),
        "{}",
        played.screen
    );
    // The client brings the view to the front for the request.
    client::request(
        view,
        HOST,
        0,
        "present",
        psio::to_pssz(&("pick".to_string(), "shop-pick-1".to_string())),
    );
    played.serve();
    let screen = played.screen.clone();
    assert!(
        screen.contains("shop asks you to choose a contact"),
        "{screen}"
    );
    assert!(screen.contains("shop gets the account of the one you choose, and nothing else: not your list, no nickname, no note."), "{screen}");
    assert!(
        screen.contains("Buddy") && screen.contains("Zed"),
        "{screen}"
    );
    assert_eq!(played.hint, "↑↓ a contact   Enter choose   n nobody");
    // Keys that change the list do nothing here.
    played.key("d");
    played.key("a");
    assert!(played.asked().is_empty());
    played.key("Down");
    let screen = played.key("Enter").to_string();
    assert_eq!(played.asked(), [said("choose", "shop-pick-1|carol")]);
    assert!(
        screen.contains("shop gets carol.") && screen.contains("Your contacts"),
        "{screen}"
    );

    // Nobody.
    played.waiting = vec![asking];
    played.pushed();
    assert!(
        played
            .screen
            .contains("shop asks you to choose a contact   (r: choose)"),
        "{}",
        played.screen
    );
    played.key("r");
    let screen = played.key("n").to_string();
    assert_eq!(played.asked(), [said("choose", "shop-pick-1|")]);
    assert!(screen.contains("shop gets no contact."), "{screen}");
}

#[test]
fn an_app_asking_to_look_up_names_is_explained_and_allowed_or_declined_and_taken_back() {
    let asking = api::live::Asking {
        id: "shop-resolve-1".to_string(),
        app: "shop".to_string(),
        origin: "shop".to_string(),
        what: what::RESOLVE.to_string(),
        text: "buddy".to_string(),
        asked_at: 0,
    };
    let mut played = Played {
        contacts: people(),
        waiting: vec![asking],
        ..Default::default()
    }
    .open();
    client::request(
        view,
        HOST,
        0,
        "present",
        psio::to_pssz(&("resolve".to_string(), "shop-resolve-1".to_string())),
    );
    played.serve();
    let screen = played.screen.clone();
    assert!(
        screen.contains("shop asks to look up names in your contacts"),
        "{screen}"
    );
    assert!(
        screen.contains("It asked while you were in the app shop (about “buddy”)."),
        "{screen}"
    );
    assert!(
        screen.contains("It never gets your list, and never a note;"),
        "{screen}"
    );
    assert!(
        !screen.contains("owes me lunch"),
        "the list is not on this screen: {screen}"
    );
    played.granted = vec![api::live::Granted {
        app: "shop".to_string(),
        what: what::RESOLVE.to_string(),
        since: 1_780_000_000,
    }];
    let screen = played.key("a").to_string();
    assert_eq!(
        played.asked(),
        [said("answer_request", "shop-resolve-1|true")]
    );
    assert!(
        screen.contains("shop may look up names in your contacts."),
        "{screen}"
    );
    // Taken back, among the apps.
    let screen = played.key("g").to_string();
    assert!(
        screen.contains("App permissions") && screen.contains("▸ shop           since 2026-05-28"),
        "{screen}"
    );
    let screen = played.key("x").to_string();
    assert_eq!(played.asked(), [said("revoke", "shop")]);
    assert!(
        screen.contains("shop may no longer look up names")
            && screen.contains("None. An app that wants to is asked about, once."),
        "{screen}"
    );
}

#[test]
fn an_app_suggesting_a_contact_is_shown_by_this_view_and_the_user_adds_it_or_not() {
    let asking = api::live::Asking {
        id: "invite-add-1".to_string(),
        app: "invite".to_string(),
        origin: "invite".to_string(),
        what: what::ADD.to_string(),
        text: "carol\nMom\n/".to_string(),
        asked_at: 0,
    };
    let mut played = Played {
        contacts: people(),
        waiting: vec![asking.clone()],
        ..Default::default()
    }
    .open();
    assert!(
        played
            .screen
            .contains("invite suggests carol as a contact   (r: decide)"),
        "{}",
        played.screen
    );
    client::request(
        view,
        HOST,
        0,
        "present",
        psio::to_pssz(&("add".to_string(), "invite-add-1".to_string())),
    );
    played.serve();
    let screen = played.screen.clone();
    assert!(screen.contains("Add carol to your contacts?"), "{screen}");
    assert!(
        screen.contains("The app invite suggests it, called “Mom”."),
        "{screen}"
    );
    assert!(
        screen.contains("invite is told only whether carol is one of them now."),
        "{screen}"
    );
    let screen = played.key("a").to_string();
    assert_eq!(
        played.asked(),
        [said("answer_suggestion", "invite-add-1|true|Mom")]
    );
    assert!(
        screen.contains("carol is one of your contacts."),
        "{screen}"
    );
}

#[test]
fn an_app_suggesting_a_contact_is_told_no_when_the_user_says_not_now() {
    let asking = api::live::Asking {
        id: "invite-add-1".to_string(),
        app: "invite".to_string(),
        origin: "invite".to_string(),
        what: what::ADD.to_string(),
        text: "carol\nMom\n/".to_string(),
        asked_at: 0,
    };
    // (Another request waits before it: the one the client presents is
    // the one decided, found by its id.)
    let earlier = api::live::Asking {
        id: "invite-add-0".to_string(),
        text: "erin\nSis\n/".to_string(),
        ..asking.clone()
    };
    let mut played = Played {
        contacts: people(),
        waiting: vec![earlier, asking],
        ..Default::default()
    }
    .open();
    client::request(
        view,
        HOST,
        0,
        "present",
        psio::to_pssz(&("add".to_string(), "invite-add-1".to_string())),
    );
    played.serve();
    let screen = played.key("d").to_string();
    assert_eq!(
        played.asked(),
        [said("answer_suggestion", "invite-add-1|false|Mom")]
    );
    assert!(screen.contains("carol was not added."), "{screen}");
}

#[test]
fn what_the_plugin_says_by_itself_is_drawn_and_the_view_asks_for_nothing() {
    let mut played = Played {
        contacts: people(),
        profiles_on: true,
        ..Default::default()
    }
    .open();
    // Three queries, opened once: the list's window, the requests, the apps.
    assert_eq!((played.opened, played.open.len()), (3, 3));
    played.contacts.push(contact("erin", "", ""));
    played.pushed();
    assert!(
        played.screen.contains("4 contacts") && played.screen.contains("erin"),
        "{}",
        played.screen
    );
    // The name an account shows changed, in Profiles.
    played.contacts[0].display_name = "Bob the Builder".to_string();
    played.pushed();
    assert!(
        played.screen.contains("Bob the Builder") && !played.screen.contains("Robert Paulson"),
        "{}",
        played.screen
    );
    // Another app asks, and an app is allowed elsewhere.
    played.waiting = vec![api::live::Asking {
        id: "shop-resolve-1".to_string(),
        app: "shop".to_string(),
        origin: "shop".to_string(),
        what: what::RESOLVE.to_string(),
        ..Default::default()
    }];
    played.pushed();
    assert!(
        played
            .screen
            .contains("shop asks to look up names in your contacts   (r: decide)"),
        "{}",
        played.screen
    );
    // The plugin's event for the dock is nothing to this view.
    client::request(view, PLUGIN, 0, "contacts_changed", psio::to_pssz(&()));
    played.serve();
    assert_eq!((played.opened, played.open.len()), (3, 3));
    assert!(played.asked().is_empty());

    // WHAT IS SHOWN OF PROFILES IS NOT KEPT CURRENT: said, for as long as it is so.
    played.not_followed = true;
    played.pushed();
    assert!(played.screen.contains(NOT_FOLLOWED), "{}", played.screen);
    played.not_followed = false;
    played.pushed();
    assert!(!played.screen.contains(NOT_FOLLOWED), "{}", played.screen);
    played.key("Esc");
    assert!(played.quit);
}

#[test]
fn what_was_done_changes_the_screen_only_when_the_query_says_so() {
    let mut played = Played {
        contacts: people(),
        granted: vec![api::live::Granted {
            app: "shop".to_string(),
            what: what::RESOLVE.to_string(),
            since: 1_780_000_000,
        }],
        silent: true,
        ..Default::default()
    }
    .open();
    // Removed, the plugin said: the list is the query's, which has not said so.
    played.key("Down");
    played.key("d");
    let screen = played.key("y").to_string();
    assert_eq!(played.asked(), [said("remove", "carol")]);
    assert!(
        screen.contains("carol is removed from your contacts.")
            && screen.contains("3 contacts")
            && listed(&screen, "carol"),
        "{screen}"
    );
    played.pushed();
    assert!(
        played.screen.contains("2 contacts") && !listed(&played.screen, "carol"),
        "{}",
        played.screen
    );
    // Added.
    played.key("a");
    played.keys("erin");
    let screen = played.key("Enter").to_string();
    assert!(
        screen.contains("erin is in your contacts.") && screen.contains("2 contacts"),
        "{screen}"
    );
    played.pushed();
    assert!(played.screen.contains("3 contacts"), "{}", played.screen);
    // Names from Profiles.
    let screen = played.key("p").to_string();
    assert_eq!(
        played.asked(),
        [said("add", "erin||"), said("show_profiles", "true")]
    );
    assert!(screen.contains("is not shown.  p shows it"), "{screen}");
    played.pushed();
    assert!(
        played.screen.contains("comes from Profiles.  p hides it"),
        "{}",
        played.screen
    );
    // An app's permission taken back.
    played.key("g");
    let screen = played.key("x").to_string();
    assert_eq!(played.asked(), [said("revoke", "shop")]);
    assert!(screen.contains("▸ shop"), "{screen}");
    played.pushed();
    assert!(
        played
            .screen
            .contains("None. An app that wants to is asked about, once."),
        "{}",
        played.screen
    );
}

#[test]
fn the_list_is_watched_a_window_at_a_time() {
    let mut played = Played {
        contacts: (0..45)
            .map(|i| contact(&format!("acct{i:02}"), "", ""))
            .collect(),
        ..Default::default()
    }
    .open();
    assert!(
        played.screen.contains("45 contacts")
            && played.screen.contains("acct19")
            && !played.screen.contains("acct20")
            && played.screen.contains("PageDown shows more."),
        "{}",
        played.screen
    );
    played.key("PageUp");
    assert_eq!((played.window(), played.opened), (window(0, None), 3));
    let screen = played.key("PageDown").to_string();
    assert_eq!((played.window(), played.opened), (window(20, None), 4));
    assert!(
        screen.contains("▸ acct20")
            && !screen.contains("acct19")
            && screen.contains("PageDown shows more, PageUp the ones before."),
        "{screen}"
    );
    let screen = played.key("PageDown").to_string();
    assert_eq!(played.window(), window(40, None));
    assert!(
        screen.contains("acct44")
            && screen.contains("The last of them: PageUp shows the ones before."),
        "{screen}"
    );
    played.key("PageDown");
    assert_eq!((played.window(), played.opened), (window(40, None), 5));
    // A contact removed before the window: the window is the query's.
    played.contacts.remove(0);
    played.pushed();
    assert!(
        played.screen.contains("44 contacts") && !played.screen.contains("acct40"),
        "{}",
        played.screen
    );
    let screen = played.key("PageUp").to_string();
    assert_eq!(played.window(), window(20, None));
    assert!(screen.contains("▸ acct21"), "{screen}");
}

#[test]
fn nobody_signed_in_is_told_to_sign_in() {
    let played = Played {
        user: Some(String::new()),
        contacts: people(),
        ..Default::default()
    }
    .open();
    assert!(
        played.screen.contains("Sign in to see your contacts.") && !played.screen.contains("Buddy"),
        "{}",
        played.screen
    );
}

#[test]
fn an_answer_that_cannot_be_read_and_a_query_that_ended_are_said_and_the_list_stays() {
    let mut played = Played {
        contacts: people(),
        ..Default::default()
    }
    .open();
    let list = played.window();
    let request = played
        .open
        .iter()
        .find(|w| w.query == list)
        .unwrap()
        .request;
    client::reply(
        view,
        request,
        NEXT,
        psio::to_pssz(&Live {
            block: 0,
            pending: false,
            followed: true,
            answer: vec![9, 9, 9],
        }),
    );
    played.serve();
    assert!(
        played.screen.contains("Buddy"),
        "what was shown stays: {}",
        played.screen
    );
    let last = played
        .screen
        .lines()
        .rfind(|l| !l.trim().is_empty())
        .unwrap();
    assert!(!last.contains("Esc") && !last.trim().is_empty(), "{last}");
    // The query ended by itself.
    client::reply(
        view,
        request,
        ERROR,
        psio::to_pssz(&"the plugin was started again".to_string()),
    );
    played.serve();
    assert!(
        played.screen.contains("the plugin was started again"),
        "{}",
        played.screen
    );
}

fn device_card() -> DeviceCard {
    DeviceCard {
        name: "Example User".into(),
        phone: "+1 202 555 0100".into(),
        email: "example@example.test".into(),
        street: "123 Example Road\nUnit 4".into(),
        city: "Testville".into(),
        region: "Central".into(),
        postal: "00000".into(),
        country: "Example".into(),
        os_id: "opaque-ref".into(),
    }
}

fn details_prompt(groups: &str) -> Played {
    Played {
        local: PrivateReply {
            revision: 7,
            cards: vec![device_card()],
            ..Default::default()
        },
        waiting: vec![api::live::Asking {
            id: "request-1".into(),
            app: "shop".into(),
            origin: "shop".into(),
            what: what::DETAILS.into(),
            text: format!("{groups}\nSend a receipt"),
            asked_at: 1,
        }],
        ..Default::default()
    }
    .open()
}

#[test]
fn one_time_request_shows_only_requested_values_and_returns_only_the_approval() {
    let mut p = details_prompt("email,address");
    assert!(p.screen.contains("private details once"));
    assert!(!p.screen.contains("example@example.test"));
    let shown = p.key("r");
    for value in [
        "shop",
        "Send a receipt",
        "example@example.test",
        "123 Example Road",
        "Unit 4",
        "Testville",
        "Central",
        "00000",
        "Example",
        "Share once",
    ] {
        assert!(shown.contains(value), "{value} missing in {shown}");
    }
    for value in ["Example User", "202 555", "opaque-ref", "alice"] {
        assert!(!shown.contains(value), "{value} in {shown}");
    }
    assert!(p.cards.is_empty());
    assert!(p.open.iter().any(|w| w.query == cards::live_query("alice")));
    assert!(p.key("a").contains("Shared once."));
    assert_eq!(
        p.cards,
        [PrivateRequest {
            op: cards::APPROVE,
            revision: 7,
            text: "request-1".into(),
            ..Default::default()
        }]
    );
    assert!(p.waiting.is_empty());
    assert_eq!(p.open.len(), 3);
}

#[test]
fn missing_address_disables_approval_and_declining_never_reads_device_contacts() {
    let mut p = details_prompt("phone,address");
    p.local.cards[0].street.clear();
    let shown = p.key("r");
    assert!(shown.contains("Cannot share."));
    assert!(!shown.contains("a   Share once"));
    p.key("a");
    assert!(p.cards.is_empty());
    p.key("Esc");
    assert_eq!(p.asked(), [said("answer_request", "request-1|false")]);
    assert!(p.cards.is_empty());
    assert_eq!(p.open.len(), 3);
}

#[test]
fn small_terminal_requires_scrolling_through_a_fresh_preview() {
    let mut p = details_prompt("name,phone,email,address");
    client::request(view, HOST, 0, "resize", psio::to_pssz(&(42u16, 9u16)));
    p.serve();
    p.key("r");
    p.key("a");
    assert!(p.cards.is_empty());
    for _ in 0..40 {
        p.key("Down");
    }
    assert!(p.screen.contains("a   Share once"));
    p.local.revision += 1;
    p.local.cards[0].phone = "+1 202 555 0148".into();
    p.pushed();
    p.key("a");
    assert!(p.cards.is_empty());
    let mut screen = String::new();
    for _ in 0..40 {
        screen.push_str(p.key("Down"));
    }
    assert!(screen.contains("202 555 0148"));
    p.key("a");
    assert_eq!(p.cards[0].revision, 8);
}

#[test]
fn my_card_owns_a_private_draft_even_when_the_list_is_empty() {
    let mut p = Played::default().open();
    assert!(p.key("m").contains("Private details and vCard"));
    let shown = p.key("v");
    assert!(shown.contains("Private details · @alice"));
    assert!(!shown.contains("Find device contact"));
    assert!(p.open.iter().any(|w| w.query == cards::live_query("alice")));
    p.key("Enter");
    p.keys("Local Name");
    p.key("Enter");
    assert!(p.screen.contains("Unsaved draft"));
    assert_eq!(
        p.cards,
        [PrivateRequest {
            op: cards::AVAILABLE,
            ..Default::default()
        }]
    );
    p.key("s");
    assert_eq!(
        p.cards.last(),
        Some(&PrivateRequest {
            op: cards::SAVE,
            account: "alice".into(),
            card: DeviceCard {
                name: "Local Name".into(),
                ..Default::default()
            },
            ..Default::default()
        })
    );
    assert!(p.key("Esc").contains("My card"));
    assert!(p.key("Esc").contains("No contacts yet"));
    assert!(p.contacts.is_empty());
    assert_eq!(p.open.len(), 3);
}

#[test]
fn importing_and_exporting_a_vcard_go_through_the_contacts_plugin() {
    let mut card = device_card();
    card.os_id.clear();
    let input = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Example User\r\nEND:VCARD\r\n";
    let mut p = Played {
        contacts: people(),
        found: vec![card.clone()],
        file: input.as_bytes().to_vec(),
        ..Default::default()
    }
    .open();
    p.key("v");
    p.key("i");
    p.keys("example.vcf");
    assert!(p.key("Enter").contains("Unsaved draft"));
    assert_eq!(
        p.cards.last(),
        Some(&PrivateRequest {
            op: cards::IMPORT,
            text: input.into(),
            ..Default::default()
        })
    );
    assert!(p.local.cards.is_empty());
    p.key("s");
    assert_eq!(p.local.cards, [card]);
    assert!(p.key("x").contains("vCard saved."));
    assert_eq!(
        p.cards.last(),
        Some(&PrivateRequest {
            op: cards::SAVE_FILE,
            account: "bob".into(),
            revision: 1,
            ..Default::default()
        })
    );
    p.key("c");
    p.key("n");
    assert_eq!(p.local.cards.len(), 1);
    p.key("c");
    p.key("y");
    assert!(p.local.cards.is_empty());
    assert_eq!(p.contacts.len(), 3);
}

#[test]
fn device_lookups_require_an_action_and_replacements_stay_unsaved() {
    let mut p = Played {
        contacts: people(),
        native: true,
        found: vec![
            DeviceCard {
                name: "Another".into(),
                ..Default::default()
            },
            device_card(),
        ],
        ..Default::default()
    }
    .open();
    let shown = p.key("v");
    assert!(shown.contains("Find device contact"));
    assert!(!shown.contains("Load My Card"));
    p.key("f");
    p.keys("Example");
    assert_eq!(p.cards.len(), 1);
    p.key("Enter");
    assert_eq!(
        p.cards[1],
        PrivateRequest {
            op: cards::SEARCH,
            text: "Example".into(),
            ..Default::default()
        }
    );
    p.key("Down");
    let shown = p.key("Enter");
    assert!(shown.contains("Example User") && !shown.contains("opaque-ref"));
    assert!(p.local.cards.is_empty());
    p.key("s");
    assert_eq!(p.local.cards, [device_card()]);
    p.found = vec![device_card()];
    p.key("r");
    assert_eq!(
        p.cards.last(),
        Some(&PrivateRequest {
            op: cards::REFRESH,
            card: DeviceCard {
                os_id: "opaque-ref".into(),
                ..Default::default()
            },
            ..Default::default()
        })
    );
    p.key("u");
    p.key("s");
    assert!(p.local.cards[0].os_id.is_empty());
}

#[test]
fn a_late_live_update_never_saves_a_stale_draft() {
    let mut p = Played {
        contacts: people(),
        ..Default::default()
    }
    .open();
    p.key("v");
    p.key("Enter");
    p.keys("Draft");
    p.key("Enter");
    p.local = PrivateReply {
        revision: 3,
        cards: vec![device_card()],
        ..Default::default()
    };
    p.pushed();
    assert!(p.key("s").contains("Changed elsewhere"));
    assert_eq!(p.cards.len(), 1);
    p.key("Esc");
    assert!(p.key("y").contains("Example User"));
}

#[test]
fn block_without_a_saved_contact_edit_and_unblock_leave_the_book_empty() {
    let mut p = Played::default().open();
    assert!(p.key("b").contains("No blocked accounts."));
    assert!(p.open.iter().any(|w| w.query == cards::blocked_query("")));
    p.key("a");
    p.keys("@bob");
    let review = p.key("Enter");
    assert!(
        review.contains("b Block account")
            && review.contains("Compatible apps can hide incoming text")
            && review.contains("reasons stay on this device.")
    );
    assert!(p.cards.is_empty());
    p.key("e");
    p.keys("Unwanted messages");
    p.key("Enter");
    assert!(p.cards.is_empty());
    let list = p.key("b");
    assert!(list.contains("@bob") && !list.contains("Unwanted messages"));
    assert!(list.contains("Account blocked."));
    assert_eq!(
        p.cards,
        [PrivateRequest {
            op: cards::BLOCK,
            account: "bob".into(),
            text: "Unwanted messages".into(),
            ..Default::default()
        }]
    );
    assert!(p.key("Enter").contains("Unwanted messages"));
    assert!(p
        .open
        .iter()
        .any(|w| w.query == cards::blocked_query("bob")));
    p.key("e");
    p.keys(" again");
    p.key("Enter");
    p.key("s");
    assert_eq!(p.blocked["bob"].text, "Unwanted messages again");
    assert_eq!(p.cards[1].revision, 1);
    p.key("Enter");
    p.key("u");
    p.key("n");
    assert_eq!(p.cards.len(), 2);
    p.key("u");
    p.key("y");
    assert_eq!(
        p.cards[2],
        PrivateRequest {
            op: cards::UNBLOCK,
            account: "bob".into(),
            revision: 2,
            ..Default::default()
        }
    );
    assert!(p.blocked.is_empty());
    assert!(p.key("Esc").contains("No contacts yet."));
    assert_eq!(p.open.len(), 3);
}

#[test]
fn blocking_a_saved_contact_preserves_the_nickname_and_note() {
    let mut p = Played {
        contacts: people(),
        ..Default::default()
    }
    .open();
    p.key("b");
    p.key("a");
    p.keys("alice");
    assert!(p.key("Enter").contains("Enter another account"));
    assert!(!p
        .open
        .iter()
        .any(|w| w.query == cards::blocked_query("alice")));
    p.key("Esc");
    assert!(p.key("s").contains("@bob"));
    p.key("b");
    let book = p.key("Esc");
    assert!(book.contains("Buddy") && book.contains("owes me lunch"));
    assert_eq!(p.contacts.len(), 3);
    assert!(p.asked.is_empty());
    assert!(p.blocked.contains_key("bob"));
}

#[test]
fn a_revision_change_cancels_the_pending_unblock_confirmation() {
    let mut p = Played::default().open();
    let entry = PrivateReply {
        available: true,
        revision: 1,
        text: "First".into(),
        ..Default::default()
    };
    p.blocked.insert("bob".into(), entry);
    p.key("b");
    p.key("Enter");
    assert!(p.key("u").contains("Unblock and erase"));
    p.blocked.insert(
        "bob".into(),
        PrivateReply {
            available: true,
            revision: 2,
            text: "Updated".into(),
            ..Default::default()
        },
    );
    p.pushed();
    assert!(p.key("y").contains("Updated"));
    assert!(p.cards.is_empty());
}

#[test]
fn membership_prompt_and_revocation_use_the_requesting_app() {
    let mut p = Played {
        waiting: vec![api::live::Asking {
            id: "market-trust-1".into(),
            app: "market".into(),
            origin: "market".into(),
            what: what::TRUST.into(),
            ..Default::default()
        }],
        ..Default::default()
    }
    .open();
    assert!(p.screen.contains("market asks to check contact membership"));
    assert!(p
        .key("r")
        .contains("Allow market to check contact membership?"));
    p.granted.push(api::live::Granted {
        app: "market/trust".into(),
        what: what::TRUST.into(),
        since: 1_780_000_000,
    });
    assert!(p.key("a").contains("market may check contact membership."));
    assert_eq!(p.asked(), [said("answer_request", "market-trust-1|true")]);
    assert!(p.key("g").contains("market · Membership only"));
    assert!(p
        .key("x")
        .contains("market may no longer check contact membership."));
    assert_eq!(p.asked(), [said("revoke", "market/trust")]);
}

#[test]
fn each_provider_needs_card_consent_before_any_snapshot_and_access_is_revocable() {
    let mut p = Played {
        contacts: people(),
        providers: vec!["market".into(), "club".into()],
        ..Default::default()
    }
    .open();

    assert!(p.key("s").contains("market"));
    let prompt = p.key("Enter");
    for s in [
        "Allow card access?",
        "market will see the account IDs",
        "on this device",
        "list, private details or contact notes",
        "membership checks",
        "y Allow card access",
    ] {
        assert!(prompt.contains(s), "{prompt}");
    }
    assert!(p.key("Enter").contains("Allow card access?"));
    assert!(p.key("n").contains("App settings"));
    assert_eq!(p.asked(), [said("annotation_access", "market")]);
    assert!(p.granted.is_empty());
    assert!(!p.open.iter().any(|w| w.query.starts_with(cs::PANEL)));

    p.key("Enter");
    assert!(
        p.key("y").contains("Club member · read only"),
        "{}",
        p.screen
    );
    assert!(p
        .open
        .iter()
        .any(|w| w.query == cs::watch_query("market", "bob")));
    assert_eq!(
        p.asked(),
        [
            said("annotation_access", "market"),
            said("set_annotation_access", "market|true"),
            said("app_schema", "market"),
        ]
    );
    p.key("Enter");
    p.key("r");
    assert!(p.asked().is_empty());
    assert!(p.key("Down").contains("Pin locally   Off · default"));
    assert!(p.key("Enter").contains("Pin locally   On"));
    assert!(p.key("r").contains("Pin locally   Off · default"));
    assert_eq!(
        p.asked(),
        [
            said("set_app_setting", "market|bob"),
            said("set_app_setting", "market|bob")
        ]
    );

    p.key("Esc");
    p.key("Down");
    assert!(p.key("Enter").contains("club will see the account IDs"));
    assert_eq!(p.asked(), [said("annotation_access", "club")]);
    p.key("Esc");
    p.key("Up");
    assert!(p.key("Enter").contains("Club member"));
    assert_eq!(
        p.asked(),
        [
            said("annotation_access", "market"),
            said("app_schema", "market")
        ]
    );

    p.key("Esc");
    p.key("Esc");
    assert!(p.key("g").contains("market · Card access"));
    assert!(p.key("x").contains("market can no longer access cards."));
    assert_eq!(p.asked(), [said("set_annotation_access", "market|false")]);
    assert!(p.granted.is_empty());
    p.key("Esc");
    p.key("s");
    assert!(p.key("Enter").contains("Allow card access?"));
}

#[test]
fn app_removal_while_reviewing_consent_cannot_start_an_old_panel() {
    let mut p = Played { providers: vec!["garden".into()], ..Default::default() }.open();
    p.keys("ms");
    assert!(p.key("Enter").contains("Allow card access?"));
    p.providers.clear();
    p.pushed();
    assert!(p.screen.contains("No installed apps"));
    p.key("y");
    assert!(p.granted.is_empty());
    p.providers.push("nearby".into());
    p.pushed();
    assert!(p.screen.contains("nearby"));
    assert!(!p.screen.contains("garden"));
}

#[test]
fn installed_provider_and_my_card_require_separate_consent_from_membership() {
    let mut p = Played {
        providers: vec!["club".into()],
        granted: vec![api::live::Granted {
            app: "club/trust".into(),
            what: what::TRUST.into(),
            since: 1_780_000_000,
        }],
        ..Default::default()
    }
    .open();
    assert!(p.keys("ms").contains("club"), "{}", p.screen);
    assert!(p.key("Enter").contains("Allow card access?"));
    assert_eq!(p.asked(), [said("annotation_access", "club")]);
    assert!(p.key("y").contains("Club member"));
    assert!(p
        .open
        .iter()
        .any(|w| w.query == cs::watch_query("club", "alice")));
    p.key("Down");
    p.key("Down");
    p.key("Enter");
    assert!(p.keys("dear").contains("dear"));

    // A grant disappears in another window while a personal edit is open.
    p.granted.retain(|g| g.what != what::ANNOTATE);
    p.pushed();
    assert!(p.screen.contains("Card access revoked."), "{}", p.screen);
    assert!(!p.screen.contains("Club member") && !p.screen.contains("dear"));
    assert!(!p.open.iter().any(|w| w.query.starts_with(cs::PANEL)));
    assert!(p.key("Enter").contains("Allow card access?"));
}

#[test]
fn failed_panel_stream_discards_stale_values_and_unsaved_edits() {
    let mut p = Played {
        contacts: people(),
        providers: vec!["market".into()],
        ..Default::default()
    }
    .open();
    p.key("s");
    p.key("Enter");
    p.key("y");
    p.key("Down");
    p.key("Down");
    p.key("Enter");
    assert!(p.keys("example").contains("example"));
    let at = p
        .open
        .iter()
        .position(|w| w.query.starts_with(cs::PANEL))
        .unwrap();
    let stream = p.open.remove(at);
    client::reply(
        view,
        stream.request,
        ERROR,
        psio::to_pssz(&"Card access denied.".to_owned()),
    );
    p.serve();
    assert!(p.screen.contains("Card access denied."), "{}", p.screen);
    assert!(!p.screen.contains("Club member") && !p.screen.contains("example"));
}

#[test]
fn public_fields_and_photo_are_only_published_together_after_confirmation() {
    let mut played = Played::default().open();
    assert!(played.keys("mp").contains("Public profile · @alice"));
    played.keys("nAlice");
    played.key("Enter");
    played.keys("bHello");
    played.key("Enter");
    played.keys("ohttps://node.example");
    played.key("Enter");
    played.file = vec![0; 102401];
    assert!(played.key("c").contains("JPEG"));
    played.file = vec![0x89, 80, 78, 71];
    assert!(played.key("c").contains("Choose a JPEG"));
    played.file = vec![255, 216, 255, 217];
    assert!(played.key("c").contains("Selected JPEG"));
    assert!(played.key("p").contains("Publish these changes"));
    played.key("Esc");
    assert!(played.asked().is_empty());
    assert!(played.keys("py").contains("Public profile published"));
    assert_eq!(played.asked(), [said("save_my_profile", "true|Alice|Hello|1|true|https://node.example")]);
    played.keys("prpy");
    assert_eq!(played.asked(), [said("save_my_profile", "false|||2|false|")]);
}

#[test]
fn my_card_profile_edit_cancel_discards_unpublished_changes() {
    let mut played = Played::default().open();
    played.keys("mpnDiscard");
    played.key("Esc");
    assert!(played.key("p").contains("No changes"));
    played.keys("bEdited");
    played.key("Enter");
    assert!(played.key("Esc").contains("My card"));
    assert!(played.asked().is_empty());
}
