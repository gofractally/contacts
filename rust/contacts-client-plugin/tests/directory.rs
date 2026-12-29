//! What an app makes of a directory entry, and how the plugin reads the
//! directory's answer.

use contacts_client_api::directory::keys::{self, KIND_ENC, KIND_SIG};
use contacts_client_api::directory::{chain_id, number_of, state, Entry, NoKeys};
use contacts_client_plugin::directory::{query_text, read_answer};

const CHAIN: [u8; 32] = [7; 32];

fn roots_of(p: u8, account: &str) -> (keys::Xprv, keys::Xprv) {
    let number = number_of(account).unwrap();
    (
        keys::root_private(&[p; 32], &CHAIN, number, KIND_ENC).unwrap(),
        keys::root_private(&[p; 32], &CHAIN, number, KIND_SIG).unwrap(),
    )
}

fn entry(p: u8, account: &str) -> Entry {
    let (enc, sig) = roots_of(p, account);
    Entry {
        account: account.into(),
        state: state::ROOTS,
        version: 1,
        suite: 1,
        enc_root: enc.public().unwrap().encode().to_vec(),
        sig_root: sig.public().unwrap().encode().to_vec(),
    }
}

#[test]
fn an_account_with_no_roots_has_no_key_and_nothing_stands_in_for_one() {
    let none = Entry {
        account: "bob".into(),
        state: state::NO_ROOTS,
        ..Entry::default()
    };
    assert_eq!(none.keys("notes", &CHAIN), Err(NoKeys::NoRoots));
    // Whatever else an entry carries, the state decides: bytes beside "no roots" are never used as a key.
    let dressed = Entry {
        state: state::NO_ROOTS,
        ..entry(1, "bob")
    };
    assert_eq!(dressed.keys("notes", &CHAIN), Err(NoKeys::NoRoots));
    let gone = Entry {
        account: "nobody".into(),
        state: state::NO_ACCOUNT,
        ..Entry::default()
    };
    assert_eq!(gone.keys("notes", &CHAIN), Err(NoKeys::NoAccount));
    // A state this code does not know, an unknown suite, a root that is not one: no key, and not "no roots".
    assert_eq!(
        Entry {
            state: 0,
            ..entry(1, "bob")
        }
        .keys("notes", &CHAIN),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(
        Entry {
            state: 9,
            ..entry(1, "bob")
        }
        .keys("notes", &CHAIN),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(
        Entry {
            suite: 2,
            ..entry(1, "bob")
        }
        .keys("notes", &CHAIN),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(
        Entry {
            enc_root: vec![2; 64],
            ..entry(1, "bob")
        }
        .keys("notes", &CHAIN),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(
        Entry {
            sig_root: Vec::new(),
            ..entry(1, "bob")
        }
        .keys("notes", &CHAIN),
        Err(NoKeys::BadRoots)
    );
    assert_eq!(
        entry(1, "bob").keys("Not A Name", &CHAIN),
        Err(NoKeys::Invalid)
    );
}

#[test]
fn the_keys_of_an_entry_are_the_ones_the_vault_derives_and_they_are_one_app_s() {
    let (enc, sig) = roots_of(1, "bob");
    let notes = entry(1, "bob").keys("notes", &CHAIN).unwrap();
    let other = entry(1, "bob").keys("notes2", &CHAIN).unwrap();
    assert_ne!(notes.enc, other.enc);
    assert_ne!(notes.sig, other.sig);
    assert_ne!(notes.enc, notes.sig);
    let app = number_of("notes").unwrap();
    let secret = keys::app_private(&enc, app).unwrap();
    // A note sealed to bob in `notes` by somebody who has only the directory's entry ...
    let sealed = notes.seal(b"note/1", b"hello bob", &[9; 32]).unwrap();
    let (eph, boxed) = keys::split_sealed(&sealed).unwrap();
    // ... opens with the secret bob's vault makes for `notes` under that label ...
    let opened = keys::box_open(
        &keys::decapsulate(&secret, &notes.scope, b"note/1", &eph).unwrap(),
        b"note/1",
        boxed,
    )
    .unwrap();
    assert_eq!(opened, b"hello bob");
    // ... and not with the one it makes for another app, or under another label.
    let secret2 = keys::app_private(&enc, number_of("notes2").unwrap()).unwrap();
    assert!(keys::box_open(
        &keys::decapsulate(&secret2, &other.scope, b"note/1", &eph).unwrap(),
        b"note/1",
        boxed
    )
    .is_err());
    assert!(keys::box_open(
        &keys::decapsulate(&secret, &notes.scope, b"note/2", &eph).unwrap(),
        b"note/2",
        boxed
    )
    .is_err());
    // A signature bob's vault makes in `notes` verifies there, under that label, and nowhere else.
    let signature = keys::sign_for(
        &keys::app_private(&sig, app).unwrap(),
        &notes.scope,
        b"note/1",
        &[5; 32],
    )
    .unwrap();
    assert!(notes.verify(b"note/1", &[5; 32], &signature));
    assert!(!notes.verify(b"note/2", &[5; 32], &signature));
    assert!(!other.verify(b"note/1", &[5; 32], &signature));
    assert!(!entry(2, "bob")
        .keys("notes", &CHAIN)
        .unwrap()
        .verify(b"note/1", &[5; 32], &signature));
}

#[test]
fn an_account_s_number_is_the_vault_s_number() {
    let path = format!(
        "{}/../psibase_app_keys/vectors/cross.json",
        env!("CARGO_MANIFEST_DIR")
    );
    let file: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    let mut checked = 0;
    for case in file["cases"].as_array().unwrap() {
        assert_eq!(
            number_of(case["account"].as_str().unwrap())
                .unwrap()
                .to_string(),
            case["account_number"].as_str().unwrap()
        );
        for app in case["apps"].as_array().unwrap() {
            assert_eq!(
                number_of(app["app"].as_str().unwrap()).unwrap().to_string(),
                app["app_number"].as_str().unwrap()
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 6);
    assert_eq!(number_of(""), None);
    assert_eq!(number_of("Alice"), None);
    assert_eq!(number_of("chat+1"), None);
    assert_eq!(number_of("-a"), None);
    assert_eq!(
        number_of("abcdefghijklmnopqrstuvwx"),
        Some(0xec95e34669983b00)
    );
    assert_eq!(number_of("abcdefghijklmnopqrstuvwxy"), None);
    assert_eq!(number_of("#ozfpdizuzqoya"), None);
    assert_eq!(chain_id(&"07".repeat(32)), Some(CHAIN));
    assert_eq!(chain_id("07"), None);
}

#[test]
fn the_query_names_only_account_names() {
    let text = query_text(&["alice".into(), "contacts".into()]).unwrap();
    assert_eq!(text, "query { rootsOf(accounts: [\"alice\", \"contacts\"]) { account state roots { version suite encRoot sigRoot } } }");
    for bad in ["", "Alice", "a\"b", "a b", "a}"] {
        assert!(query_text(&[bad.to_string()]).is_err(), "{bad:?}");
    }
    assert!(query_text(&vec!["a".to_string(); 65]).is_err());
    assert!(query_text(&vec!["a".to_string(); 64]).is_ok());
}

#[test]
fn an_answer_is_read_exactly_or_not_at_all() {
    let asked = vec!["alice".to_string(), "bob".to_string(), "nobody".to_string()];
    let e = entry(1, "alice");
    let hex = |bytes: &[u8]| bytes.iter().map(|b| format!("{b:02x}")).collect::<String>();
    let alice = format!(
        r#"{{"account":"alice","state":"roots","roots":{{"version":3,"suite":1,"encRoot":"{}","sigRoot":"{}"}}}}"#,
        hex(&e.enc_root),
        hex(&e.sig_root)
    );
    let bob = r#"{"account":"bob","state":"no-roots","roots":null}"#;
    let nobody = r#"{"account":"nobody","state":"no-account","roots":null}"#;
    let answer = format!(r#"{{"data":{{"rootsOf":[{alice},{bob},{nobody}]}}}}"#);
    let read = read_answer(&asked, &answer).unwrap();
    assert_eq!(
        read[0],
        Entry {
            version: 3,
            ..e.clone()
        }
    );
    assert_eq!(
        (read[1].state, read[2].state),
        (state::NO_ROOTS, state::NO_ACCOUNT)
    );
    assert!(read[1].enc_root.is_empty() && read[1].version == 0);
    // "No roots" comes as its own state: it is told from an account that has them and from an error.
    assert_eq!(read[1].keys("notes", &CHAIN), Err(NoKeys::NoRoots));

    // Fewer rows, another order, a state with the wrong company, a short root, a refusal: errors.
    let bad = [
        format!(r#"{{"data":{{"rootsOf":[{alice},{bob}]}}}}"#),
        format!(r#"{{"data":{{"rootsOf":[{bob},{alice},{nobody}]}}}}"#),
        format!(r#"{{"data":{{"rootsOf":[{alice},{{"account":"bob","state":"roots","roots":null}},{nobody}]}}}}"#),
        format!(r#"{{"data":{{"rootsOf":[{alice},{{"account":"bob","state":"no-roots","roots":{{"version":1,"suite":1,"encRoot":"02","sigRoot":"02"}}}},{nobody}]}}}}"#),
        format!(r#"{{"data":{{"rootsOf":[{alice},{{"account":"bob","state":"maybe","roots":null}},{nobody}]}}}}"#),
        format!(r#"{{"data":{{"rootsOf":[{},{bob},{nobody}]}}}}"#, alice.replace(&hex(&e.enc_root), "0203")),
        r#"{"data":{"rootsOf":null},"errors":[{"message":"permission denied: the key roots are read by a signed-in account"}]}"#.to_string(),
        "not json".to_string(),
    ];
    for answer in bad {
        assert!(read_answer(&asked, &answer).is_err(), "{answer}");
    }
}

#[path = "directory_common/mod.rs"]
mod common;
use contacts_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::envelope::{ERROR, HOST, NEXT, OK};
use psibase_client_plugin::host::{api::args, Update};
use psibase_client_plugin::{rt::testing as broker, Envelope};

fn login(user: &str) {
    broker::reset();
    broker::login(plugin, user, "contacts", &"07".repeat(32));
    broker::sent();
}
fn key(n: u8) -> Vec<u8> {
    entry(n, "alice").keys("chat", &CHAIN).unwrap().sig.to_vec()
}
fn ask(id: u64, version: u32, edited: bool) {
    let account = number_of("alice").unwrap();
    let app = number_of("chat").unwrap();
    let privkey = keys::app_private(&roots_of(version as u8, "alice").1, app).unwrap();
    let context = b"chat.private".to_vec();
    let digest = [2u8; 32];
    let signature = keys::sign_for(
        &privkey,
        &keys::Scope {
            chain_id: CHAIN,
            account,
            app,
        },
        &context,
        &digest,
    )
    .unwrap()
    .to_vec();
    let digest = if edited { [1; 32] } else { digest };
    broker::request(
        plugin,
        "notes",
        id,
        "verify_app",
        psio::to_pssz(&(account, app, version, context, digest, signature)),
    );
}
fn request(sent: &[Envelope], name: &str) -> u64 {
    let mut calls = sent.iter().filter(|m| m.method == name && m.to == HOST);
    let id = calls.next().unwrap().request;
    assert!(calls.next().is_none());
    id
}
fn query(sent: &[Envelope], version: u32) -> u64 {
    let id = request(sent, "query");
    let msg = sent.iter().find(|m| m.request == id).unwrap();
    let arg: args::query = psio::from_pssz(&msg.body).unwrap();
    assert_eq!(
        arg.request.content_type,
        "application/x-psibase-signing-keys"
    );
    // Neither content, digest nor signature is sent to a host or node.
    assert_eq!(
        arg.request.body,
        psio::to_pssz(&vec![(
            number_of("alice").unwrap(),
            number_of("chat").unwrap(),
            version
        )])
    );
    id
}
fn refresh(sent: &[Envelope], version: u32) -> u64 {
    let id = request(sent, "read_at");
    let msg = sent.iter().find(|m| m.request == id).unwrap();
    let arg: args::read_at = psio::from_pssz(&msg.body).unwrap();
    assert_eq!(arg.at_least, 10);
    assert_eq!(
        arg.request.content_type,
        "application/x-psibase-signing-keys"
    );
    assert_eq!(
        arg.request.body,
        psio::to_pssz(&vec![(
            number_of("alice").unwrap(),
            number_of("chat").unwrap(),
            version
        )])
    );
    id
}
fn answer(id: u64, current: u32, previous: u32) {
    broker::reply(plugin, id, OK, psio::to_pssz(&rows(current, previous)));
}
fn refreshed(id: u64, current: u32, previous: u32) {
    use psibase_client_plugin::stamp::{Stamp, Stamped};
    let got = Stamped {
        body: rows(current, previous),
        block: Some(Stamp {
            number: 10,
            id: String::new(),
        }),
    };
    broker::reply(plugin, id, OK, psio::to_pssz(&got));
}
fn rows(current: u32, previous: u32) -> Vec<u8> {
    let bytes = |n: u32| if n == 0 { vec![] } else { key(n as u8) };
    let rows = vec![(
        number_of("alice").unwrap(),
        number_of("chat").unwrap(),
        current,
        bytes(current),
        previous,
        bytes(previous),
    )];
    psio::to_pssz(&rows)
}
fn status(id: u64, expect: u8) {
    let sent = broker::sent();
    assert_eq!(sent.len(), 1, "unexpected host I/O: {sent:?}");
    assert_eq!(sent[0].in_reply_to, Some(id));
    assert_eq!(sent[0].method, OK);
    assert_eq!(sent[0].body, vec![expect]);
}
fn update(stream: u64, snapshot: bool, events: Vec<Vec<u8>>) {
    broker::reply(
        plugin,
        stream,
        NEXT,
        psio::to_pssz(&Update {
            time: None,
            block: 10,
            answer: snapshot
                .then(|| br#"{"data":{"myPublishedKeys":{"rows":[],"more":false}}}"#.to_vec()),
            events,
        }),
    );
}

#[test]
fn guest_verification_reads_only_the_public_key() {
    login("");
    for (id, version, prior, edited, expected) in [
        (100, 2, 0, false, 1),
        (101, 2, 0, true, 0),
        (102, 1, 1, false, 2),
    ] {
        ask(id, version, edited);
        let sent = broker::sent();
        assert_eq!(sent.len(), 1);
        answer(query(&sent, version), 2, prior);
        status(id, expected);
    }
}
#[test]
fn signing_key_returns_the_published_key_or_a_clear_unpublished_result() {
    login("alice");
    let args = psio::to_pssz(&("alice".to_string(), "chat".to_string()));
    for (id, v) in [(100, 0u32), (101, 1), (102, 1)] {
        broker::request(plugin, "chat", id, "signing_key", args.clone());
        if id != 102 {
            answer(query(&broker::sent(), 0), v, 0);
        }
        let sent = broker::sent();
        assert_eq!(sent.len(), 1);
        assert_eq!(sent[0].in_reply_to, Some(id));
        assert_eq!(
            sent[0].body,
            psio::to_pssz(&(v, if v == 0 { vec![] } else { key(1) }))
        );
    }
    ask(103, 1, false);
    status(103, 1);
}

#[test]
fn one_live_query_rejects_stale_reads_and_follows_rotations_and_reconnections() {
    login("bob");
    ask(100, 1, false);
    ask(101, 1, true);
    let sent = broker::sent();
    assert_eq!(sent.len(), 2);
    let stream = request(&sent, "subscribe");
    let slow = query(&sent, 1);
    update(stream, true, vec![]);
    let fresh = refresh(&broker::sent(), 1);
    answer(slow, 1, 0);
    assert!(broker::sent().is_empty());
    refreshed(fresh, 1, 0);
    let responses = broker::sent();
    assert_eq!(responses.len(), 2);
    for msg in responses {
        assert_eq!(msg.body, vec![u8::from(msg.in_reply_to == Some(100))]);
    }
    update(
        stream,
        false,
        vec![
            common::own_row_published("carol", 4, true),
            common::key_published("alice", "chat", 1, true),
            common::key_published_by("chat", "alice", "chat", 4, true),
        ],
    );
    assert!(broker::sent().is_empty());
    ask(102, 9, false);
    status(102, 0);
    update(
        stream,
        false,
        vec![common::own_row_published("alice", 4, true)],
    );
    let rotation = refresh(&broker::sent(), 1);
    ask(103, 1, false);
    assert!(broker::sent().is_empty());
    refreshed(rotation, 2, 1);
    status(103, 2);
    broker::reply(
        plugin,
        stream,
        ERROR,
        psio::to_pssz(&psibase_client_plugin::failure("host", "offline")),
    );
    let reconnect = request(&broker::sent(), "subscribe");
    for (id, v, edit, expected) in [(104, 2, false, 1), (105, 2, true, 0), (106, 1, false, 2)] {
        ask(id, v, edit);
        status(id, expected);
    }
    update(reconnect, true, vec![]);
    let refresh = refresh(&broker::sent(), 2);
    ask(107, 2, false);
    assert!(broker::sent().is_empty());
    refreshed(refresh, 3, 2);
    status(107, 2);
    ask(108, 3, false);
    status(108, 1);
    login("carol");
    ask(109, 3, false);
    let _ = query(&broker::sent(), 3);
}

fn watch_cards(id: u64) {
    broker::request(
        plugin,
        "profiles",
        id,
        "public_card_events",
        psio::to_pssz(&()),
    );
}

fn card_update(sent: &[Envelope], id: u64) -> Update {
    let mut replies = sent.iter().filter(|m| m.in_reply_to == Some(id));
    let item = replies.next().unwrap();
    assert!(replies.next().is_none());
    assert_eq!(item.method, NEXT);
    psio::from_pssz(&item.body).unwrap()
}

fn card_change() -> Vec<u8> {
    common::body(
        "contacts",
        profiles_core::ui::ProfilesUi::Changed {
            account: common::account("alice"),
            display_name: None,
            bio: None,
            picture: Some(true),
            provider: None,
        },
    )
}

#[test]
fn public_card_reader_joins_existing_signing_feed_without_seeing_keys() {
    login("bob");
    ask(100, 1, false);
    let sent = broker::sent();
    let stream = request(&sent, "subscribe");
    answer(query(&sent, 1), 1, 0);
    status(100, 1);
    update(stream, true, vec![]);
    refreshed(refresh(&broker::sent(), 1), 1, 0);
    assert!(broker::sent().is_empty());

    watch_cards(200);
    let sent = broker::sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(
        card_update(&sent, 200),
        Update {
            time: None,
            block: 10,
            answer: Some(vec![]),
            events: vec![]
        }
    );
    update(
        stream,
        false,
        vec![
            card_change(),
            common::own_row_published("alice", profiles_core::KIND_ROOTS, true),
        ],
    );
    let sent = broker::sent();
    assert_eq!(sent.len(), 2);
    assert_eq!(
        card_update(&sent, 200),
        Update {
            time: None,
            block: 10,
            answer: None,
            events: vec![card_change()]
        }
    );
    let replacement = refresh(&sent, 1);
    ask(101, 1, false);
    assert!(broker::sent().is_empty());
    refreshed(replacement, 2, 1);
    status(101, 2);
    ask(102, 2, false);
    status(102, 1);

    // A private key change alone does not emit a card update.
    update(
        stream,
        false,
        vec![common::key_published("carol", "chat", 1, true)],
    );
    assert!(broker::sent().is_empty());
}

#[test]
fn directory_joins_existing_card_feed_at_its_current_block() {
    use psibase_client_plugin::stamp::{Stamp, Stamped};
    login("bob");
    watch_cards(200);
    let stream = request(&broker::sent(), "subscribe");
    broker::reply(
        plugin,
        stream,
        NEXT,
        psio::to_pssz(&Update {
            time: None,
            block: 7,
            answer: Some(br#"{"data":{"provider":null}}"#.to_vec()),
            events: vec![],
        }),
    );
    assert_eq!(card_update(&broker::sent(), 200).answer, Some(vec![]));
    update(stream, false, vec![]);
    assert_eq!(card_update(&broker::sent(), 200).block, 10);

    ask(100, 1, false);
    let sent = broker::sent();
    let mut directory = None;
    let mut signing = None;
    let mut stale = None;
    for msg in sent {
        match msg.method.as_str() {
            "read_at" => {
                let arg: args::read_at = psio::from_pssz(&msg.body).unwrap();
                assert_eq!(arg.at_least, 10);
                if arg.request.content_type == "application/x-psibase-signing-keys" {
                    assert!(signing.replace(msg.request).is_none());
                } else {
                    assert_eq!(arg.request.body, common::OWN.as_bytes());
                    assert!(directory.replace(msg.request).is_none());
                }
            }
            "query" => stale = Some(msg.request),
            _ => panic!("Unexpected request {}", msg.method),
        }
    }
    if let Some(id) = stale {
        answer(id, 1, 0);
        assert!(broker::sent().is_empty());
    }
    let own = Stamped {
        block: Some(Stamp {
            number: 10,
            id: String::new(),
        }),
        body: br#"{"data":{"myPublishedKeys":{"rows":[],"more":false}}}"#.to_vec(),
    };
    broker::reply(plugin, directory.unwrap(), OK, psio::to_pssz(&own));
    refreshed(signing.unwrap(), 2, 1);
    status(100, 2);
    update(stream, false, vec![card_change()]);
    let sent = broker::sent();
    assert_eq!(sent.len(), 1);
    assert_eq!(card_update(&sent, 200).events, vec![card_change()]);
    ask(101, 2, false);
    status(101, 1);
}
