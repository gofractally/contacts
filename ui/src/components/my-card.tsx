import { useEffect, useState } from "react";
import { Toolbar, Row } from "./chrome";
import type { Contact, ContactsPlugin, Live } from "../lib/plugin";
import { AccountCoin, LocalPhoto, PhotoPreference } from "./account-coin";
import { ContactSettings } from "./settings";
import { PrivateDetails, type Download } from "./private-details";
import { Published } from "./published";
import { EditProfile } from "./profile-editor";

// One account-scoped watch for the pinned row and the open card. A session
// change drops both the visible record and any in-progress editor.
export function useSelf(plugin: ContactsPlugin,user:string|undefined,watch:boolean){
    const [state,set]=useState<{user:string;item:Live<Contact|null>}>();
    useEffect(()=>{
        set(undefined);
        if(!user || !watch) return;
        let closed=false;
        const stop=plugin.watchContact(user,item=>{
            if (!closed && (!item.data || item.data.account===user)) set({user,item});
        });
        const session=plugin.onSession(()=>set(undefined));
        return ()=>{closed=true;stop();session();};
    },[user,watch,plugin]);
    return user && watch && state?.user===user ? state.item : undefined;
}

type Shared = {user:string; self?:Live<Contact|null>; sample?:boolean};
export function MyCardButton({user,self,sample,open,selected}:Shared & {open:()=>void; selected:boolean}) {
    const contact = self?.data;
    return <button className="my-card" type="button" aria-current={selected} onClick={open} data-testid="my-card">
        <AccountCoin contact={{account:user,avatar:contact?.avatar||""}} size={50} photo={sample?contact?.avatar:undefined} />
        <span className="person-lines"><strong>My card</strong><small>{contact?.display_name||"@"+user}</small></span>
    </button>;
}

export function MyCard({ user, self, plugin, openApp, editPrivate, download }: Shared & {
    download: Download; plugin: ContactsPlugin;
    openApp: (app: string, path: string) => void;
    editPrivate: (contact: Contact) => void;
}) {
    const [page,setPage]=useState<"view"|"edit"|"details"|"photo"|"keys">("view");
    const [saved,setSaved]=useState(false);
    const contact=self?.data;
    const editor=plugin.profile;
    const back=()=>setPage("view");
    const edit=()=>{setSaved(false);setPage("edit");};
    if (page==="keys" && plugin.watchKeys) return <Published plugin={plugin} user={user} back={back} />;
    if (page==="photo") return <LocalPhoto account={user} back={back} />;
    if (page==="details" && plugin.cards)
        return <PrivateDetails api={plugin.cards} owner={user} account={user} download={download} back={back} />;
    if (page==="edit" && editor)
        return <EditProfile owner={user} editor={editor} cancel={back} saved={()=>{setSaved(true);back();}} />;
    const face=<AccountCoin detail edit={editor?edit:undefined} contact={{account:user, avatar:contact?.avatar || ""}} size={98}
        photo={editor?.preview?contact?.avatar:undefined} />;
    return <div className="book-page" data-testid="self-card">
        <Toolbar title="My card" action={editor && <button type="button" onClick={edit} data-testid="edit-profile">Edit</button>} />
        <div className="person-hero">
            {face}
            <h2 dir="auto">{contact?.display_name || user}</h2>
            <p>@{user}</p>
            {contact?.bio && <p className="my-bio" dir="auto">{contact.bio}</p>}
            {self?.error && <small role="alert">{self.error}</small>}
            {saved && <p role="status">{editor?.preview?"Saved in this tab":"Profile updated"}</p>}
        </div>
        <section className="group-list">
            {plugin.cards?.photo && <Row id="private-photo" action={()=>setPage("photo")}>Private photo<small>Only you can see it</small></Row>}
            {plugin.cards && <Row id="open-private" action={() => setPage("details")}>Private details
                <small>Phone, email, address and vCard</small></Row>}
            {contact && Number(contact.added_at) > 0 && <Row action={() => editPrivate(contact)}>Edit local nickname and note</Row>}
            {plugin.watchKeys && <Row id="show-keys" action={()=>setPage("keys")}>Published keys
                <small>Account and app keys</small></Row>}
            <PhotoPreference/>
        </section>
        {plugin.settings && <ContactSettings api={plugin.settings} owner={user} account={user} openApp={openApp} />}
    </div>;
}
