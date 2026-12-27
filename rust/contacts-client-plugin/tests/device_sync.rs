//! Supervisor commits rows even when Contacts has no view. The plugin
//! receives just the affected keys, never the remote row values.
mod common;

use common::*;
use contacts_client_plugin::{api::problem, Kept};
use psibase_client_plugin::store::Write;

fn commit(host: &mut Host, account: &str, nickname: Option<&str>) {
    let row = nickname.map(|nickname| {
        psio::to_pssz(&Kept {
            account: account.to_string(),
            nickname: nickname.to_string(),
            note: "A private note".to_string(),
            added_at: 123,
        })
    });
    assert!(host.store.apply(&[Write {
        table: "Contact".to_string(),
        key: psio::to_key(account),
        value: row,
        ..Write::default()
    }]));
}

fn change(table: &str, accounts: &[&str]) -> Vec<u8> {
    let keys: Vec<_> = accounts.iter().map(|name| psio::to_key(*name)).collect();
    psio::to_pssz(&(table.to_string(), keys))
}

#[test]
fn cold_sync_needs_no_view_or_query_and_first_open_reads_the_local_table() {
    let mut host = Host::start();
    commit(&mut host, "bob", Some("At work"));
    host.view("shared_changed", change("Contact", &["bob"]));
    assert!(host.gets.is_empty() && host.ranges.is_empty() && host.queries.is_empty());
    assert_eq!(host.events("contacts_changed"), 0);
    assert_eq!(host.status().contacts, 1);
    assert_eq!(host.resolve("At work").as_deref(), Some("bob"));
    assert_eq!(host.ranged("Contact"), 1);
    assert!(host.queries.is_empty());
}

#[test]
fn warm_cache_reads_only_changed_keys_and_wakes_live_views_on_real_changes() {
    let mut host = Host::start();
    host.show_profiles(false).unwrap();
    let watch = Prepared::new(STATUS);
    let request = host.open(watch.request("{}"));
    let count = |item: psibase_client_plugin::live::Live| {
        watch.read(&item.answer)["data"]["status"]["contacts"]
            .as_u64()
            .unwrap()
    };
    assert_eq!(count(host.item(request)), 0);
    host.ranges.clear();
    host.gets.clear();
    commit(&mut host, "bob", Some("A colleague"));
    commit(&mut host, "dave", Some("A friend"));
    let changed = change("Contact", &["bob", "dave"]);
    host.view("shared_changed", changed.clone());
    assert_eq!(count(host.item(request)), 2);
    assert_eq!(host.gets, ["Contact", "Contact"]);
    assert_eq!(host.events("contacts_changed"), 1);

    // A duplicate delivery must not create more view events.
    host.view("shared_changed", changed);
    assert!(host.items(request).is_empty());
    assert_eq!(host.events("contacts_changed"), 0);

    commit(&mut host, "bob", Some("Work buddy"));
    host.view("shared_changed", change("Contact", &["bob"]));
    assert_eq!(host.resolve("Work buddy").as_deref(), Some("bob"));
    assert_eq!(host.resolve("A colleague"), None);
    assert_eq!(host.events("contacts_changed"), 1);
    assert!(host.items(request).is_empty(), "count unchanged");

    commit(&mut host, "bob", None);
    host.view("shared_changed", change("Contact", &["bob"]));
    assert_eq!(count(host.item(request)), 1);
    assert_eq!(host.resolve("Work buddy"), None);
    assert_eq!(host.events("contacts_changed"), 1);
    assert!(host.ranges.is_empty());
    assert!(host.queries.is_empty());
    host.withdraw(request);
}

#[test]
fn invalidation_never_grants_access_or_uses_foreign_or_malformed_keys() {
    let mut host = Host::start();
    host.status();
    host.gets.clear();
    let change_bob = change("Contact", &["bob"]);
    assert!(host
        .app("shop", "shared_changed", change_bob.clone())
        .is_err());
    assert!(host
        .call_on("shop", VIEW, "shared_changed", change_bob)
        .is_err());
    host.view("shared_changed", change("Permission", &["shop"]));
    host.view("shared_changed", change("Contact", &["bad account name"]));
    host.view(
        "shared_changed",
        psio::to_pssz(&("Contact".to_string(), vec![vec![255u8]])),
    );
    assert!(host.gets.is_empty());
    assert!(host.permissions().is_empty());
    assert_eq!(host.events("contacts_changed"), 0);
}

#[test]
fn independently_assigned_nicknames_are_ambiguous_until_the_user_renames_one() {
    let mut host = Host::start();
    assert!(host.add("bob", "My friend", "").done());
    commit(&mut host, "dave", Some("My Friend"));
    host.view("shared_changed", change("Contact", &["dave"]));
    assert_eq!(host.status().contacts, 2);
    assert!(host
        .call_on("contacts", VIEW, "resolve", one("my friend"))
        .is_err());
    assert_eq!(host.resolve("bob").as_deref(), Some("bob"));
    assert_eq!(
        host.add("erin", "MY FRIEND", "").problem,
        problem::NICKNAME_TAKEN
    );
    assert!(host.edit("dave", "Team lead", "").done());
    assert_eq!(host.resolve("my friend").as_deref(), Some("bob"));
    assert_eq!(host.resolve("team lead").as_deref(), Some("dave"));
}

#[test]
fn malformed_rows_are_isolated_without_erasing_data_or_showing_the_wrong_account() {
    let mut host = Host::start();
    let invalid = |key: &str, value: Vec<u8>| Write {
        table: "Contact".to_string(),
        key: psio::to_key(key),
        value: Some(value),
        ..Write::default()
    };
    commit(&mut host, "bob", Some("Work buddy"));
    let bob = host.store.get("Contact", &psio::to_key("bob")).unwrap();
    commit(&mut host, "erin", Some("Bad\nname"));
    assert!(host
        .store
        .apply(&[invalid("carol", vec![0xff]), invalid("dave", bob.clone()),]));
    assert_eq!(host.status().contacts, 1);
    assert_eq!(host.resolve("Work buddy").as_deref(), Some("bob"));
    assert!(host.contact("carol").is_none());
    assert!(host.contact("dave").is_none());
    assert!(host.contact("erin").is_none());
    assert_eq!(host.store.len("Contact"), 4);

    assert!(host.store.apply(&[invalid("bob", vec![0xff])]));
    host.view("shared_changed", change("Contact", &["bob"]));
    assert_eq!(host.status().contacts, 0);
    assert!(host.store.apply(&[invalid("bob", bob)]));
    host.view("shared_changed", change("Contact", &["bob"]));
    assert_eq!(host.status().contacts, 1);
}
