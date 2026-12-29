# Private cards and local blocks

On **My card** or a saved person's card, open **Private details** to save a name, phone number, email and postal address. The existing nickname and note stay on the ordinary contact. Private details and the optional device identifier use a separate record sealed by the user's vault for Contacts. A locked or unavailable vault will not fall back to plaintext. The normal contact-list backup includes ordinary notes. It excludes these new private fields, OS links, blocks and reasons.

A selected vCard, browser contact or Mac contact becomes an editable draft. Review which account is open. **Save** creates or updates the local association. **Refresh** reads a previously linked Mac card on request. **Unlink** drops the OS reference when saved. Changes never edit the system address book. A vCard export contains the supported fields as readable text. Its recipient can keep that file. The export omits Psibase account identifiers, device links, notes and blocks.

In `clpsi open contacts` use **m** for My card and **v** for private details. On another selected person press **v** directly. Use **i** to import, **x** to export, **f** to search Mac Contacts, **m** within your own private section to load the Mac Me card, **r** to refresh, **u** to unlink, **s** to save and **c** to clear. Standard terminal file and navigation helpers handle these actions.

**Blocked** or **b** keeps an independent local list. An account can be blocked without being a contact. A saved contact stays saved with its existing note and loses membership-based trust while blocked. The optional reason is vault-sealed. Unblocking deletes this reason. An installed app whose card permission explicitly includes block checks may check an individual account through the host. It learns no reason, contact list or private fields. Participating apps decide how to apply a block. A personal block does not reject transactions, stop delivery, notify anyone or submit a report.

## My card and portraits

In Contacts, open **My card → Edit** to change your public name, bio, provider or picture. Review the crop before saving. Public changes go to the Contacts service. On a network with the corresponding Profiles adapter, Profiles reads this card and serves its photo from the Profiles origin. A nickname, note, private photo and the option to prefer Robohash stay local.

For each person, a private photo takes priority. Otherwise the contact’s public photo appears unless you prefer the generated robot. The account-specific rim stays on both the generated robot and public photo. Hover or tap the portrait to compare the two faces. Only your own saved private photo can appear without that rim. Copying a public picture saves a private snapshot. A later public update does not replace it. Review new pictures before accepting them.

## Contact actions

Publish shortcuts in the installed app’s `profile.json`. For example a calendar can offer an invitation.

```json
{
  "settings": {
    "contactActions": [
      {"label":"Invite","icon":"calendar","tooltip":"Schedule a meeting","path":"/invite?to={account}"}
    ]
  }
}
```

Home supplies per-account installed profiles. Contacts subscribes through the `CX01` PSSZ LiveQuery. No schema lookup sends the selected account to a provider. After a click, Contacts substitutes the account into the same-app path and opens that route. The destination must check identity and require confirmation before placing a call or sending anything. Private card data requires separate consent.

Use one to eight distinct local paths with exactly one `{account}`. Icons include `message`, `phone`, `video`, `mail`, `calendar`, `star`, `person`, `send` and `folder`. Unknown icons use a generic app symbol. Tooltips show the app and recipient, and duplicate labels or icons show the provider account. The terminal supports the ordinary contact settings API. Launching an interactive media session requires a browser with WebRTC.

## One-time disclosure

A signed-in app's own client plugin may call `contacts.request_details(fields, purpose)` using the generated PSSZ proxy. Accepted groups are `name`, `phone`, `email` and `address`. The latter returns street, city, region, postal and country. The purpose is public to the local consent UI and should contain no customer data. Use a short description such as “Deliver this order”.

Pass the resulting `needs-user` error to the host unchanged. The host presents Contacts for review. After approval, retry the same request in the same running broker within 60 seconds. Only the requested groups are filled in `SharedDetails`. Rejection returns `declined` on the next matching call. A new request requires new consent. Keep the original order draft pending until a separate submission. An approved app can keep or forward the data it receives.

## Implementation

The types and operation codes live in [cards.rs](../rust/contacts-client-api/src/cards.rs). The Contacts view passes packed requests to `private_cards`. Live answers use `CD01` with the account's UTF-8 bytes for details and `CB01` for the block list or one account's block. Device support is optional. User-facing field values are never read from a service. Browser contacts require a secure top-level context and a direct gesture. This app accepts UTF-8 vCard 3.0 and 4.0, up to 512 KiB and 32 choices. It retains a single primary number, email and address. It does not preserve other vCard data such as images, custom properties or attached files.
