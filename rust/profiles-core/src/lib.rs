//! What Contacts and its client plugin both say: the limits
//! of a profile, and the service's UI events. Declarations only: the
//! service emits a value, the plugin decodes the same value, and what
//! each does with it is its own code.

/// The most characters of a display name.
pub const MAX_DISPLAY_NAME: usize = 50;
/// The most characters of the words about oneself.
pub const MAX_BIO: usize = 300;
/// The most bytes of a provider's origin.
pub const MAX_PROVIDER: usize = 128;

/// The most bytes a character takes (UTF-8).
const MAX_CHAR_BYTES: usize = 4;
/// The most bytes of a display name: what its type in a UI event declares.
pub const MAX_DISPLAY_NAME_BYTES: usize = MAX_CHAR_BYTES * MAX_DISPLAY_NAME;
/// The most bytes of the words about oneself: what their type in a UI
/// event declares.
pub const MAX_BIO_BYTES: usize = MAX_CHAR_BYTES * MAX_BIO;
/// The most bytes of the data of one UI event (the node's limit).
pub const MAX_EVENT_DATA: usize = 2048;
/// The most bytes of the data of a [`ui::ProfilesUi::Changed`], as its
/// DECLARED type bounds it: the account (8), an offset for each of the
/// four optional parts (4 each), the picture (1), and each text at its
/// declared longest with its own offset (4). A test holds this number
/// against the event's schema.
pub const MAX_CHANGED_DATA: usize =
    8 + 4 * 4 + 1 + (4 + MAX_DISPLAY_NAME_BYTES) + (4 + MAX_BIO_BYTES) + (4 + MAX_PROVIDER);
const _: () = assert!(MAX_CHANGED_DATA <= MAX_EVENT_DATA);

/// Why these words are not a profile's, in plain words; `None`: they are.
/// A character is a `char`, as the page counts them.
pub fn words_refused(display_name: &str, bio: &str) -> Option<&'static str> {
    // (Bytes first: a text of more bytes than the longest of that many
    // characters is not counted through.)
    if display_name.len() > MAX_CHAR_BYTES * MAX_DISPLAY_NAME
        || display_name.chars().count() > MAX_DISPLAY_NAME
    {
        return Some("a display name is at most 50 characters");
    }
    if bio.len() > MAX_CHAR_BYTES * MAX_BIO || bio.chars().count() > MAX_BIO {
        return Some("the words about yourself are at most 300 characters");
    }
    None
}

/// The key an account publishes for an app (`AppKey`), plain: 33 bytes, a
/// compressed point.
pub const KIND_PLAIN: u8 = 1;
/// The key an account publishes for an app (`AppKey`), extended: 65
/// bytes, a compressed point and its chain code.
pub const KIND_EXTENDED: u8 = 2;
/// The account's own row (`Account`): its first-contact key. No app.
pub const KIND_ACCOUNT: u8 = 3;
/// The account's two key roots (`Roots`), the pair `set` writes. No app.
pub const KIND_ROOTS: u8 = 4;

/// The bytes of the data of a [`ui::ProfilesUi::KeyPublished`]: one byte
/// that says how long the record's fixed part is, then two account
/// numbers (8 each), the kind (1) and `on` (1). Every member is of a
/// fixed size, so every event is exactly this long. A test holds this
/// number against the event's declared type and against a packed event.
pub const KEY_PUBLISHED_DATA: usize = 1 + 8 + 8 + 1 + 1;

/// Packed size of an owner-only KeyPublished event.
pub const KEY_PUBLISHED_RECORD: usize = 58;
/// A public root rotation uses the same data and a public audience.
pub const ROOT_ROTATION_RECORD: usize = 78;

/// THE SERVICE'S UI EVENTS.
pub mod ui {
    use crate::{MAX_BIO_BYTES, MAX_DISPLAY_NAME_BYTES, MAX_PROVIDER};
    use psibase::AccountNumber;
    use psio::pssz::BoundedString;

    #[psibase::ui_events]
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub enum ProfilesUi {
        /// `account` CHANGED ITS PROFILE. Each part that is there is that
        /// part's NEW VALUE, whole; a part that is not there was not
        /// touched by the action and is as a reader holds it. Sent to
        /// everybody: a profile is public. A reader that holds the
        /// account's row replaces those parts of it and asks nothing of
        /// the node; a reader that does not hold it drops the event.
        ///
        /// - `display_name`, `bio`: `setProfile` (both, always together).
        /// - `picture`: `true` after `uploadAvatar` (the account has a
        ///   picture, and it is another than before), `false` after
        ///   `removeAvatar`. The block of the change is the block the
        ///   event is delivered with.
        /// - `provider`: `setProvider` (empty: the account names none).
        ///
        /// Every text is declared with its most bytes: the event's data
        /// has a declared upper bound ([`crate::MAX_CHANGED_DATA`]), and
        /// a text longer than its bound is neither packed nor decoded.
        #[bit(0)]
        Changed {
            account: AccountNumber,
            display_name: Option<BoundedString<MAX_DISPLAY_NAME_BYTES>>,
            bio: Option<BoundedString<MAX_BIO_BYTES>>,
            picture: Option<bool>,
            provider: Option<BoundedString<MAX_PROVIDER>>,
        },
        /// A PUBLISHED KEY ROW OF `account` IS ANOTHER THAN IT WAS: it was
        /// written (`on`: the account has the row now) or removed (`on`
        /// false: it has none). Only a rotation of existing roots is
        /// public. All other changes are visible only to the owner.
        ///
        /// - `kind` [`crate::KIND_PLAIN`] or [`crate::KIND_EXTENDED`]: the
        ///   account's key for `app`, of that kind (for a removal: the
        ///   kind of the row that was removed). An app key is replaced by
        ///   removing it and publishing another: two events.
        /// - `kind` [`crate::KIND_ACCOUNT`]: the account's own row, its
        ///   first-contact key. `app` is no account (0).
        /// - `kind` [`crate::KIND_ROOTS`]: the account's key roots were
        ///   first set (owner only) or replaced (public). Always `on`,
        ///   with `app` zero. Invalidate cached signing keys for this
        ///   account across applications when receiving this event.
        ///
        /// It is said only where the stored row changed: an action that
        /// finds the row there and leaves it, or removes a row that is
        /// not there, says nothing.
        ///
        /// It carries no key: a reader that shows the account's keys asks
        /// the directory's query service for them, once, at the block the
        /// event is delivered with.
        #[bit(1)]
        KeyPublished {
            account: AccountNumber,
            app: AccountNumber,
            kind: u8,
            on: bool,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::ui::ProfilesUi;
    use super::{MAX_CHANGED_DATA, MAX_EVENT_DATA};
    use psibase::UiEvents;
    use psio::pssz::schema_ir::{AnyType, AnyValue, Schema, SchemaBuilder};

    /// The largest packed size of a value of this type, from its declared
    /// type alone: (fixed bytes, bound on the rest; `None`: it has none).
    /// The arithmetic of `tools/client-state-audit` (`packed`, check S5).
    fn packed(types: &Schema, node: &AnyType, depth: usize) -> (u64, Option<u64>) {
        if depth > 24 {
            return (0, None);
        }
        let of = |node: &AnyType| packed(types, node, depth + 1);
        let record = |members: Vec<&AnyType>, attributes: &[psio::pssz::schema_ir::Attribute]| {
            let (mut fixed, mut rest) = (0, Some(0));
            for member in members {
                let (f, r) = of(member);
                fixed += f;
                rest = rest.zip(r).map(|(a, b)| a + b);
            }
            for attribute in attributes {
                if attribute.name == "maxDynamicData" {
                    rest = attribute.value.as_ref().and_then(|v| v.parse().ok());
                }
            }
            (fixed, rest)
        };
        match &node.value {
            AnyValue::Type(named) => match types.get(&named.r#type) {
                Some(node) => of(node),
                None => (0, None),
            },
            AnyValue::Int(int) => ((int.bits as u64 + 7) / 8, Some(0)),
            AnyValue::Float(_) => (8, Some(0)),
            AnyValue::Custom(custom) => of(&custom.r#type),
            AnyValue::Enum(inner) => of(&inner.r#type),
            AnyValue::Nested(inner) => of(&inner.r#type),
            AnyValue::Array(array) => {
                let (fixed, rest) = of(&array.r#type);
                (fixed * array.len, rest.map(|rest| rest * array.len))
            }
            AnyValue::List(_) => (4, None),
            AnyValue::BoundedList(list) => {
                let (fixed, rest) = of(&list.r#type);
                (4, rest.map(|rest| (fixed + rest) * list.maxCount))
            }
            AnyValue::Option(inner) => {
                let (fixed, rest) = of(&inner.r#type);
                (4, rest.map(|rest| fixed + rest))
            }
            AnyValue::Object(o) => record(
                o.members.iter().map(|m| m.r#type.as_ref()).collect(),
                &o.attributes,
            ),
            AnyValue::Struct(s) => record(
                s.members.iter().map(|m| m.r#type.as_ref()).collect(),
                &s.attributes,
            ),
            AnyValue::Tuple(t) => record(t.members.iter().map(|m| m.as_ref()).collect(), &[]),
            AnyValue::Variant(variant) => {
                let mut largest = 0;
                for member in &variant.members {
                    match of(&member.r#type) {
                        (fixed, Some(rest)) => largest = largest.max(fixed + rest),
                        _ => return (5, None),
                    }
                }
                (5, Some(largest))
            }
            AnyValue::Resource(_) => (0, None),
        }
    }

    /// EVERY UI EVENT OF THE SERVICE DECLARES HOW LARGE ITS DATA CAN BE,
    /// and that is within what the node sends: a text without a declared
    /// bound has none, whatever the service refuses when it runs. For
    /// `Changed` it is the number the crate states.
    #[test]
    fn every_event_declares_a_bound_within_the_nodes_limit() {
        let mut builder = SchemaBuilder::new();
        let events = ProfilesUi::ui_schema(&mut builder);
        let types = builder.finish();
        // (`CONTACTS_UI_EVENTS_JSON=<file>`: the document a build packs
        // as `service/contacts.ui-events.json`, written there.)
        if let Ok(file) = std::env::var("CONTACTS_UI_EVENTS_JSON") {
            let text = psio::to_ijson(&psibase::UiEventsSchema {
                service: psibase::AccountNumber::from_exact("contacts").unwrap(),
                types: types.clone(),
                events: events.clone(),
            });
            std::fs::write(file, text).unwrap();
        }
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].name, "Changed");
        assert_eq!(events[1].name, "KeyPublished");
        for event in &events {
            let (fixed, rest) = packed(&types, &event.r#type, 0);
            let Some(rest) = rest else {
                panic!("{}: a member is declared without a bound", event.name);
            };
            assert!(
                fixed + rest <= MAX_EVENT_DATA as u64,
                "{}: up to {} bytes",
                event.name,
                fixed + rest
            );
            if event.name == "Changed" {
                assert_eq!(fixed + rest, MAX_CHANGED_DATA as u64);
            }
        }
    }
}
