import type { Contact } from "../lib/plugin";
import { nameShown } from "../lib/words";
import { AccountCoin } from "./account-coin";

/** Keep the watched list's sort order across pagination. Notes are private to the card. */
export function ContactList({contacts,selected,onOpen}: {
    contacts: Contact[]; selected?:string; onOpen:(name:string)=>void;
}) {
    return <ul data-testid="contacts" className="people">
        {contacts.map(contact => (
            <li key={contact.account}>
                <button type="button" onClick={() => onOpen(contact.account)} aria-current={selected === contact.account}
                    data-testid="contact-row" data-account={contact.account}>
                    <AccountCoin contact={contact} size={40} />
                    <span className="person-lines">
                        <strong data-testid="name" dir="auto">{nameShown(contact)}</strong>
                        {(contact.nickname || contact.display_name) && <small data-testid="who">@{contact.account}</small>}
                    </span>
                </button>
            </li>
        ))}
    </ul>;
}
