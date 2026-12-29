# Contacts service API

The authoritative interface is the schema embedded in the compiled service. The SDK checks the action annotations against that schema and binds the documentation to the exact schema bytes by SHA-256.

| Service | Action reference | Files in the built application |
| --- | --- | --- |
| @contacts | [contacts.rs](contacts.rs) | `server/contacts.schema.json` and `schema/contacts.docs.json` |

## Host requirements

Contacts serves its own site and queries. On a first deployment register `contacts` as its own server with `http.registerServer` and check `GET /pql-schema`. The service initializes accounts on their first write. No installer has to grant the app a role or provision a key. A public card and a public key registration are independent. Changing a photo, a name or a provider cannot modify signing keys.

* A compatible Home and Vault must publish an account’s keys to the directory used by its applications. A host that publishes to a separate `@key-roots` directory does not populate `@contacts`. Leave protected host operations on that directory until the host, authorizations and key lifecycle are upgraded together. An account without a directory entry cannot produce a successful verification here.
* For a registered key, `verifyApp` checks the chain ID, signing account, application, context, digest and signature against the requested key version. It returns 1 for a current key, 2 for a valid historical key and 0 for invalid input or a missing key. Callers requiring a current signature must check for 1. See [the service implementation](../rust/contacts/src/directory.rs) and [the client lookup](../rust/contacts-client-plugin/src/directory/signing.rs).
* Publishing text uses the host’s `check_public_text` policy. Avatar publication uses Veil. A missing decision prevents publication. Host support for installed app declarations, approved block queries and device contacts determines which local integrations are offered.
* Personal address book entries stay in the client. Private details and local photos require Vault support. A device import or a field disclosure requires the user to choose what to share.

## Local client-plugin API

[Private card exchange, one-time sharing and blocking](Private-cards.md) describe the local features, outside the service action schema.

## App annotations

Home follows the signed-in account's `myApps` LiveQuery. For each listed installation it reads the bundle profile from AppStore. It replaces the broker's account-specific inventory when that set or a listing changes. The terminal uses the same AppStore inventory and the regular development bundle directories in local development. The list is empty until the host supplies it. Loading a client plugin does not register it.

An app implements the [contact settings interface](../rust/contacts-client-api/src/contact_settings.rs) and publishes `settings.contact` in `profile.json`. Declare version 1, scope `contact`, encoding `pssz`, `local: true` and the fields of `contact_schema`. An optional `blockChecks: true` requests permission to check block status. Display only data the viewer may read. Refresh published information during regular use of the provider outside the card call.

Both views follow `CI01` for installed provider IDs. Contacts requests a PSSZ tuple of display name, block-check flag and schema by app account from the broker. Discovery reads no contacts and runs no provider code. After consent, Contacts compares the actual `contact_schema` to this declaration before opening a `CS01` LiveQuery or sending `set_contact_setting`. A missing installation, unsupported version or different schema prevents access. Removing an app takes its controls off the card. Settings and previously approved permissions are kept locally until revoked.

Open a saved person, select **Apps**, select an app and choose **Allow card access**. The grant is local to this user and app. It allows that app to see the account IDs of cards opened here and to show its own status and controls. Its read-only annotations can appear in Details. Opening My card does not start background annotation queries. **Revoke card access** or **App permissions** removes the grant. In the terminal press **s**, choose an app, then press **y** to allow. Use **g** from the list and **x** on its grant to revoke.

Only Contacts' own view can inspect or change a grant. `app_panel` opcodes 0–4 list providers, read a declared schema, save a conditional change, check permission and read the name and block-check disclosure. `card_access` takes a PSSZ pair `(app, allow)`, or `(app, true, true)` when consenting to block checks. A previous card-only grant is insufficient for the broader scope. A `CA01` watch requires an approved app, the correct user and either a saved contact or the viewer. Revocation ends the watch. Membership and access to other private fields need separate approval.

## Queries

* [contacts](../rust/contacts/query.graphql)

The client prepares operations against the PQL schema at `/pql-schema` and sends the encoded query to `/pql`. The GraphQL text documents the fields. Use PsiDE’s Dependencies view to compare imported interfaces before an upgrade.

## Changing the interface

Update the Rust implementation and the matching action annotations. Document who may call each action, each argument and the result. Regenerate affected client queries and update their tests. Check service schemas and imported dependencies before publishing a new revision.
