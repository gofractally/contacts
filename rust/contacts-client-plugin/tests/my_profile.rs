//! The user's public profile belongs to Contacts. No private card, plugin
//! permission or other app's profile service participates in publication.
mod common;
use common::{Host, VIEW};
use psibase_client_plugin::store::Store;

const JPEG: &[u8] = &[255, 216, 255, 0, 42, 255, 217];

fn request(account: &str) -> Vec<u8> {
    psio::to_pssz(&(psio::to_pssz(&account.to_string()),))
}

type Editor = (String, String, String, String, String);
fn edit(h: &mut Host) -> Result<Editor, String> {
    let reply = h.call_on("contacts", VIEW, "edit_my_profile", request("alice"))?;
    let bytes = psio::from_pssz::<Vec<u8>>(&reply).unwrap();
    Ok(psio::from_pssz(&bytes).unwrap())
}

fn update(
    account: &str,
    token: &str,
    words: Option<(&str, &str)>,
    photo: u8,
    image: &[u8],
    provider: Option<&str>,
) -> Vec<u8> {
    let (name, bio) = words.unwrap_or_default();
    psio::to_pssz(&(
        account.to_string(),
        words.is_some(),
        name.to_string(),
        bio.to_string(),
        photo,
        image.to_vec(),
        token.to_string(),
        provider.is_some(),
        provider.unwrap_or_default().to_string(),
    ))
}

fn save(h: &mut Host, body: Vec<u8>) -> Result<String, String> {
    h.call_on("contacts", VIEW, "save_my_profile", body)
        .map(|reply| psio::from_pssz(&reply).unwrap())
}

#[test]
fn owner_can_publish_checked_fields_together_even_when_other_profiles_are_hidden() {
    let mut h = Host::start();
    h.show_profiles(false).unwrap();
    h.profile("alice", "Alice", "One", true);
    h.provider = "https://old.example".into();
    let (name, bio, avatar, token, provider) = edit(&mut h).unwrap();
    assert_eq!(
        (name.as_str(), bio.as_str(), provider.as_str()),
        ("Alice", "One", "https://old.example")
    );
    assert!(avatar.starts_with("/avatar/alice?v="));
    let another = edit(&mut h).unwrap().3;
    let body = update(
        "alice",
        &token,
        Some(("Jane", "Two")),
        1,
        JPEG,
        Some("https://node.example:8443"),
    );
    assert_eq!(save(&mut h, body.clone()).unwrap(), "01".repeat(32));
    assert_eq!(h.submitted.len(), 1);
    let actions = &h.submitted[0];
    assert_eq!(
        actions
            .iter()
            .map(|a| a.method.as_str())
            .collect::<Vec<_>>(),
        ["setProfile", "uploadAvatar", "setProvider"]
    );
    assert_eq!(
        actions[0].data,
        psio::to_pssz(&("Jane".to_string(), "Two".to_string()))
    );
    assert_eq!(actions[1].data, psio::to_pssz(&(JPEG.to_vec(), 1u8)));
    assert_eq!(
        actions[2].data,
        psio::to_pssz(&("https://node.example:8443".to_string(),))
    );
    assert_eq!(h.checked, [JPEG.to_vec()]);
    assert_eq!(h.moderated, ["Jane\nTwo"]);
    let current = h.contact("alice").unwrap();
    assert_eq!(current.display_name, "Jane");
    assert_eq!(current.bio, "Two");
    assert_eq!(current.picture, "/avatar/alice");
    assert_eq!(h.store.len("Contact"), 0);
    assert!(h.vault.is_empty() && h.device_ops.is_empty() && h.told.is_empty());
    assert!(save(&mut h, body).is_err());
    assert!(save(&mut h, update("alice", &another, None, 2, &[], None)).is_err());
    assert_eq!(h.submitted.len(), 1);
}

#[test]
fn first_photo_creates_a_profile_row_but_replacing_an_existing_photo_does_not_set_words() {
    let mut h = Host::start();
    let token = edit(&mut h).unwrap().3;
    save(&mut h, update("alice", &token, None, 1, JPEG, None)).unwrap();
    assert_eq!(h.submitted[0].len(), 2);
    assert_eq!(h.submitted[0][0].method, "setProfile");
    assert_eq!(
        h.submitted[0][0].data,
        psio::to_pssz(&(String::new(), String::new()))
    );
    assert_eq!(h.submitted[0][1].method, "uploadAvatar");
    h.profile("alice", "Existing", "Keep", true);
    let token = edit(&mut h).unwrap().3;
    save(&mut h, update("alice", &token, None, 1, JPEG, None)).unwrap();
    assert_eq!(h.submitted[1].len(), 1);
    assert_eq!(h.submitted[1][0].method, "uploadAvatar");
    assert!(h.moderated.is_empty());
}

#[test]
fn clear_words_photo_and_provider_explicitly_and_independently() {
    let mut h = Host::start();
    h.profile("alice", "A", "B", true);
    h.provider = "https://node.example".into();
    let token = edit(&mut h).unwrap().3;
    save(
        &mut h,
        update("alice", &token, Some(("", "")), 2, &[], Some("")),
    )
    .unwrap();
    let actions = &h.submitted[0];
    assert_eq!(actions.len(), 3);
    assert_eq!(
        actions[0].data,
        psio::to_pssz(&(String::new(), String::new()))
    );
    assert_eq!(actions[1].method, "removeAvatar");
    assert_eq!(actions[1].data, psio::to_pssz(&()));
    assert_eq!(actions[2].data, psio::to_pssz(&(String::new(),)));
    assert!(h.checked.is_empty());
    let token = edit(&mut h).unwrap().3;
    save(
        &mut h,
        update("alice", &token, None, 0, &[], Some("http://localhost:8080")),
    )
    .unwrap();
    assert_eq!(h.submitted[1].len(), 1);
    assert_eq!(h.submitted[1][0].method, "setProvider");
}

#[test]
fn foreign_views_app_callers_and_stale_account_names_cannot_even_open_the_editor() {
    let mut h = Host::start();
    let token = edit(&mut h).unwrap().3;
    h.profile_calls.clear();
    for (origin, sender, user) in [
        ("chat", VIEW, "alice"),
        ("contacts", "chat/view", "alice"),
        ("contacts", "chat", "alice"),
        ("chat", "chat", "alice"),
        ("contacts", VIEW, "bob"),
    ] {
        assert!(h
            .call_on(origin, sender, "edit_my_profile", request(user))
            .is_err());
        assert!(h
            .call_on(
                origin,
                sender,
                "save_my_profile",
                update(user, &token, None, 1, JPEG, None)
            )
            .is_err());
    }
    assert!(h.profile_calls.is_empty() && h.submitted.is_empty() && h.checked.is_empty());
    std::thread::spawn(|| {
        let mut anonymous = Host::start_as("", Store::default());
        assert!(edit(&mut anonymous).is_err());
        assert!(anonymous.profile_calls.is_empty());
    })
    .join()
    .unwrap();
}

#[test]
fn rejected_content_bad_inputs_and_incomplete_reads_never_publish_partial_edits() {
    let mut h = Host::start();
    h.incomplete = true;
    assert!(edit(&mut h).is_err());
    h.incomplete = false;
    let token = edit(&mut h).unwrap().3;
    for args in [
        update("alice", &token, None, 0, &[], None),
        update("alice", &token, Some((&"x".repeat(51), "")), 0, &[], None),
        update("alice", &token, Some(("", &"界".repeat(301))), 0, &[], None),
        update("alice", &token, None, 1, b"other", None),
        update("alice", &token, None, 1, &vec![255; 102401], None),
        update("alice", &token, None, 2, JPEG, None),
        update(
            "alice",
            &token,
            None,
            0,
            &[],
            Some("https://bad.example/path"),
        ),
    ] {
        assert!(save(&mut h, args).is_err());
    }
    let args = update(
        "alice",
        &token,
        Some(("Test", "Current")),
        1,
        JPEG,
        Some("https://node.example"),
    );
    for action in [2, 3, 4] {
        h.moderation_action = action;
        assert!(save(&mut h, args.clone()).is_err());
    }
    assert!(h.checked.is_empty());
    h.moderation_action = 0;
    for verdict in [0, 2] {
        h.verdict = verdict;
        assert!(save(&mut h, args.clone()).is_err());
    }
    h.verdict = 1;
    h.incomplete = true;
    assert!(save(&mut h, args).is_err());
    assert!(h.submitted.is_empty());
}

#[test]
fn rechecking_current_public_fields_and_failed_submission_preserve_the_confirmed_card() {
    let mut h = Host::start();
    h.profile("alice", "One", "", false);
    let token = edit(&mut h).unwrap().3;
    h.provider = "https://other.example".into();
    let body = update("alice", &token, Some(("Two", "")), 0, &[], None);
    assert!(save(&mut h, body).unwrap_err().contains("changed"));
    assert!(h.submitted.is_empty());
    let token = edit(&mut h).unwrap().3;
    let body = update("alice", &token, Some(("Two", "")), 0, &[], None);
    h.refuse_submit = true;
    assert!(save(&mut h, body.clone()).is_err());
    assert_eq!(h.contact("alice").unwrap().display_name, "One");
    h.refuse_submit = false;
    save(&mut h, body).unwrap();
    assert_eq!(h.contact("alice").unwrap().display_name, "Two");
}
