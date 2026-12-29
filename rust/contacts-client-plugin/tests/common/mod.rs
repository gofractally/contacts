//! A synthetic Contacts service and client host. The only public data comes
//! from Contacts' query responses and events. No network or address book.
#![allow(dead_code)]

use contacts_client_plugin::__dispatcher as plugin;
use contacts_client_plugin::api::{Imported, Outcome};
use psibase_client_plugin::host::{Action, Applied, Update};
use psibase_client_plugin::envelope::{Envelope, CANCEL, ERROR, HOST, NEXT, OK, VIEWS};
use psibase_client_plugin::host::api::args;
use psibase_client_plugin::live::Live;
use psibase_client_plugin::rt::{self, testing as broker};
use psibase_client_plugin::stamp::Stamp;
use psibase_client_plugin::store::Store;
use std::collections::BTreeMap;

pub const VIEW: &str = "contacts/view";

/// A contact as the view's live query says it.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Contact {
    pub account: String,
    pub nickname: String,
    pub note: String,
    pub added_at: u64,
    pub display_name: String,
    pub bio: String,
    pub picture: String,
    pub picture_block: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub contacts: u32,
    pub profiles_on: bool,
    pub profiles_refused: bool,
    pub waiting: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Asking {
    pub id: String,
    pub app: String,
    pub origin: String,
    pub what: String,
    pub text: String,
    pub asked_at: u64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Deserialize)]
pub struct Granted {
    pub app: String,
    pub what: String,
    pub since: u64,
}

pub const ROW: &str = "account nickname note addedAt displayName bio picture pictureBlock";
pub const LIST: &str = "query($skip: Int!, $first: Int!, $prefix: String) { contacts(skip: $skip, first: $first, prefix: $prefix) { rows { account nickname note addedAt displayName bio picture pictureBlock } total } }";
pub const ONE: &str = "query($account: String!) { contact(account: $account) { account nickname note addedAt displayName bio picture pictureBlock } }";
pub const STATUS: &str = "{ status { contacts profilesOn profilesRefused waiting } }";
pub const REQUESTS: &str = "{ requests { id app origin what text askedAt } }";
pub const REQUEST: &str =
    "query($id: String!) { request(id: $id) { id app origin what text askedAt } }";
pub const PERMISSIONS: &str = "{ permissions { app what since } }";

pub struct Host {
    pub store: Store,
    // Opaque test handles only. Tests of the real vault run in the platform.
    pub vault: Vec<(String, Vec<u8>)>,
    pub locked: bool,
    pub block_access: bool,
    pub device: Vec<contacts_client_plugin::api::cards::DeviceCard>,
    pub device_ops: Vec<u8>,
    /// The accounts of the network.
    pub accounts: Vec<String>,
    pub public: BTreeMap<String, (String, String, bool)>,
    pub provider: String,
    pub subscriptions: Vec<u64>,
    pub changed: Option<String>,
    pub profiles_block: u32,
    pub profile_opens: Vec<usize>,
    pub profile_calls: Vec<String>,
    pub submitted: Vec<Vec<Action>>,
    pub refuse_submit: bool,
    pub incomplete: bool,
    pub checked: Vec<Vec<u8>>,
    pub verdict: u8,
    pub moderated: Vec<String>,
    pub moderation_action: u8,
    /// The queries the plugin had the host make of its service.
    pub queries: Vec<String>,
    /// `present` and `dismiss` as they came: (method, route or "", request id).
    pub told: Vec<(String, String, String)>,
    /// What the plugin told its views (an event of the plugin's), by name.
    pub events: Vec<String>,
    /// The tables the plugin had the host read whole, in order.
    pub ranges: Vec<String>,
    /// The single rows the plugin had the host read, by table.
    pub gets: Vec<String>,
    /// The host does not answer a write of the plugin's tables until
    /// `release_writes`.
    pub hold_writes: bool,
    pub held_writes: Vec<Envelope>,
    /// The items of the streams that are open, by request.
    pub items: BTreeMap<u64, Vec<Live>>,
    /// The replies that came, by the request they answer.
    pub replies: BTreeMap<u64, Envelope>,
    next: u64,
}

impl Host {
    pub fn start() -> Host {
        Host::start_with(Store::default())
    }

    /// The plugin as new, over what the host kept. (What the plugin holds
    /// in memory is its thread's: a test that starts it again does so on
    /// another thread.)
    pub fn start_with(store: Store) -> Host {
        Host::start_as("alice", store)
    }

    pub fn start_as(user: &str, store: Store) -> Host {
        broker::reset();
        let mut host = Host {
            store,
            vault: Vec::new(),
            locked: false,
            block_access: false,
            device: Vec::new(),
            device_ops: Vec::new(),
            accounts: ["alice", "bob", "carol", "dave", "erin", "shop"]
                .iter()
                .map(|s| s.to_string())
                .collect(),
            public: BTreeMap::new(),
            provider: String::new(),
            subscriptions: Vec::new(),
            changed: None,
            profiles_block: 40,
            profile_opens: Vec::new(),
            profile_calls: Vec::new(),
            submitted: Vec::new(),
            refuse_submit: false,
            incomplete: false,
            checked: Vec::new(),
            verdict: 1,
            moderated: Vec::new(),
            moderation_action: 0,
            queries: Vec::new(),
            told: Vec::new(),
            events: Vec::new(),
            ranges: Vec::new(),
            gets: Vec::new(),
            hold_writes: false,
            held_writes: Vec::new(),
            items: BTreeMap::new(),
            replies: BTreeMap::new(),
            next: 10,
        };
        broker::login(plugin, user, "contacts", "c0ffee");
        host.serve(None);
        host
    }

    /// `{ a0: exists(account: "bob") a1: … }` answered from `accounts`.
    fn answer_query(&mut self, query: &str) -> String {
        let mut fields = Vec::new();
        for (i, part) in query.split("exists(account: \"").skip(1).enumerate() {
            let name = part.split('"').next().unwrap();
            fields.push(format!(
                "\"a{i}\":{}",
                self.accounts.iter().any(|a| a == name)
            ));
        }
        self.queries.push(query.to_string());
        format!("{{\"data\":{{{}}}}}", fields.join(","))
    }

    /// Synthetic Contacts query state, without any other app's plugin.
    pub fn profile(&mut self, account: &str, name: &str, bio: &str, picture: bool) {
        self.profiles_block += if picture { 2 } else { 1 };
        self.public.insert(account.to_string(), (name.to_string(), bio.to_string(), picture));
        self.changed = Some(account.to_string());
    }

    fn profile_data(&mut self, query: &str) -> Vec<u8> {
        let mut data = serde_json::Map::new();
        let names: Vec<_> = query.split("profile(account:").skip(1)
            .map(|part|part.split('"').nth(1).unwrap()).collect();
        if query.contains("v0:") {
            self.profile_calls.push(query.to_string());
        } else {
            self.profile_opens.push(names.len());
        }
        if !self.incomplete {
            for (i, account) in names.iter().enumerate() {
                let fields = self.public.get(*account);
                data.insert(format!("p{i}"), fields.map(|(name,bio,_)|
                    serde_json::json!({"displayName":name,"bio":bio})).unwrap_or_default());
                let path = if fields.is_some_and(|(_,_,image)| *image) {
                    format!("/avatar/{account}")
                } else { String::new() };
                data.insert(format!("a{i}"), path.into());
                if query.contains("v0:") {
                    data.insert(format!("v{i}"), self.provider.clone().into());
                }
            }
        }
        serde_json::to_vec(&serde_json::json!({"data":data})).unwrap()
    }

    pub fn profiles_say(&mut self) {
        use psibase::{AccountNumber, UiEvents};
        let account = self.changed.take().expect("profile changed");
        let (name,bio,picture) = self.public.get(&account).unwrap();
        let event = profiles_core::ui::ProfilesUi::Changed {
            account: AccountNumber::from_exact(&account).unwrap(),
            display_name: Some(psio::pssz::BoundedString(name.clone())),
            bio: Some(psio::pssz::BoundedString(bio.clone())),
            picture: Some(*picture),
            provider: None,
        };
        let bit = event.ui_event_bit();
        let mut body = Vec::new();
        body.extend_from_slice(&18u16.to_le_bytes());
        body.extend_from_slice(&AccountNumber::from_exact("contacts").unwrap().value.to_le_bytes());
        body.extend_from_slice(&((1u64 << 56) | (1u64 << bit)).to_le_bytes());
        body.extend_from_slice(&18u16.to_le_bytes());
        body.extend_from_slice(&event.into_data());
        for &request in &self.subscriptions {
            let update = Update { block: self.profiles_block, time: None, answer: None, events: vec![body.clone()] };
            broker::reply(plugin, request, NEXT, psio::to_pssz(&update));
        }
        self.serve(None);
    }

    pub fn profiles_end(&mut self) {
        for request in std::mem::take(&mut self.subscriptions) {
            broker::reply(plugin, request, ERROR, psio::to_pssz(&"connection lost".to_string()));
        }
        self.serve(None);
    }

    fn stamp(&self) -> Option<Stamp> {
        Some(Stamp { number: self.profiles_block, id: "ab".repeat(32) })
    }

    pub fn serve(&mut self, request: Option<u64>) -> Option<Envelope> {
        let mut reply = None;
        for _ in 0..2000 {
            let out = broker::sent();
            if out.is_empty() {
                return reply;
            }
            for envelope in out {
                if let Some(answered) = envelope.in_reply_to {
                    if envelope.method == NEXT {
                        self.items
                            .entry(answered)
                            .or_default()
                            .push(psio::from_pssz(&envelope.body).unwrap());
                    } else if request == Some(answered) {
                        reply = Some(envelope);
                    } else {
                        self.replies.insert(answered, envelope);
                    }
                    continue;
                }
                if envelope.to == VIEWS {
                    self.events.push(envelope.method.clone());
                }
                if envelope.to == HOST && envelope.method == CANCEL {
                    let gone: u64 = psio::from_pssz(&envelope.body).unwrap();
                    self.subscriptions.retain(|request| *request != gone);
                    continue;
                }
                if envelope.request == 0 {
                    continue;
                }
                if envelope.to == "veil" {
                    assert_eq!(envelope.method, "check");
                    self.checked.push(envelope.body);
                    broker::reply(plugin, envelope.request, OK, vec![self.verdict]);
                    continue;
                }
                assert_eq!(
                    envelope.to, HOST,
                    "the plugin sent a request to {}",
                    envelope.to
                );
                if self.hold_writes && envelope.method == "table_apply" {
                    self.held_writes.push(envelope);
                    continue;
                }
                let body = match envelope.method.as_str() {
                    "can_check_blocks" => psio::to_pssz(&self.block_access),
                    "contact_declaration" => {
                        use contacts_client_plugin::api::contact_settings::{Field,Schema,STATUS};
                        let (app,):(String,)=psio::from_pssz(&envelope.body).unwrap();
                        if !matches!(app.as_str(),"planner"|"example"|"filter") {
                            broker::reply(plugin,envelope.request,ERROR,psio::to_pssz(&"Not installed".to_string()));
                            continue;
                        }
                        let schema=Schema{version:1,fields:vec![Field{id:1,kind:STATUS,label:"Status".into(),..Default::default()}]};
                        psio::to_pssz(&(app.clone(),app=="filter",schema))
                    }
                    "contact_providers" => psio::to_pssz(&vec![
                        "planner".to_string(),
                        "contacts".to_string(),
                        "example".to_string(),
                        "planner".to_string(),
                    ]),
                    "sleep" => continue, // test time advances explicitly
                    "app_seal" | "app_open" if self.locked => {
                        broker::reply(
                            plugin,
                            envelope.request,
                            ERROR,
                            psio::to_pssz(&"vault-locked: please unlock".to_string()),
                        );
                        continue;
                    }
                    "app_seal" => {
                        let (name, data): (String, Vec<u8>) =
                            psio::from_pssz(&envelope.body).unwrap();
                        self.vault.push((name, data));
                        psio::to_pssz(&(self.vault.len() as u64).to_le_bytes().to_vec())
                    }
                    "app_open" => {
                        let (name, token): (String, Vec<u8>) =
                            psio::from_pssz(&envelope.body).unwrap();
                        let key = u64::from_le_bytes(token.try_into().unwrap()) as usize;
                        let (tag, data) = &self.vault[key - 1];
                        assert_eq!(tag, &name);
                        psio::to_pssz(data)
                    }
                    "device_contacts" => {
                        let (op, q, ids): (u8, String, Vec<String>) =
                            psio::from_pssz(&envelope.body).unwrap();
                        self.device_ops.push(op);
                        let cards: Vec<_> = self
                            .device
                            .iter()
                            .filter(|c| match op {
                                0 => false,
                                1 => true,
                                2 => c.name.contains(&q),
                                3 => ids.contains(&c.os_id),
                                _ => panic!(),
                            })
                            .cloned()
                            .collect();
                        psio::to_pssz(&(true, false, cards))
                    }
                    "table_get" => {
                        let a: args::table_get = psio::from_pssz(&envelope.body).unwrap();
                        self.gets.push(a.table.clone());
                        psio::to_pssz(&self.store.get(&a.table, &a.key))
                    }
                    "table_range" => {
                        let a: args::table_range = psio::from_pssz(&envelope.body).unwrap();
                        self.ranges.push(a.table.clone());
                        psio::to_pssz(&self.store.range(&a.table, &a.page).unwrap())
                    }
                    "table_apply" => {
                        let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
                        psio::to_pssz(&self.store.apply(&a.writes))
                    }
                    "read" => {
                        let a: args::read = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        let body = self.profile_data(&query);
                        psio::to_pssz(&psibase_client_plugin::stamp::Stamped {
                            body,
                            block: self.stamp(),
                        })
                    }
                    "subscribe" => {
                        self.subscriptions.push(envelope.request);
                        let update = Update { block: self.profiles_block, time: None,
                            answer: Some(br#"{"data":{"provider":""}}"#.to_vec()), events: vec![] };
                        broker::reply(plugin, envelope.request, NEXT, psio::to_pssz(&update));
                        continue;
                    }
                    "check_public_text" => {
                        let (text, user, scope, item, outgoing): (String, String, String, String, bool) =
                            psio::from_pssz(&envelope.body).unwrap();
                        assert_eq!(user, "alice");
                        assert_eq!(scope, "profile");
                        assert!(item.is_empty() && outgoing);
                        self.moderated.push(text);
                        psio::to_pssz(&(self.moderation_action, 0u32, Vec::<u8>::new(), 1u32, 1u32))
                    }
                    "submit" => {
                        let a: args::submit = psio::from_pssz(&envelope.body).unwrap();
                        self.submitted.push(a.actions);
                        if self.refuse_submit {
                            broker::reply(plugin, envelope.request, ERROR, psio::to_pssz(&"declined".to_string()));
                            continue;
                        }
                        self.profiles_block += 1;
                        psio::to_pssz(&Applied { id: "01".repeat(32), block: self.stamp(), ..Applied::default() })
                    }
                    "query" => {
                        let a: args::query = psio::from_pssz(&envelope.body).unwrap();
                        let query = String::from_utf8(a.request.body).unwrap();
                        psio::to_pssz(&self.answer_query(&query).into_bytes())
                    }
                    "present" => {
                        let a: args::present = psio::from_pssz(&envelope.body).unwrap();
                        self.told.push(("present".to_string(), a.route, a.request));
                        Vec::new()
                    }
                    "dismiss" => {
                        let a: args::dismiss = psio::from_pssz(&envelope.body).unwrap();
                        self.told
                            .push(("dismiss".to_string(), String::new(), a.request));
                        Vec::new()
                    }
                    "dismiss_to" => {
                        let a: args::dismiss_to = psio::from_pssz(&envelope.body).unwrap();
                        self.told.push((
                            "dismiss_to".to_string(),
                            format!("{}{}", a.asker, a.back),
                            a.request,
                        ));
                        Vec::new()
                    }
                    other => panic!("the plugin asked the host for {other}"),
                };
                broker::reply(plugin, envelope.request, OK, body);
            }
        }
        panic!("the plugin never came to rest");
    }

    /// The host answers the writes it held (`hold_writes`), in order.
    pub fn release_writes(&mut self) {
        self.hold_writes = false;
        for envelope in std::mem::take(&mut self.held_writes) {
            let a: args::table_apply = psio::from_pssz(&envelope.body).unwrap();
            broker::reply(
                plugin,
                envelope.request,
                OK,
                psio::to_pssz(&self.store.apply(&a.writes)),
            );
        }
        self.serve(None);
    }

    /// Delivers a request of `from` on a chain of requests that `origin`'s
    /// view started. Its number.
    pub fn send(&mut self, origin: &str, from: &str, method: &str, body: Vec<u8>) -> u64 {
        self.next += 1;
        let request = self.next;
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                request,
                from: from.to_string(),
                origin: Some(origin.to_string()),
                method: method.to_string(),
                body,
                ..Envelope::default()
            },
            plugin,
        );
        if let Some(reply) = self.serve(Some(request)) {
            self.replies.insert(request, reply);
        }
        request
    }

    /// The reply to `request`, if it has come.
    pub fn reply(&mut self, request: u64) -> Option<Result<Vec<u8>, String>> {
        self.serve(None);
        self.replies.remove(&request).map(|reply| {
            if reply.method == OK {
                Ok(reply.body)
            } else {
                Err(psio::from_pssz::<String>(&reply.body).unwrap())
            }
        })
    }

    /// A request of `from` on a chain of requests that `origin`'s view started.
    pub fn call_on(
        &mut self,
        origin: &str,
        from: &str,
        method: &str,
        body: Vec<u8>,
    ) -> Result<Vec<u8>, String> {
        self.block_access = from == "filter";
        let request = self.send(origin, from, method, body);
        self.reply(request).expect("an answer")
    }

    /// A request of Contacts' own view.
    pub fn view(&mut self, method: &str, body: Vec<u8>) -> Vec<u8> {
        self.call_on("contacts", VIEW, method, body)
            .unwrap_or_else(|error| panic!("{method}: {error}"))
    }

    /// A request of another app's plugin, started by that app's view.
    pub fn app(&mut self, app: &str, method: &str, body: Vec<u8>) -> Result<Vec<u8>, String> {
        self.call_on(app, app, method, body)
    }

    // ---- the view's live queries ----

    /// Contacts' own view opens a live query. Its number.
    pub fn open(&mut self, query: Vec<u8>) -> u64 {
        self.send("contacts", VIEW, "live", psio::to_pssz(&(query,)))
    }

    /// The items the live query `request` was answered with since last asked.
    pub fn items(&mut self, request: u64) -> Vec<Live> {
        self.serve(None);
        self.items.remove(&request).unwrap_or_default()
    }

    /// The one item that came since last asked.
    pub fn item(&mut self, request: u64) -> Live {
        let mut items = self.items(request);
        assert_eq!(items.len(), 1, "one answer: {items:?}");
        items.remove(0)
    }

    /// The asker lets go of the live query.
    pub fn withdraw(&mut self, request: u64) {
        rt::deliver(
            Envelope {
                instance: rt::instance(),
                from: HOST.to_string(),
                method: CANCEL.to_string(),
                body: psio::to_pssz(&request),
                ..Envelope::default()
            },
            plugin,
        );
        self.serve(None);
    }

    /// What a query the view has open now says LAST, read as the GraphQL
    /// response it is, with the item; the query is let go of again. (The
    /// first answer never waits for Profiles; the last has what Profiles
    /// said meanwhile.)
    pub fn now_item(&mut self, text: &str, values: &str) -> (Live, serde_json::Value) {
        let prepared = Prepared::new(text);
        let query = self.open(prepared.request(values));
        let item = self.items(query).pop().expect("an answer");
        self.withdraw(query);
        let read = prepared.read(&item.answer);
        (item, read)
    }

    pub fn now(&mut self, text: &str, values: &str) -> serde_json::Value {
        self.now_item(text, values).1
    }

    pub fn add(&mut self, account: &str, nickname: &str, note: &str) -> Outcome {
        psio::from_pssz(&self.view("add", three(account, nickname, note))).unwrap()
    }

    pub fn edit(&mut self, account: &str, nickname: &str, note: &str) -> Outcome {
        psio::from_pssz(&self.view("edit", three(account, nickname, note))).unwrap()
    }

    pub fn remove(&mut self, account: &str) -> Outcome {
        psio::from_pssz(&self.view("remove", one(account))).unwrap()
    }

    /// A window of the list (or of what `prefix` finds), and how many there are in all.
    pub fn window(&mut self, skip: u32, first: u32, prefix: Option<&str>) -> (Vec<Contact>, u32) {
        let values = serde_json::json!({ "skip": skip, "first": first, "prefix": prefix });
        let answer = self.now(LIST, &values.to_string());
        let page = &answer["data"]["contacts"];
        assert!(!page.is_null(), "{answer}");
        (
            serde_json::from_value(page["rows"].clone()).unwrap(),
            page["total"].as_u64().unwrap() as u32,
        )
    }

    pub fn list(&mut self) -> Vec<Contact> {
        self.window(0, 100, None).0
    }

    /// The list as "name shown/account".
    pub fn shown(&mut self) -> Vec<String> {
        self.list()
            .iter()
            .map(|c| format!("{}/{}", c.nickname, c.account))
            .collect()
    }

    pub fn contact(&mut self, account: &str) -> Option<Contact> {
        let values = serde_json::json!({ "account": account });
        serde_json::from_value(self.now(ONE, &values.to_string())["data"]["contact"].clone())
            .unwrap()
    }

    pub fn resolve(&mut self, text: &str) -> Option<String> {
        psio::from_pssz(&self.view("resolve", one(text))).unwrap()
    }

    pub fn export(&mut self) -> String {
        psio::from_pssz(&self.view("export_list", psio::to_pssz(&()))).unwrap()
    }

    pub fn import(&mut self, text: &str, replace: bool) -> Imported {
        psio::from_pssz(&self.view("import_list", psio::to_pssz(&(text.to_string(), replace))))
            .unwrap()
    }

    pub fn status(&mut self) -> Status {
        serde_json::from_value(self.now(STATUS, "{}")["data"]["status"].clone()).unwrap()
    }

    pub fn requests(&mut self) -> Vec<Asking> {
        serde_json::from_value(self.now(REQUESTS, "{}")["data"]["requests"].clone()).unwrap()
    }

    pub fn permissions(&mut self) -> Vec<Granted> {
        serde_json::from_value(self.now(PERMISSIONS, "{}")["data"]["permissions"].clone()).unwrap()
    }

    /// "Show them" / "Stop showing them": done, or Profiles' refusal.
    pub fn show_profiles(&mut self, on: bool) -> Result<Vec<u8>, String> {
        self.call_on("contacts", VIEW, "show_profiles", psio::to_pssz(&(on,)))
    }

    /// The events the plugin told its views since last asked, by name.
    pub fn events(&mut self, name: &str) -> usize {
        std::mem::take(&mut self.events)
            .iter()
            .filter(|e| *e == name)
            .count()
    }

    /// How often the plugin had the host read `table` whole since last asked.
    pub fn ranged(&mut self, table: &str) -> usize {
        let count = self.ranges.iter().filter(|t| *t == table).count();
        self.ranges.retain(|t| t != table);
        count
    }
}

pub fn one(a: &str) -> Vec<u8> {
    psio::to_pssz(&(a.to_string(),))
}

pub fn three(a: &str, b: &str, c: &str) -> Vec<u8> {
    psio::to_pssz(&(a.to_string(), b.to_string(), c.to_string()))
}

pub fn strings(list: &[&str]) -> Vec<String> {
    list.iter().map(|s| s.to_string()).collect()
}

/// A query prepared against the schema the plugin publishes, as a view
/// has it when it is built; here, with the compiler at hand.
pub struct Prepared {
    schema: psio::graphql::GqlSchema,
    query: psio::graphql::Query,
}

impl Prepared {
    pub fn new(text: &str) -> Prepared {
        Prepared::of(contacts_client_plugin::api::live::SCHEMA, text)
    }

    pub fn of(schema: &[u8], text: &str) -> Prepared {
        let schema = psio::graphql::GqlSchema::from_bytes(schema).expect("the published schema");
        let query = psio::graphql::Query::prepare(
            &schema,
            text,
            None,
            &psio::graphql::Variables::new(),
            None,
        )
        .unwrap_or_else(|e| panic!("{text}: {e:?}"));
        Prepared { schema, query }
    }

    /// The request's bytes, with these values of its parameters (JSON).
    pub fn request(&self, values: &str) -> Vec<u8> {
        let values = psio::graphql::variables_from_json(values).unwrap();
        self.query.request(&self.schema, &values, None).unwrap()
    }

    /// What an answer says, as the GraphQL response it is.
    pub fn read(&self, answer: &[u8]) -> serde_json::Value {
        serde_json::from_str(
            &self
                .query
                .response_json(&self.schema, None, answer)
                .unwrap(),
        )
        .unwrap()
    }
}
