//! Sealed owner-only photo overrides, independent of all public profile
//! and private postal fields. The synthetic vault stores opaque handles.
mod common;
use common::{Host, VIEW};
use psio::{from_pssz, to_pssz};

const JPEG: &[u8] = &[255, 216, 255, 0, 55, 70, 15, 0, 33, 15, 255, 217];

fn query(user: &str) -> Vec<u8> {
    let mut query = b"CP01".to_vec();
    query.extend_from_slice(user.as_bytes());
    query
}
fn body(user: &str, rev: u64, op: u8, image: &[u8]) -> Vec<u8> {
    let mut request = b"CP01".to_vec();
    request.extend_from_slice(&to_pssz(&(user.to_string(), rev, op, image.to_vec())));
    to_pssz(&(request,))
}
fn photo(
    host: &mut Host,
    user: &str,
    rev: u64,
    op: u8,
    image: &[u8],
) -> Result<(u64, Vec<u8>), String> {
    let r = host.call_on(
        "contacts",
        VIEW,
        "private_cards",
        body(user, rev, op, image),
    )?;
    let response = from_pssz::<Vec<u8>>(&r).unwrap();
    Ok(from_pssz(&response).unwrap())
}
fn item(host: &mut Host, id: u64) -> (u64, Vec<u8>) {
    let item = host.item(id);
    assert_eq!((item.followed, item.pending, item.block), (true, false, 0));
    from_pssz(&item.answer).unwrap()
}

#[test]
fn binary_photo_watch_receives_only_sealed_owner_changes_and_clear_keeps_a_revision() {
    let mut h = Host::start();
    let watch = h.open(query("alice"));
    assert_eq!(item(&mut h, watch), (0, vec![]));
    let mut jpeg = vec![43; 64 * 1024];
    jpeg[..3].copy_from_slice(&JPEG[..3]);
    jpeg[65534..].copy_from_slice(&[255, 217]);
    let (rev, reply) = photo(&mut h, "alice", 0, 1, &jpeg).unwrap();
    assert_eq!(reply, jpeg);
    assert_eq!(item(&mut h, watch), (rev, jpeg.clone()));
    assert_eq!(photo(&mut h, "alice", 0, 0, &[]).unwrap(), (rev, jpeg));
    assert!(photo(&mut h, "alice", 0, 1, JPEG).is_err());
    assert_eq!(h.store.len("PrivatePhoto"), 1);
    let raw = h
        .store
        .get("PrivatePhoto", &psio::to_key(&"alice".to_string()))
        .unwrap();
    assert!(raw.len() < 512);
    assert_eq!(h.store.len("PrivateCard"), 0);
    assert_eq!(h.store.len("Contact"), 0);
    let (cleared, bytes) = photo(&mut h, "alice", rev, 2, &[]).unwrap();
    assert!(cleared > rev && bytes.is_empty());
    assert_eq!(item(&mut h, watch), (cleared, vec![]));
    assert!(photo(&mut h, "alice", rev, 1, JPEG).is_err());
    assert!(h.queries.is_empty() && h.submitted.is_empty() && h.moderated.is_empty());
    assert!(h.checked.is_empty() && h.profile_calls.is_empty() && h.device_ops.is_empty());
    h.withdraw(watch);
}

#[test]
fn photos_do_not_escape_through_regular_card_export_contact_fields_or_app_calls() {
    let mut h = Host::start();
    assert!(photo(&mut h, "bob", 0, 1, JPEG).is_err());
    assert!(h.add("bob", "Bobby", "Local note").done());
    let app_calls = h.queries.len();
    let owner = h.open(query("alice"));
    item(&mut h, owner);
    let watch = h.open(query("bob"));
    item(&mut h, watch);
    let (revision, _) = photo(&mut h, "bob", 0, 1, JPEG).unwrap();
    assert_eq!(item(&mut h, watch), (revision, JPEG.to_vec()));
    assert!(h.items(owner).is_empty());
    assert_eq!(h.queries.len(), app_calls);
    for (origin, sender) in [
        ("shop", "shop"),
        ("shop", VIEW),
        ("contacts", "shop"),
        ("contacts", "shop/view"),
    ] {
        assert!(h
            .call_on(
                origin,
                sender,
                "private_cards",
                body("bob", revision, 0, &[])
            )
            .is_err());
        assert!(h
            .call_on(
                origin,
                sender,
                "private_cards",
                body("bob", revision, 2, &[])
            )
            .is_err());
        assert!(h
            .call_on(origin, sender, "live", to_pssz(&(query("bob"),)))
            .is_err());
    }
    assert!(h
        .app(
            "shop",
            "read_contact_field",
            to_pssz(&("bob".to_string(), "photo".to_string()))
        )
        .is_err());
    assert!(h
        .app(
            "shop",
            "request_details",
            to_pssz(&(vec!["photo".to_string()], "picture".to_string()))
        )
        .is_err());
    let export = h.export();
    assert!(export.contains("Bobby") && !export.to_ascii_lowercase().contains("photo"));
    assert!(h.remove("bob").done());
    assert_eq!(h.store.len("PrivatePhoto"), 0);
    assert!(h.add("bob", "", "").done());
    assert_eq!(photo(&mut h, "bob", 0, 0, &[]).unwrap(), (0, vec![]));
}

#[test]
fn malformed_wrong_format_oversize_locked_and_swapped_records_fail_closed() {
    let mut h = Host::start();
    let mut large = vec![0; 65537];
    large[..3].copy_from_slice(&[255, 216, 255]);
    large[65535..].copy_from_slice(&[255, 217]);
    for (op, image) in [
        (0, JPEG),
        (1, b"not jpeg".as_slice()),
        (1, &large[..]),
        (2, JPEG),
        (3, JPEG),
    ] {
        assert!(photo(&mut h, "alice", 0, op, image).is_err());
    }
    assert!(h.vault.is_empty());
    h.locked = true;
    assert!(photo(&mut h, "alice", 0, 1, JPEG).is_err());
    h.locked = false;
    photo(&mut h, "alice", 0, 1, JPEG).unwrap();
    h.locked = true;
    assert!(photo(&mut h, "alice", 0, 0, &[]).is_err());
    h.locked = false;
    let (version, owner, _, rev, image): (u8, String, String, u64, Vec<u8>) =
        from_pssz(&h.vault[0].1).unwrap();
    h.vault[0].1 = to_pssz(&(version, owner, "bob".to_string(), rev, image));
    assert!(photo(&mut h, "alice", 0, 0, &[]).is_err());
    assert!(h.checked.is_empty() && h.submitted.is_empty());
}

#[test]
fn robot_preference_is_separate_from_profile_visibility_and_works_without_vault_access() {
    let mut h = Host::start();
    h.locked = true;
    let watch = h.open(query(""));
    assert_eq!(item(&mut h, watch), (0, Vec::new()));
    assert_eq!(photo(&mut h, "", 0, 3, &[]).unwrap(), (1, vec![]));
    assert_eq!(item(&mut h, watch), (1, Vec::new()));
    h.show_profiles(false).unwrap();
    assert_eq!(photo(&mut h, "", 0, 0, &[]).unwrap(), (1, vec![]));
    assert_eq!(photo(&mut h, "", 0, 4, &[]).unwrap(), (0, vec![]));
    assert_eq!(item(&mut h, watch), (0, Vec::new()));
    assert!(!h.status().profiles_on);
    assert!(photo(&mut h, "", 0, 1, JPEG).is_err());
    assert!(photo(&mut h, "alice", 0, 3, &[]).is_err());
    assert!(photo(&mut h, "", 0, 4, JPEG).is_err());
    assert!(h.vault.is_empty() && h.queries.is_empty() && h.submitted.is_empty());
    assert_eq!(h.store.len("Setting"), 2);
}
