# Contacts

Save private nicknames and notes for accounts. The Contacts service answers account existence queries. Your address book stays off the chain.

## Sync between devices

With device sync available, open Home on both devices and sign in to the same account on the same network. Contacts can stay closed. Check the account menu for sync status. Changes made offline travel when the devices reconnect. If the devices cannot connect, use **Save file** and import the backup on the other device.

Only contact records sync. Lookup permissions, profile settings, pending approvals and one-time choices stay on their original device. An edit replaces the whole contact, including its note. If two devices edit the same contact offline, one version wins. See [the conflict rules](docs/API.md#device-sync) before relying on simultaneous edits.

## Work in PsiDE

1. In **Open from GitHub**, choose **gofractally/contacts** on `main` or open this directory. Use the SDK version in [pside.lock](pside.lock).
2. In **Tests**, run all cases, filter by suite, or rerun a single case. [The browser suite](tests/pside.json) uses local fixtures. [The device scenario](tests/devices.users.json) builds the real Contacts plugin and service for a disposable test chain.
3. Review the pinned service interfaces in **Dependencies**. Build the web view and the Rust targets in [pside.json](pside.json) together. A successful build includes the service schemas, documentation, source snapshot and module digests.
4. Use a disposable development chain for integration tests. Review @contacts and all its companion accounts in [network.json](network.json) before approving installation.

## Test device sync

Use a PsiDE kit with Home device tests. The same scenario runs in the Tests tab and through clpsi.

```sh
clpsi pside test . --suite tests/devices.users.json --browser chromium
clpsi pside test . --suite tests/devices.users.json --browser webkit
```

Alice saves Bob while her phone is disconnected. The phone syncs with Home alone before its Contacts plugin first loads. An edit from the phone reaches the already running Mac plugin. A removal made during a second disconnect propagates after reconnect. Carol stays online on the same network and receives no introductions or rows.

## Reproduce the build

Set `PSIDE_SDK` to the directory containing the matching kit’s `pside.mjs`. Choose a fresh output directory outside the checkout.

```sh
node "$PSIDE_SDK/pside.mjs" deps check .
node "$PSIDE_SDK/pside.mjs" build . --out ../contacts-build
node "$PSIDE_SDK/pside.mjs" verify ../contacts-build
```

## Source and maintenance

* [API and service documentation](docs/API.md)
* [Browser development](tools/README.md)
* [Rust service and client sources](rust)
* [App Store listing](appstore/listing.md)

Make changes and run the tests in this repository. A platform release selects a reviewed commit and package digest independently of the latest development branch.
