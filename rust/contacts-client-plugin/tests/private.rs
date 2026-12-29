//! PSSZ integration with a synthetic host. Never use real OS contacts or a key.
mod common;
use common::{Host, VIEW};
use contacts_client_plugin::api::cards::*;
use psibase_client_plugin::rt::testing::advance;
use psio::{from_pssz, to_pssz};

fn sample() -> DeviceCard {
    DeviceCard {
        name: "Alice Example".into(),
        phone: "+1 555 0199".into(),
        email: "alice@example.test".into(),
        street: "1 Test Way\nUnit B".into(),
        city: "Example City".into(),
        region: "MA".into(),
        postal: "01000".into(),
        country: "US".into(),
        os_id: "LOCAL-ONLY-X".into(),
    }
}
fn req(op: u8) -> PrivateRequest {
    PrivateRequest {
        op,
        account: "alice".into(),
        ..Default::default()
    }
}
fn body(q: PrivateRequest) -> Vec<u8> {
    to_pssz(&(to_pssz(&q),))
}
fn run(h: &mut Host, q: PrivateRequest) -> Result<PrivateReply, String> {
    let answer = h.call_on("contacts", VIEW, "private_cards", body(q))?;
    let bytes: Vec<u8> = from_pssz(&answer).unwrap();
    Ok(from_pssz(&bytes).unwrap())
}
fn live(h: &mut Host, id: u64) -> PrivateReply {
    from_pssz(&h.item(id).answer).unwrap()
}
fn save(h: &mut Host) -> u64 {
    run(
        h,
        PrivateRequest {
            card: sample(),
            ..req(SAVE)
        },
    )
    .unwrap()
    .revision
}
fn args(fields: &[&str], why: &str) -> Vec<u8> {
    to_pssz(&(
        fields.iter().map(|s| s.to_string()).collect::<Vec<_>>(),
        why.to_string(),
    ))
}
fn share(h: &mut Host, fields: &[&str]) -> Result<SharedDetails, String> {
    let reply = h.app(
        "shop",
        "request_details",
        args(fields, "Deliver this order"),
    )?;
    Ok(from_pssz(&reply).unwrap())
}
fn allow(h: &mut Host, revision: u64) -> Result<PrivateReply, String> {
    let r = h.requests().remove(0);
    assert_eq!(r.what, "details");
    run(
        h,
        PrivateRequest {
            revision,
            text: r.id,
            ..req(APPROVE)
        },
    )
}

#[test]
fn private_card_sealed_live_reset_and_clear_leave_no_plaintext_rows() {
    let mut h = Host::start();
    let id = h.open(live_query("alice"));
    assert_eq!(live(&mut h, id), PrivateReply::default());
    let rev = save(&mut h);
    let answer = live(&mut h, id);
    assert_eq!(answer.revision, rev);
    assert_eq!(answer.cards, vec![sample()]);
    assert!(h.list().is_empty());
    assert_eq!(h.store.len("PrivateCard"), 1);
    let raw = h
        .store
        .get("PrivateCard", &psio::to_key(&"alice".to_owned()))
        .unwrap();
    for s in ["555", "Example", "LOCAL-ONLY-X", "Unit B"] {
        assert!(!String::from_utf8_lossy(&raw).contains(s));
        assert!(!h.export().contains(s));
    }
    assert!(run(
        &mut h,
        PrivateRequest {
            card: sample(),
            ..req(SAVE)
        }
    )
    .is_err());
    assert!(run(&mut h, req(EXPORT)).is_err());
    let v = run(
        &mut h,
        PrivateRequest {
            revision: rev,
            ..req(EXPORT)
        },
    )
    .unwrap();
    assert!(v.text.contains("FN:Alice Example"));
    assert!(!v.text.contains("LOCAL-ONLY-X"));
    assert!(!v.text.contains("X-PSIBASE"));
    let parsed = run(
        &mut h,
        PrivateRequest {
            text: v.text,
            ..req(IMPORT)
        },
    )
    .unwrap();
    let mut c = sample();
    c.os_id.clear();
    assert_eq!(parsed.cards, vec![c]);
    assert!(h.items(id).is_empty());
    run(
        &mut h,
        PrivateRequest {
            revision: rev,
            ..req(CLEAR)
        },
    )
    .unwrap();
    let empty = live(&mut h, id);
    assert!(empty.cards.is_empty() && empty.revision > rev);
    h.withdraw(id);
    assert!(h.queries.is_empty() && h.profile_calls.is_empty() && h.device_ops.is_empty());
}

#[test]
fn vault_locked_and_cross_application_requests_fail_closed() {
    let mut h = Host::start();
    h.locked = true;
    assert!(run(
        &mut h,
        PrivateRequest {
            card: sample(),
            ..req(SAVE)
        }
    )
    .unwrap_err()
    .contains("vault-locked"));
    assert_eq!(h.store.len("PrivateCard"), 0);
    h.locked = false;
    let rev = save(&mut h);
    h.locked = true;
    assert!(run(&mut h, req(READ)).is_err());
    assert!(run(
        &mut h,
        PrivateRequest {
            revision: rev,
            ..req(EXPORT)
        }
    )
    .is_err());
    for (origin, from) in [
        ("shop", "shop"),
        ("shop", "shop/view"),
        ("shop", VIEW),
        ("contacts", "shop/view"),
    ] {
        for op in [READ, SEARCH, MY_CARD, AVAILABLE, EXPORT, SAVE, CLEAR] {
            assert!(h
                .call_on(origin, from, "private_cards", body(req(op)))
                .is_err());
        }
        assert!(h
            .call_on(origin, from, "live", to_pssz(&(live_query("alice"),)))
            .is_err());
    }
    assert!(h.device_ops.is_empty());
}

#[test]
fn explicit_device_reads_are_staged_and_never_fetch_a_directory() {
    let mut h = Host::start();
    h.device.push(sample());
    assert!(run(&mut h, req(AVAILABLE)).unwrap().cards.is_empty());
    assert!(run(&mut h, req(SEARCH)).is_err());
    assert!(run(&mut h, req(REFRESH)).is_err());
    assert_eq!(run(&mut h, req(MY_CARD)).unwrap().cards[0], sample());
    assert_eq!(
        run(
            &mut h,
            PrivateRequest {
                text: "Alice".into(),
                ..req(SEARCH)
            }
        )
        .unwrap()
        .cards[0],
        sample()
    );
    assert_eq!(
        run(
            &mut h,
            PrivateRequest {
                card: sample(),
                ..req(REFRESH)
            }
        )
        .unwrap()
        .cards[0],
        sample()
    );
    assert_eq!(h.device_ops, vec![0, 1, 2, 3]);
    assert!(h.queries.is_empty() && h.profile_calls.is_empty() && h.vault.is_empty());
    assert_eq!(h.store.len("PrivateCard"), 0);
}

#[test]
fn checkout_releases_one_reviewed_projection_only_to_original_app() {
    let mut h = Host::start();
    let rev = save(&mut h);
    let fields = ["name", "address"];
    assert!(share(&mut h, &fields)
        .unwrap_err()
        .starts_with("needs-user:"));
    let ask = h.requests().remove(0);
    assert_eq!(ask.text, "name,address\nDeliver this order");
    assert_eq!(ask.origin, "shop");
    assert!(h
        .call_on(
            "contacts",
            VIEW,
            "answer_request",
            to_pssz(&(&ask.id, true))
        )
        .is_err());
    assert!(allow(&mut h, rev - 1).is_err());
    allow(&mut h, rev).unwrap();
    assert!(h.requests().is_empty() && h.permissions().is_empty());
    assert!(h
        .call_on(
            "chat",
            "shop",
            "request_details",
            args(&fields, "Deliver this order")
        )
        .is_err());
    let approved = share(&mut h, &fields).unwrap();
    assert_eq!(approved.name, sample().name);
    assert_eq!(approved.street, sample().street);
    assert_eq!(approved.postal, sample().postal);
    assert!(approved.phone.is_empty() && approved.email.is_empty());
    assert!(share(&mut h, &fields)
        .unwrap_err()
        .starts_with("needs-user:"));
    assert!(h.queries.is_empty() && h.profile_calls.is_empty());
}

#[test]
fn changed_purpose_expiry_edits_and_denial_cannot_reuse_consent() {
    let mut h = Host::start();
    let rev = save(&mut h);
    let fields = ["phone"];
    for illegal in [
        vec![],
        vec!["*"],
        vec!["os_id"],
        vec!["phone", "phone"],
        vec!["note"],
    ] {
        assert!(share(&mut h, &illegal).is_err());
    }
    assert!(h
        .app("shop", "request_details", args(&fields, "x\nname"))
        .is_err());
    assert!(h.requests().is_empty());
    assert!(share(&mut h, &fields).is_err());
    assert!(share(&mut h, &["address"]).is_err());
    allow(&mut h, rev).unwrap();
    assert!(h
        .app("shop", "request_details", args(&fields, "A new purpose"))
        .is_err());
    allow(&mut h, rev).unwrap();
    assert!(share(&mut h, &fields).is_err());
    allow(&mut h, rev).unwrap();
    advance(61_000);
    assert!(share(&mut h, &fields).is_err());
    allow(&mut h, rev).unwrap();
    let mut card = sample();
    card.phone.clear();
    let next = run(
        &mut h,
        PrivateRequest {
            revision: rev,
            card,
            ..req(SAVE)
        },
    )
    .unwrap();
    assert!(share(&mut h, &fields).is_err());
    assert!(allow(&mut h, next.revision).is_err());
    let ask = h.requests().remove(0);
    h.view("answer_request", to_pssz(&(&ask.id, false)));
    assert!(share(&mut h, &fields).unwrap_err().contains("declined"));
    assert!(h.requests().is_empty());
}

#[test]
fn linked_contact_removal_erases_vault_record_and_prevents_resurrection() {
    let mut h = Host::start();
    let mut q = PrivateRequest {
        card: sample(),
        account: "bob".into(),
        ..req(SAVE)
    };
    assert!(run(&mut h, q.clone()).is_err());
    assert!(h.add("bob", "Robert", "").done());
    let rev = run(&mut h, q.clone()).unwrap().revision;
    assert!(h.remove("bob").done());
    assert_eq!(h.store.len("PrivateCard"), 0);
    assert!(h.add("bob", "Robert", "").done());
    q.revision = rev;
    assert!(run(&mut h, q).is_err());
    assert!(run(
        &mut h,
        PrivateRequest {
            account: "bob".into(),
            ..req(READ)
        }
    )
    .unwrap()
    .cards
    .is_empty());
}

#[test]
fn blocking_an_unsaved_account_is_not_a_contact_or_a_shared_note() {
    let mut h = Host::start();
    let list = h.open(blocked_query(""));
    let selected = h.open(blocked_query("bob"));
    assert!(from_pssz::<Vec<String>>(&h.item(list).answer)
        .unwrap()
        .is_empty());
    assert!(!live(&mut h, selected).available);
    let mut q = PrivateRequest {
        account: "bob".into(),
        text: "Private reason for Bob".into(),
        ..req(BLOCK)
    };
    let rev = run(&mut h, q.clone()).unwrap().revision;
    assert!(h.list().is_empty() && h.queries.is_empty() && h.permissions().is_empty());
    assert_eq!(
        from_pssz::<Vec<String>>(&h.item(list).answer).unwrap(),
        vec!["bob"]
    );
    assert_eq!(live(&mut h, selected).text, q.text);
    assert!(!String::from_utf8_lossy(
        &h.store
            .get("BlockedAccount", &psio::to_key(&q.account))
            .unwrap()
    )
    .contains(&q.text));
    assert!(!h.export().contains("bob"));
    assert!(h.app("shop", "is_blocked", to_pssz(&("bob",))).is_err());
    assert!(h.app("shop", "has_blocks", to_pssz(&())).is_err());
    assert!(h
        .app("shop", "live", to_pssz(&(blocked_query(""),)))
        .is_err());
    assert!(h
        .app("shop", "live", to_pssz(&(blocked_query("bob"),)))
        .is_err());
    assert!(run(&mut h, req(BLOCK)).is_err());
    assert!(run(&mut h, q.clone()).is_err());
    q.revision = rev;
    q.text = "New private reason".into();
    let result = run(&mut h, q.clone()).unwrap();
    assert_eq!(live(&mut h, selected).text, q.text);
    assert!(h.items(list).is_empty());
    q.op = UNBLOCK;
    assert!(run(&mut h, q.clone()).is_err());
    q.revision = result.revision;
    run(&mut h, q).unwrap();
    assert!(!live(&mut h, selected).available);
    assert!(from_pssz::<Vec<String>>(&h.item(list).answer)
        .unwrap()
        .is_empty());
    assert_eq!(h.store.len("BlockedAccount"), 0);
    h.withdraw(list);
    h.withdraw(selected);
}

#[test]
fn saved_contact_keeps_note_and_loses_trust_while_blocked() {
    let mut h = Host::start();
    assert!(h.add("bob", "B", "My own note").done());
    let _ = h.app("filter", "request_trust", to_pssz(&())).unwrap_err();
    let ask = h.requests().remove(0);
    h.view("answer_request", to_pssz(&(ask.id, true)));
    let check = |h: &mut Host, name: &str| -> bool {
        let bytes = h
            .call_on("wiki", "filter", name, to_pssz(&("bob",)))
            .unwrap();
        from_pssz(&bytes).unwrap()
    };
    assert!(check(&mut h, "is_contact"));
    let r = run(
        &mut h,
        PrivateRequest {
            account: "bob".into(),
            ..req(BLOCK)
        },
    )
    .unwrap();
    assert!(h.app("filter","is_blocked",to_pssz(&("bob",))).is_err());
    assert!(h.call_on("contacts", VIEW, "set_annotation_access", to_pssz(&("filter",true))).is_err());
    h.view("card_access",to_pssz(&(to_pssz(&("filter",true,true)),)));
    assert!(check(&mut h, "is_blocked"));
    assert!(!check(&mut h, "is_contact"));
    assert_eq!(h.contact("bob").unwrap().note, "My own note");
    assert!(h.edit("bob", "B", "Updated personal note").done());
    run(
        &mut h,
        PrivateRequest {
            account: "bob".into(),
            revision: r.revision,
            ..req(UNBLOCK)
        },
    )
    .unwrap();
    assert!(check(&mut h, "is_contact"));
    assert!(!check(&mut h, "is_blocked"));
    assert_eq!(h.contact("bob").unwrap().note, "Updated personal note");
}

#[test]
fn installed_providers_are_filtered_and_grants_belong_to_the_caller() {
    let mut h = Host::start();
    let providers: Vec<String> = from_pssz(&h.view("app_providers", to_pssz(&()))).unwrap();
    assert_eq!(providers, ["planner", "example"]);
    assert!(h.add("bob", "B", "Private").done());
    for app in ["planner", "example"] {
        assert!(!from_pssz::<bool>(&h.app(app, "trust_allowed", to_pssz(&())).unwrap()).unwrap());
        assert!(h
            .call_on("wiki", app, "request_trust", to_pssz(&()))
            .is_err());
        assert!(h.requests().is_empty());
        assert!(h
            .app(app, "request_trust", to_pssz(&()))
            .unwrap_err()
            .starts_with("needs-user:"));
        let ask = h.requests().remove(0);
        assert_eq!(ask.app, app);
        h.view("answer_request", to_pssz(&(ask.id, true)));
        assert!(from_pssz::<bool>(&h.app(app, "is_contact", to_pssz(&("bob",))).unwrap()).unwrap());
        assert!(h.app(app, "is_blocked", to_pssz(&("bob",))).is_err());
    }
    h.view("revoke", to_pssz(&("planner/trust",)));
    for (app, allowed) in [("example", true), ("planner", false)] {
        assert_eq!(
            from_pssz::<bool>(
                &h.call_on("wiki", app, "is_contact", to_pssz(&("bob",)))
                    .unwrap()
            )
            .unwrap(),
            allowed
        );
    }
}
