//! Exercise direct PSSZ field calls and the Contacts view's permission
//! LiveQueries against the same local host and store as the other suites.
mod common;

use common::{one, Host, VIEW};
use contacts_client_plugin::api::what;
use psibase_client_plugin::store::Store;
use psio::{from_pssz, to_pssz};

fn allowed(h: &mut Host, app: &str, account: &str, field: &str) -> bool {
    from_pssz(
        &h.app(app, "contact_field_allowed", to_pssz(&(account, field)))
            .unwrap(),
    )
    .unwrap()
}

fn read(h: &mut Host, app: &str, account: &str, field: &str) -> Result<Option<String>, String> {
    // The Contacts view can open its own Profiles query when displaying
    // requests. A direct field read never opens one or consults the chain.
    let activity = |h: &Host| {
        (
            h.queries.len(),
            h.profile_opens.len(),
            h.profile_calls.len(),
            h.subscriptions.len(),
        )
    };
    let before = activity(h);
    let reply = h.app(app, "read_contact_field", to_pssz(&(account, field)));
    assert_eq!(activity(h), before);
    reply.map(|body| from_pssz(&body).unwrap())
}

fn ask(h: &mut Host, app: &str, account: &str, field: &str) -> String {
    let error = read(h, app, account, field).unwrap_err();
    let requests = h.requests();
    assert_eq!(requests.len(), 1);
    let row = &requests[0];
    assert_eq!(
        (&*row.app, &*row.origin, &*row.what),
        (app, app, what::FIELD)
    );
    assert_eq!(row.text, format!("{account}\n{field}"));
    assert!(
        error.starts_with(&format!("needs-user: contacts {}:", row.id)),
        "{error}"
    );
    assert_eq!(
        h.told.last(),
        Some(&("present".into(), what::FIELD.into(), row.id.clone()))
    );
    row.id.clone()
}

fn decide(h: &mut Host, app: &str, account: &str, field: &str, allow: bool) {
    let id = ask(h, app, account, field);
    h.view("answer_request", to_pssz(&(&id, allow)));
    assert!(h.requests().is_empty());
    assert_eq!(allowed(h, app, account, field), allow);
}

#[test]
fn grants_follow_one_app_account_and_field_and_can_be_revoked_separately() {
    let mut h = Host::start();
    assert!(h.add("bob", "B", "Call before six").done());
    assert!(h.add("carol", "C", "Weekends").done());
    h.queries.clear();
    assert!(!allowed(&mut h, "mail", "bob", "nickname"));
    assert!(h.told.is_empty());
    let id = ask(&mut h, "mail", "bob", "nickname");
    assert!(h
        .app("mail", "answer_request", to_pssz(&(&id, true)))
        .is_err());
    assert!(!allowed(&mut h, "mail", "bob", "nickname"));
    h.view("answer_request", to_pssz(&(&id, true)));
    assert_eq!(
        read(&mut h, "mail", "bob", "nickname").unwrap().as_deref(),
        Some("B")
    );
    for (app, who, field) in [
        ("chat", "bob", "nickname"),
        ("mail", "carol", "nickname"),
        ("mail", "bob", "note"),
        ("mail", "bob", "added_at"),
    ] {
        assert!(!allowed(&mut h, app, who, field));
    }
    assert!(h.requests().is_empty());
    assert!(!from_pssz::<bool>(&h.app("mail", "resolve_allowed", to_pssz(&())).unwrap()).unwrap());
    decide(&mut h, "mail", "bob", "note", true);
    decide(&mut h, "chat", "bob", "added_at", true);
    let timestamp = h.contact("bob").unwrap().added_at.to_string();
    assert_eq!(
        read(&mut h, "chat", "bob", "added_at").unwrap(),
        Some(timestamp)
    );
    let grant = h
        .permissions()
        .into_iter()
        .find(|g| g.app == "mail/field/bob/nickname")
        .unwrap();
    assert_eq!(grant.what, what::FIELD);
    h.view("revoke", one(&grant.app));
    assert!(!allowed(&mut h, "mail", "bob", "nickname"));
    assert_eq!(
        read(&mut h, "mail", "bob", "note").unwrap().as_deref(),
        Some("Call before six")
    );
    assert!(allowed(&mut h, "chat", "bob", "added_at"));
    ask(&mut h, "mail", "bob", "nickname");
    assert!(h.queries.is_empty() && h.profile_calls.is_empty());
    assert!(h.submitted.is_empty());
}

#[test]
fn resolve_and_membership_grants_do_not_authorize_a_contact_field() {
    let mut h = Host::start();
    assert!(h.add("bob", "Buddy", "Work").done());
    for (method, kind, args) in [
        ("resolve", what::RESOLVE, one("Buddy")),
        ("request_trust", what::TRUST, to_pssz(&())),
    ] {
        let error = h.app("planner", method, args).unwrap_err();
        let request = h.requests().pop().unwrap();
        assert_eq!(request.what, kind);
        assert!(error.starts_with("needs-user:"));
        h.view("answer_request", to_pssz(&(request.id, true)));
    }
    let resolved = h.app("planner", "resolve", one("Buddy")).unwrap();
    assert_eq!(
        from_pssz::<Option<String>>(&resolved).unwrap().as_deref(),
        Some("bob")
    );
    assert!(from_pssz::<bool>(&h.app("planner", "is_contact", one("bob")).unwrap()).unwrap());
    assert!(!allowed(&mut h, "planner", "bob", "nickname"));
    decide(&mut h, "planner", "bob", "note", false);
    let prompts = h.told.len();
    assert!(read(&mut h, "planner", "bob", "note")
        .unwrap_err()
        .starts_with("declined:"));
    assert_eq!(h.told.len(), prompts);
    decide(&mut h, "planner", "bob", "nickname", true);
    assert!(!allowed(&mut h, "planner", "bob", "note"));
}

#[test]
fn an_unrelated_request_cannot_change_the_scope_of_the_pending_choice() {
    let mut h = Host::start();
    assert!(h.add("bob", "Buddy", "Work").done());
    let id = ask(&mut h, "chat", "bob", "nickname");
    assert_eq!(ask(&mut h, "chat", "bob", "nickname"), id);
    let prompts = h.told.len();
    for (who, field) in [("bob", "note"), ("carol", "nickname")] {
        assert!(read(&mut h, "chat", who, field).is_err());
    }
    assert_eq!(h.told.len(), prompts);
    h.view("answer_request", to_pssz(&(id, true)));
    assert!(allowed(&mut h, "chat", "bob", "nickname"));
    assert!(!allowed(&mut h, "chat", "bob", "note"));
    assert!(!allowed(&mut h, "chat", "carol", "nickname"));
}

#[test]
fn only_direct_signed_in_plugins_can_check_or_use_a_grant() {
    let mut h = Host::start();
    assert!(h.add("bob", "", "Private").done());
    decide(&mut h, "chat", "bob", "note", true);
    let prompts = h.told.len();
    for method in ["read_contact_field", "contact_field_allowed"] {
        for (origin, sender) in [
            ("mail", "chat"),
            ("chat", "mail"),
            ("chat", "chat/view"),
            ("contacts", VIEW),
        ] {
            assert!(h
                .call_on(origin, sender, method, to_pssz(&("bob", "note")))
                .is_err());
        }
        for (who, field) in [
            (" Bob ", "note"),
            ("bob", "picture"),
            ("bob", "note\nadded_at"),
            ("bob", "*"),
        ] {
            assert!(h.app("chat", method, to_pssz(&(who, field))).is_err());
        }
    }
    assert_eq!(h.told.len(), prompts);
    assert!(h.requests().is_empty());
    assert_eq!(
        read(&mut h, "chat", "bob", "note").unwrap().as_deref(),
        Some("Private")
    );
}

#[test]
fn signed_out_access_is_refused_without_a_prompt() {
    let mut h = Host::start_as("", Store::default());
    for method in ["read_contact_field", "contact_field_allowed"] {
        assert!(h.app("chat", method, to_pssz(&("bob", "note"))).is_err());
    }
    assert!(h.told.is_empty());
}

#[test]
fn removal_clears_every_grant_and_pending_request_for_just_that_person() {
    let mut h = Host::start();
    assert!(h.add("bob", "B", "Old").done());
    assert!(h.add("carol", "C", "Other").done());
    decide(&mut h, "chat", "bob", "note", true);
    decide(&mut h, "mail", "bob", "nickname", true);
    decide(&mut h, "chat", "carol", "note", true);
    let id = ask(&mut h, "mail", "bob", "note");
    assert!(h.remove("bob").done());
    assert!(h.requests().is_empty());
    assert_eq!(h.permissions().len(), 1);
    assert!(h.add("bob", "B", "New").done());
    assert!(h
        .call_on("contacts", VIEW, "answer_request", to_pssz(&(id, true)))
        .is_err());
    std::thread::spawn(move || {
        let mut h = Host::start_with(h.store);
        assert!(!allowed(&mut h, "chat", "bob", "note"));
        assert!(!allowed(&mut h, "mail", "bob", "nickname"));
        assert_eq!(
            read(&mut h, "chat", "carol", "note").unwrap().as_deref(),
            Some("Other")
        );
        ask(&mut h, "chat", "bob", "note");
    })
    .join()
    .unwrap();
}

#[test]
fn approval_while_deletion_is_pending_requires_a_fresh_deletion() {
    let mut h = Host::start();
    assert!(h.add("bob", "Buddy", "Old").done());
    let id = ask(&mut h, "chat", "bob", "note");

    // Both operations see a pending request and no grant. Apply the
    // approval first. Removing from the old snapshot would miss the grant.
    h.hold_writes = true;
    let approval = h.send("contacts", VIEW, "answer_request", to_pssz(&(&id, true)));
    let deletion = h.send("contacts", VIEW, "remove", one("bob"));
    assert_eq!(h.held_writes.len(), 2);
    h.release_writes();
    h.reply(approval).unwrap().unwrap();
    assert!(h.reply(deletion).unwrap().is_err());
    assert!(allowed(&mut h, "chat", "bob", "note"));
    assert!(h.remove("bob").done());
    assert!(h.add("bob", "Buddy", "New").done());
    assert!(!allowed(&mut h, "chat", "bob", "note"));
    ask(&mut h, "chat", "bob", "note");
}

#[test]
fn my_card_is_visible_only_as_a_virtual_card_until_saved() {
    let mut h = Host::start();
    let card = h.contact("alice").unwrap();
    assert_eq!(card.account, "alice");
    assert!(card.nickname.is_empty() && card.note.is_empty());
    assert!(h.list().is_empty() && h.contact("bob").is_none());
    assert_eq!(h.status().contacts, 0);
    assert_eq!(h.store.len("Contact"), 0);
    assert!(!h.export().contains("alice"));
    for account in ["alice", "bob"] {
        let id = ask(&mut h, "chat", account, "note");
        assert!(h
            .call_on("contacts", VIEW, "answer_request", to_pssz(&(&id, true)))
            .is_err());
        h.view("answer_request", to_pssz(&(id, false)));
        assert!(!allowed(&mut h, "chat", account, "note"));
    }
    assert!(h.permissions().is_empty());
}

fn annotations(h: &mut Host, app: &str) -> bool {
    from_pssz(&h.view("annotation_access", one(app))).unwrap()
}

#[test]
fn annotation_is_an_explicit_viewer_choice_separate_from_membership_and_field_access() {
    let mut h = Host::start();
    assert!(h.add("bob", "Buddy", "Private").done());
    assert!(!annotations(&mut h, "planner"));
    let grant = to_pssz(&("planner", true));
    for (method, body) in [
        ("annotation_access", one("planner")),
        ("set_annotation_access", grant.clone()),
        ("card_access", to_pssz(&(grant.clone(),))),
    ] {
        assert!(h.app("planner", method, body.clone()).is_err());
        assert!(h.call_on("planner", VIEW, method, body).is_err());
    }
    assert!(h.permissions().is_empty());
    assert!(from_pssz::<bool>(&h.view("set_annotation_access", grant)).unwrap());
    assert!(annotations(&mut h, "planner"));
    assert!(!annotations(&mut h, "example"));
    assert!(!from_pssz::<bool>(&h.app("planner", "trust_allowed", to_pssz(&())).unwrap()).unwrap());
    assert!(!allowed(&mut h, "planner", "bob", "note"));
    assert!(!allowed(&mut h, "planner", "bob", "nickname"));
    let granted = h.permissions().pop().unwrap();
    assert_eq!(
        (granted.app.as_str(), granted.what.as_str()),
        ("planner/annotate", what::ANNOTATE)
    );
    assert!(h.app("planner", "request_trust", to_pssz(&())).is_err());
    let ask = h.requests().pop().unwrap();
    h.view("answer_request", to_pssz(&(ask.id, true)));
    h.view("revoke", one(&granted.app));
    assert!(!annotations(&mut h, "planner"));
    assert!(from_pssz::<bool>(&h.app("planner", "is_contact", one("bob")).unwrap()).unwrap());
    assert_eq!(h.permissions().len(), 1);
}

#[test]
fn annotation_binary_web_transport_round_trips_and_denies_malformed_requests() {
    let mut h = Host::start();
    let mut state = vec![3];
    state.extend(to_pssz(&"example".to_string()));
    let status = |h: &mut Host| -> bool {
        let body = h.view("app_panel", to_pssz(&(state.clone(),)));
        from_pssz(&from_pssz::<Vec<u8>>(&body).unwrap()).unwrap()
    };
    assert!(!status(&mut h));
    for enabled in [true, true, false, false] {
        let body = h.view("card_access", to_pssz(&(to_pssz(&("example", enabled)),)));
        assert_eq!(from_pssz::<Vec<u8>>(&body).unwrap(), to_pssz(&enabled));
        assert_eq!(status(&mut h), enabled);
    }
    for app in ["host", "contacts", "notinstalled", "example/trust", "invalid name", ""] {
        assert!(h
            .call_on(
                "contacts",
                VIEW,
                "set_annotation_access",
                to_pssz(&(app, true))
            )
            .is_err());
    }
    assert!(h
        .call_on("contacts", VIEW, "card_access", to_pssz(&(vec![0u8; 129],)))
        .is_err());
    assert!(h.queries.is_empty() && h.requests().is_empty());
}
