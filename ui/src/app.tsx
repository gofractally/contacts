// The Contacts page (../MOCK.md, sections 1 to 4): the list, the empty
// list, adding, changing and removing, saving the list and bringing it in.
// What is shown is WATCHED (hooks/use-contacts.ts, lib/plugin.ts): the
// plugin answers again whenever it changes. Every action is a call of the
// client plugin that answers nothing to draw: what became of it is the
// watches' next answer, never a command's own return.
import { accountNamePattern } from "../shared/lib/account-form.ts";
import { SearchIcon } from "./components/chrome";
import { Content as Detail } from "../vendor/radix-ui--react-dialog.js";
import { MoreHorizontal, UserRound, XIcon } from "../vendor/lucide-react.js";
import { useCallback, useEffect, useRef, useState } from "react";

import { Apps } from "./components/apps";
import { Blocked } from "./components/blocked";
import { AddContact, ChangeContact } from "./components/contact-form";
import { ContactList } from "./components/contact-list";
import { MyCard, MyCardButton, useSelf } from "./components/my-card";
import { NoContacts, SignedOut } from "./components/empty";
import { BringIn, BroughtIn, SaveList } from "./components/transfer";
import { Pictures } from "./hooks/use-picture";
import { useContacts } from "./hooks/use-contacts";
import {
    type Contact,
    type ContactsPlugin,
    type Granted,
    type Imported,
    type Outcome,
} from "./lib/plugin";
import { saveAs } from "./lib/save";
import { why } from "./lib/words";
import { PhotoBook } from "./components/account-coin";
import { AccountMenu } from "../shared/components/account-menu";
import { useConnectAccount } from "../shared/hooks/use-connect-account";

import { Dialog } from "../shared/shadcn/ui/dialog";
import {
    DropdownMenu,
    DropdownMenuContent,
    DropdownMenuItem,
    DropdownMenuTrigger,
} from "../shared/shadcn/ui/dropdown-menu";


import "./contacts.css";
import { FIND, leaveField } from "./lib/quiet";

/** What the page needs of the dock (common-lib's `dock` is one; main.tsx gives it). None: the page stands alone. */
export type Dock = { readonly framed: boolean; readonly ready: Promise<unknown | null>; open(app: string, path?: string): void };

/** The one dialog that is open. */
type Open =
    | { kind: "add" }
    | { kind: "my-card" }
    | { kind: "blocked"; account?: string }
    | { kind: "change"; contact: Contact }
    | { kind: "save" }
    | { kind: "bring-in" }
    | { kind: "brought-in"; result: Imported }
    | { kind: "apps" };

export const App = ({ plugin, dock, openSibling }: {
    plugin: ContactsPlugin;
    dock?: Dock;
    openSibling?: (app: string, path: string) => void;
}) => {
    const { user, status, rows, prefix, find, more, failure, notLive } = useContacts(plugin);
    const { mutate: signIn } = useConnectAccount();
    const [open, setOpen] = useState<Open | null>(null);
    const self = useSelf(plugin,user, !!plugin.profile || open?.kind === "my-card");
    const [apps, setApps] = useState<Granted[]>([]);
    const [fault, setFault] = useState<string | null>(null);
    // A new session must never inherit the previous person's open app or edit.
    useEffect(() => plugin.onSession(() => {
        setOpen(null);
        setApps([]);
        setFault(null);
    }), [plugin]);
    /** At Contacts' own address (not in the dock's frame): known once the dock answered, or did not. Until then, no header. */
    const [standsAlone, setStandsAlone] = useState(!dock);
    useEffect(() => {
        if (!dock || dock.framed) return;
        let gone = false;
        void dock.ready.then((hello) => {
            if (!gone) setStandsAlone(!hello);
        });
        return () => {
            gone = true;
        };
    }, [dock]);
    // (A dialog's field is left before the dialog goes: a list a browser drew under it goes with the focus.)
    const close = useCallback(() => {
        leaveField();
        setOpen(null);
        setReview(null);
    }, []);

    /**
     * A command of a form: closes THAT form when done, else gives the plugin's sentence. (What the command changed
     * shows by the list's watch, which can be answered before the command's own answer comes: a dialog the person
     * opened meanwhile is not the one to close.)
     */
    const command = useCallback(
        async (answer: Promise<Outcome>): Promise<string | null> => {
            const mine = open;
            try {
                const outcome = await answer;
                if (outcome.problem) return outcome.text;
                leaveField();
                setOpen((now) => (now === mine ? null : now));
                return null;
            } catch (error) {
                return why(error);
            }
        },
        [open],
    );

    /** A row was pressed: the form is filled from the row as the list's watch said it. */
    const change = (account: string) => {
        const contact = rows.contacts.find((row) => row.account === account);
        if (contact) setOpen({ kind: "change", contact });
        setFault(null);
    };

    // AN ADDRESS THAT NAMES A CONTACT, `/?contact=<account>` (another app's "In contacts" link, opened by the dock):
    // that contact's sheet is opened, once the list is the account's, and the address is the list's again. An
    // account that is not a contact opens nothing: the address tells nobody whether it is one.
    // (That one contact is watched until it is said once: the sheet is the person's from then on.)
    const named = useRef(new URLSearchParams(window.location.search).get("contact"));
    const [review,setReview] = useState(() => new URLSearchParams(window.location.search).get("review")==="photo" ? named.current : null);
    useEffect(() => {
        const account = named.current;
        if (!account || !user) return;
        named.current = null;
        window.history.replaceState(null, "", window.location.pathname);
        if (!accountNamePattern.test(account)) return;
        if (account === user) { setOpen({ kind: "my-card" }); return; }
        let over = false;
        const stop = plugin.watchContact(account, (item) => {
            if (over) return;
            over = true;
            if (item.data) setOpen(account === user ? {kind:"my-card"} : { kind: "change", contact: item.data });
            // (Let go of once this answer is taken: the watch is not ended inside its own answer.)
            queueMicrotask(() => stop());
        });
        return () => {
            over = true;
            stop();
        };
    }, [user, plugin]);

    const showProfiles = async (on: boolean) => {
        try {
            await plugin.call("show_profiles", { on });
        } catch (error) {setFault(why(error));}
    };
    const save = async (): Promise<string | null> => {
        try {
            saveAs("contacts.json", await plugin.call("export_list", {}));
            close();
            return null;
        } catch (error) {
            return why(error);
        }
    };

    const bringIn = async (text: string, replace: boolean): Promise<string | null> => {
        try {
            const result = await plugin.call("import_list", { text, replace });
            if (result.problem) return result.text;
            setOpen({ kind: "brought-in", result });
            return null;
        } catch (error) {
            return why(error);
        }
    };

    // The apps that may look up names: watched while they are shown.
    const showsApps = open?.kind === "apps";
    useEffect(() => {
        if (!showsApps) return;
        return plugin.watchPermissions((item) => {
            if (item.data) setApps(item.data);
            if (item.error !== undefined) setFault(item.error);
        });
    }, [plugin, showsApps]);

    const takeBack = async (app: string) => {
        try {
            await plugin.call("revoke", { app });
        } catch (error) {
            setFault(why(error));
        }
    };

    const openApp = (app: string, path: string) => {
        if (dock?.framed) return dock.open(app, path);
        openSibling?.(app, path);
    };

    const selected = open?.kind === "change" ? open.contact.account : undefined;
    const body = () => {
        if (user === undefined) return null;
        if (user === "") return <SignedOut onSignIn={() => signIn()} />;
        if (!status) return null;
        const contacts = rows.contacts.filter(row => row.account !== user);
        return <>
            {status.contacts > 0 && <div className="search-bar">
                <SearchIcon />
                <input value={prefix} onChange={event => find(event.target.value)}
                    placeholder="Search" aria-label={FIND.label} autoComplete="off" autoCapitalize="none"
                    data-testid="find" />
                {prefix && <button type="button" aria-label="Clear search" onClick={() => find("")}><XIcon size={17} /></button>}
            </div>}
            {!prefix && <MyCardButton user={user} self={self} sample={plugin.profile?.preview} open={() => setOpen({kind:"my-card"})} selected={open?.kind === "my-card"} />}
            {status.contacts === 0 ? <NoContacts
                onAdd={() => setOpen({kind:"add"})}
                onBringIn={() => setOpen({kind:"bring-in"})}
                onPermissions={() => setOpen({kind:"apps"})}
            /> : <>
                <div className="section-caption">
                    <h2>{prefix ? "Search results" : "All contacts"}</h2>
                    <span data-testid="count">{prefix ? contacts.length : status.contacts}</span>
                </div>
                {notLive && <p data-testid="not-live" role="status">Updates paused</p>}
                <ContactList contacts={contacts} selected={selected} onOpen={change} />
                {!contacts.length && prefix && <p className="empty-note" role="status">No contacts found</p>}
                {rows.more && <button className="show-more" onClick={more} data-testid="show-more">Show more</button>}
                <div className="profiles-pref" data-testid="profiles-line">
                    {!status.profiles_on ? (
                        <button onClick={() => void showProfiles(true)}>Show profile names and photos</button>
                    ) : !status.profiles_refused ? (
                        <button onClick={() => void showProfiles(false)}>Hide profile names and photos</button>
                    ) : (
                        <>
                            <p>Public cards couldn’t be reached.</p>
                            <button onClick={() => void showProfiles(true)} data-testid="ask-profiles">Try again</button>
                        </>
                    )}
                </div>
            </>}
        </>;
    };

    const said = fault ?? failure;
    const active = open?.kind;
    const detail = useRef<HTMLDivElement>(null);
    useEffect(() => {
        if (detail.current) detail.current.scrollTop = 0;
    }, [active, selected]);
    const ready = user && status;
    return (
        <Pictures.Provider value={plugin}>
        <PhotoBook api={plugin.cards} owner={user||""} preview={!!plugin.profile?.preview}>
        <main className="address-book" data-open={!!open} data-signed={!!user}>
            <aside className="sidebar" aria-label="Address book">
                <div className="people-heading">
                    <h1>Contacts</h1>
                    {ready && status.contacts > 0 && <>
                        <button type="button" aria-label="Add a contact" onClick={() => setOpen({kind:"add"})}
                            data-testid="add"><svg width="23" height="23" viewBox="0 0 24 24" stroke="currentColor"
                            strokeWidth="2" strokeLinecap="round" aria-hidden="true"><path d="M12 3v18M3 12h18"/></svg></button>
                        <DropdownMenu>
                            <DropdownMenuTrigger asChild>
                                <button type="button" aria-label="More" data-testid="more-menu"><MoreHorizontal /></button>
                            </DropdownMenuTrigger>
                            <DropdownMenuContent align="end" className="book-menu">
                                <DropdownMenuItem onSelect={() => setOpen({kind:"apps"})}>App permissions</DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => setOpen({kind:"bring-in"})}>Import contacts</DropdownMenuItem>
                                <DropdownMenuItem onSelect={() => setOpen({kind:"save"})}>Export contacts</DropdownMenuItem>
                            </DropdownMenuContent>
                        </DropdownMenu>
                    </>}
                </div>
                {said && user && <p role="alert" data-testid="fault">{said}</p>}
                <div className="people-scroll">{body()}</div>
                {user && <div className="sidebar-footer">
                    {plugin.cards && <button type="button" data-testid="open-blocked" aria-current={active === "blocked"}
                        onClick={() => setOpen({kind:"blocked"})}>
                        <svg width="18" height="18" viewBox="0 0 20 20" fill="none" stroke="currentColor"
                            strokeWidth="1.7" aria-hidden="true"><circle cx="10" cy="10" r="8"/><path d="M4 4l12 12"/></svg>
                        Blocked</button>}
                    {standsAlone && <header data-dock-hide>
                        <span data-testid="whoami">{user}</span><AccountMenu />
                    </header>}
                </div>}
            </aside>
            {!open && user && <section className="unselected">
                <UserRound size={68} strokeWidth={1.15} aria-hidden="true"/>
                <h2>{status?.contacts ? "Select a contact" : "Your address book"}</h2>
                <p>{status?.contacts ? "Choose a name to see their card." : "Open My card to add your details."}</p>
            </section>}
            <Dialog modal={false} open={!!open} onOpenChange={to => {if (!to) close();}}>
                <Detail ref={detail} onInteractOutside={event => event.preventDefault()}
                    aria-describedby={undefined} data-testid="dialog" className="contact-dialog">
                    <div className="detail-page">
                    {open?.kind === "blocked" && user && plugin.cards &&
                        <Blocked owner={user} cards={plugin.cards} account={open.account} />}
                    {open?.kind === "my-card" && user && (
                        <MyCard key={user} user={user} self={self} plugin={plugin} openApp={openApp} download={saveAs}
                            editPrivate={(contact) => setOpen({kind: "change", contact})} />
                    )}
                    {open?.kind === "add" && (
                        <AddContact
                            onAdd={(account, nickname, note) => command(plugin.call("add", { account, nickname, note }))}
                            onCancel={close}
                        />
                    )}
                    {open?.kind === "change" && user && (
                        <ChangeContact
                            key={user + "/" + open.contact.account}
                            owner={user}
                            settings={plugin.settings}
                            permissions={plugin}
                            review={review===open.contact.account} dismissReview={()=>setReview(null)}
                            cards={plugin.cards}
                            onBlock={account => setOpen({kind:"blocked",account})}
                            download={saveAs}
                            openApp={openApp}
                            contact={rows.contacts.find(c => c.account === open.contact.account) ?? open.contact}
                            onSave={(account, nickname, note) => command(plugin.call("edit", { account, nickname, note }))}
                            onRemove={(account) => command(plugin.call("remove", { account }))}
                            onCancel={close}
                        />
                    )}
                    {open?.kind === "save" && <SaveList onSave={save} onCancel={close} />}
                    {open?.kind === "bring-in" && <BringIn onBringIn={bringIn} onCancel={close} />}
                    {open?.kind === "brought-in" && <BroughtIn result={open.result} onDone={close} />}
                    {open?.kind === "apps" && <Apps apps={apps} error={fault} onTakeBack={(app) => void takeBack(app)} />}
                    </div>
                </Detail>
            </Dialog>
        </main>
        </PhotoBook>
        </Pictures.Provider>
    );
};
