mod common;
use common::{Host, VIEW};
use contacts_client_plugin::__dispatcher as plugin;
use psibase_client_plugin::{
    envelope::{Envelope, ERROR, HOST, OK},
    host::{api::args, Picked},
    rt::{self, testing as broker},
};
fn choose(file: Option<(u64, &[u8])>, expected: Result<&[u8], ()>) {
    rt::deliver(
        Envelope {
            instance: rt::instance(),
            request: 555,
            from: VIEW.into(),
            origin: Some("contacts".into()),
            method: "choose_my_photo".into(),
            body: psio::to_pssz(&("alice".to_string(),)),
            ..Default::default()
        },
        plugin,
    );
    let picker = broker::sent()
        .into_iter()
        .find(|e| e.to == HOST && e.method == "pick_files")
        .unwrap();
    let options = psio::from_pssz::<args::pick_files>(&picker.body)
        .unwrap()
        .options;
    assert!(options.files && !options.folders && !options.multiple);
    let chosen: Vec<Picked> = file
        .map(|(size, _)| Picked {
            size,
            handle: 100,
            name: "photo.jpg".to_string(),
            path: "photo.jpg".to_string(),
        })
        .into_iter()
        .collect();
    broker::reply(plugin, picker.request, OK, psio::to_pssz(&chosen));
    for _ in 0..8 {
        for e in broker::sent() {
            if e.to == HOST && e.method == "read_file" {
                let (handle, offset, length): (u64, u64, u32) = psio::from_pssz(&e.body).unwrap();
                let (size, bytes) = file.unwrap();
                assert_eq!(handle, 100);
                assert!(size <= 102400);
                assert_eq!(offset + length as u64, size);
                let data: Vec<u8> = bytes
                    .iter()
                    .copied()
                    .skip(offset as usize)
                    .take(3)
                    .collect();
                broker::reply(plugin, e.request, OK, psio::to_pssz(&data));
            } else if e.in_reply_to == Some(555) {
                if let Ok(bytes) = expected {
                    assert_eq!(e.method, OK);
                    assert_eq!(psio::from_pssz::<Vec<u8>>(&e.body).unwrap(), bytes);
                } else {
                    assert_eq!(e.method, ERROR);
                }
                return;
            }
        }
    }
    panic!("No answer");
}
#[test]
fn signed_in_picker_is_private_and_bounded() {
    let mut h = Host::start();
    for (origin, from, account) in [
        ("chat", VIEW, "alice"),
        ("contacts", "chat", "alice"),
        ("contacts", VIEW, "bob"),
    ] {
        assert!(h
            .call_on(origin, from, "choose_my_photo", psio::to_pssz(&(account,)))
            .is_err());
    }
    choose(None, Ok(&[]));
    choose(Some((102401, &[])), Err(()));
    choose(Some((7, &[0; 7])), Err(()));
    choose(Some((7, &[255, 216, 255, 0, 0])), Err(()));
    let jpeg = &[255, 216, 255, 0, 0, 255, 217];
    choose(Some((7, jpeg)), Ok(jpeg));
    assert!(h.submitted.is_empty());
}
