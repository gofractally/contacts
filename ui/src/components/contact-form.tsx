import { useState } from "react";

import type { Contact, ContactsPlugin } from "../lib/plugin";

import { QuickActions } from "./quick-actions";
import { AccountCoin, LocalPhoto } from "./account-coin";
import { CardAnnotations, ContactSettings } from "./settings";
import { PrivateDetails, type Download } from "./private-details";
import type { Cards } from "../lib/private-card";
import type { LocalSettings } from "../lib/settings";
import { Row, Toolbar } from "./chrome";
import { dayOf, nameShown } from "../lib/words";
import { Button } from "../../shared/shadcn/ui/button";
import { DialogFooter, DialogHeader, DialogTitle } from "../../shared/shadcn/ui/dialog";
import { Input } from "../../shared/shadcn/ui/input";
import { Label } from "../../shared/shadcn/ui/label";

import { CALLED_ID, WHO_WORDS, quietProps } from "../lib/quiet";

/** What the plugin said when it did not do it; null: it is done. */
type Said = Promise<string | null>;

const Fields = ({
    nickname,
    note,
    onNickname,
    onNote,
}: {
    nickname: string;
    note: string;
    onNickname: (value: string) => void;
    onNote: (value: string) => void;
}) => (
    <div className="group-list edit-group">
        <div className="space-y-1.5">
            <Label htmlFor={CALLED_ID}>Nickname</Label>
            <Input id={CALLED_ID} value={nickname} autoComplete="off" onChange={(event) => onNickname(event.target.value)} />
        </div>
        <div className="space-y-1.5">
            <Label htmlFor="note">Private note</Label>
            <textarea rows={4} id="note" value={note} autoComplete="off" onChange={(event) => onNote(event.target.value)} />
        </div>
    </div>
);

/** The sentence under the fields: the plugin's, as it is. */
const Sentence = ({ text }: { text: string | null }) =>
    text ? <p role="alert" className="text-sm" data-testid="said">{text}</p> : null;

export const AddContact = ({
    onAdd,
    onCancel,
}: {
    onAdd: (account: string, nickname: string, note: string) => Said;
    onCancel: () => void;
}) => {
    const [account, setAccount] = useState("");
    const [nickname, setNickname] = useState("");
    const [note, setNote] = useState("");
    const [said, setSaid] = useState<string | null>(null);
    return (
        <form
            className="space-y-4"
            data-testid="add-form"
            onSubmit={(event) => {
                event.preventDefault();
                void onAdd(account, nickname, note).then(setSaid);
            }}
        >
            <Toolbar title="New contact" cancel={onCancel} action={<button type="submit">Add</button>} />
            <div className="space-y-1.5">
                <Label htmlFor={WHO_WORDS.id}>Account</Label>
                <Input value={account} onChange={(event) => setAccount(event.target.value)} {...quietProps(WHO_WORDS)} />
            </div>
            <Fields nickname={nickname} note={note} onNickname={setNickname} onNote={setNote} />
            <Sentence text={said} />

        </form>
    );
};

export const ChangeContact = ({
    contact, owner, settings, permissions, openApp, cards, download, onBlock, review, dismissReview,
    onSave,
    onRemove,
    onCancel,
}: {
    /** As `contact(account)` gave it. */
    contact: Contact;
    owner: string;
    settings?: LocalSettings;
    permissions: Pick<ContactsPlugin,"watchPermissions">;
    cards?: Cards;
    review?:boolean; dismissReview?:()=>void;
    download: Download;
    onBlock: (account: string) => void;
    openApp: (app: string, path: string) => void;
    onSave: (account: string, nickname: string, note: string) => Said;
    onRemove: (account: string) => Said;
    onCancel: () => void;
}) => {
    const [editing,setEditing] = useState(contact.account === owner);
    const [nickname, setNickname] = useState(contact.nickname);
    const [note, setNote] = useState(contact.note);
    const [said, setSaid] = useState<string | null>(null);
    const [removing, setRemoving] = useState(false);
    const [showApps, setShowApps] = useState(false);
    const [initialApp, setInitialApp] = useState<string>();
    const [privatePhoto,setPrivatePhoto]=useState(false);
    const [details, setDetails] = useState(false);
    const edit = () => {
        setNickname(contact.nickname);
        setNote(contact.note);
        setSaid(null);
        setEditing(true);
    };
    if (privatePhoto && cards?.photo) return <LocalPhoto account={contact.account} back={()=>setPrivatePhoto(false)} />;
    if (details && cards)
        return <PrivateDetails api={cards} owner={owner} account={contact.account} download={download} back={() => setDetails(false)} />;
    if (removing)
        return (
            <div className="space-y-4" data-testid="remove-confirm">
                <DialogHeader>
                    <DialogTitle>Remove {contact.account} from your contacts?</DialogTitle>
                </DialogHeader>
                <Sentence text={said} />
                <DialogFooter>
                    <Button type="button" variant="outline" onClick={() => { setRemoving(false); setSaid(null); }}>Keep</Button>
                    <Button type="button" variant="destructive" onClick={() => void onRemove(contact.account).then(setSaid)}>Remove</Button>
                </DialogFooter>
            </div>
        );
    const profile = <div className="person-hero" data-testid="profile-card">
        <AccountCoin detail contact={contact} size={98} reviewChange={review} dismiss={dismissReview} />
        <h2 dir="auto">{nameShown(contact)}</h2>
        <p>{contact.nickname && contact.display_name && <span data-testid="profile-name">{contact.display_name} · </span>}
            @<span data-testid="account">{contact.account}</span></p>
        {contact.bio && <p data-testid="profile-bio" dir="auto">{contact.bio}</p>}
    </div>;
    if (editing) return <form className="book-page" data-testid="change-form" onSubmit={event => {
        event.preventDefault();
        void onSave(contact.account, nickname, note).then(setSaid);
    }}>
        <Toolbar title="Edit contact" cancel={() => owner === contact.account ? onCancel() : setEditing(false)}
            action={<button type="submit">Done</button>} />
        {profile}
        {cards?.photo && <button type="button" className="plain-row" onClick={()=>setPrivatePhoto(true)}>Edit private photo</button>}
        <Fields nickname={nickname} note={note} onNickname={setNickname} onNote={setNote} />
        <Sentence text={said} />
        <button type="button" className="danger plain-row" onClick={() => { setRemoving(true); setSaid(null); }}>Remove</button>
        <p className="fine">Added on {dayOf(contact.added_at)}</p>
    </form>;
    return <div className="book-page" data-testid="contact-card">
        <Toolbar title="Contact" action={!showApps && <button type="button" onClick={edit} data-testid="edit-contact">Edit</button>} />
        {profile}
        <QuickActions api={settings} owner={owner} account={contact.account} openApp={openApp}/>
        {settings && <div className="contact-pages" role="group" aria-label="Contact sections">
            <button type="button" aria-pressed={!showApps} onClick={() => { setInitialApp(undefined); setShowApps(false); }}>Details</button>
            <button type="button" aria-pressed={showApps} onClick={() => setShowApps(true)} data-testid="open-settings">Apps</button>
        </div>}
        {showApps && settings ?
            <ContactSettings owner={owner} account={contact.account} api={settings} openApp={openApp} initialApp={initialApp} /> :
            <>
                <section className="group-list">
                    {contact.note ? <div className="note-row"><small>Private note</small><p dir="auto" data-testid="note">{contact.note}</p></div>
                        : <Row action={edit}>Add a note</Row>}
                    {cards?.photo && <Row id="private-photo" action={()=>setPrivatePhoto(true)}>Private photo<small>Only you can see it</small></Row>}
                    {cards && <Row id="open-private" action={() => setDetails(true)}>Contact details
                        <small>Phone, email, address and vCard</small></Row>}
                </section>
                {settings && <CardAnnotations api={settings} owner={owner} account={contact.account}
                    permissions={permissions} open={app => {setInitialApp(app); setShowApps(true);}} />}
                {cards && contact.account !== owner && <button type="button" className="plain-row danger"
                    onClick={() => onBlock(contact.account)}>Block account</button>}
                <p className="fine">Added on {dayOf(contact.added_at)}</p>
            </>}
    </div>;
};
