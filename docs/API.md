# Contacts service API

The authoritative interface is the schema embedded in the compiled service. The SDK checks the action annotations against that schema and binds the documentation to the exact schema bytes by SHA-256.

| Service | Action reference | Generated files under `schema/` |
| --- | --- | --- |
| @contacts | [contacts.rs](contacts.rs) | `contacts.json` and `contacts.docs.json` |

## Queries

* [contacts](../rust/contacts/query.graphql)

The client prepares operations against the PQL schema at `/pql-schema` and sends the encoded query to `/pql`. The GraphQL text documents the fields. Use PsiDE’s Dependencies view to compare imported interfaces before an upgrade.

## Device sync

Supervisor stores one PSSZ [`Kept`](../rust/contacts-client-plugin/src/lib.rs) row per account in the private `Contact` table. The key is the ordered string encoding of the canonical account name. The row contains that account, nickname, note and the time of addition in seconds. Device sync is scoped to an authenticated user, app and network. Supervisor must explicitly allow and validate the table. Contact lookup permissions, decisions, settings and other tables stay local.

Each account merges independently. Concurrent updates of one account choose the higher logical version, with the writer ID breaking ties. A deletion retains a version marker and competes by the same rule. The winning row supplies the entire nickname and note. Matching notes on different contacts have no special meaning. If offline devices assign the same nickname to different contacts, both remain visible and lookup by that nickname fails until one is renamed. An explicit saved account still resolves by its own name.

Supervisor can commit changes before the plugin starts. A running plugin accepts `shared_changed(table, keys)` only on the signed-in app's own channel. The arguments are a table name and an array of binary ordered keys. The method returns no data and makes no writes. It reads only affected rows from local storage, updates nickname and display indexes, refreshes live queries and signals the dock when state changes. Repeated notifications for unchanged rows leave views alone. An unreadable row, a key mismatch or an invalid nickname or note is omitted without deleting the stored bytes.

## Changing the interface

Update the Rust implementation and the matching action annotations. Document who may call each action, each argument and the result. Regenerate affected client queries and update their tests. Check service schemas and imported dependencies before publishing a new revision.
