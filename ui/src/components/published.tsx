import { useEffect, useState } from "react";
import { siblingUrl } from "@psibase/common-lib";
import type { ContactsPlugin, PublishedKeys, Live } from "../lib/plugin";
import { Toolbar } from "./chrome";

export function Published({ plugin, user, back }: {
    plugin: ContactsPlugin; user: string; back: () => void;
}) {
    const [item, setItem] = useState<Live<PublishedKeys>>();
    useEffect(() => {
        let active = true;
        const stop = plugin.watchKeys?.(next => {
            if (active && plugin.state().user === user) setItem(next);
        });
        const session = plugin.onSession(() => setItem(undefined));
        return () => { active = false; stop?.(); session(); };
    }, [plugin, user]);
    const data = item?.data;
    return <div className="book-page" data-testid="published-keys">
        <Toolbar title="Published keys" back={back} />
        <div className="private-details">
            <p>These public keys let others verify messages from @{user} or send you encrypted messages.</p>
            {item?.error ? <p role="alert">Couldn’t load your keys. Go back and try again.</p> :
                !data ? <p role="status">Loading keys…</p> :
                !data.rows.length ? <p role="status">You haven’t published any keys yet.</p> :
                <section className="group-list" aria-label="Your public keys">
                    {data.rows.map(row =>
                        <div key={row.kind+"-"+row.app} className="card-link">
                            <span>{row.app ? "@"+row.app : row.kind === 4 ? "Account keys" : "First contact"}
                                <small>{row.kind === 4 ? "Signing and encryption" : "Encryption"}</small>
                            </span>
                        </div>)}
                </section>}
            {data?.more && <p>Showing the first 256 apps.</p>}
            <a className="card-link" href={siblingUrl(undefined,"home","/#settings/keys")} target="_blank" rel="noopener noreferrer">
                Manage published keys in Home
            </a>
        </div>
    </div>;
}
