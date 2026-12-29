import type { Granted } from "../lib/plugin";

import { dayOf } from "../lib/words";
import { fieldName } from "../lib/suggestion";

import { Toolbar } from "./chrome";

function description(grant: Granted) {
    if (grant.what === "annotate" || grant.what === "annotate-blocks") {
        const app = grant.app.replace(/\/annotate$/, "");
        return `${app} · See whose cards you open${grant.what === "annotate-blocks" ? " and check if someone is blocked" : ""}`;
    }
    if (grant.what === "trust") {
        const app = grant.app.replace(/\/trust$/, "");
        return `${app} · Check if someone is a contact`;
    }
    if (grant.what === "field") {
        const [app, , account, key] = grant.app.split("/");
        return `${app} · @${account} · ${fieldName(key) || key}`;
    }
    return grant.app + " · Look up names";
}

/** Local grants from the permissions watch. */
export const Apps = ({
    apps, error,
    onTakeBack,
}: {
    apps: Granted[]; error:string|null;
    onTakeBack: (app: string) => void;
}) => (
    <div className="book-page" data-testid="apps">
        <Toolbar title="App permissions" />
        {error && <p role="alert">{error}</p>}
        <ul className="group-list">
            {apps.map(granted => (
                <li key={granted.app} className="permission-row" data-testid="app-row" data-app={granted.app}>
                    <div><strong>{description(granted)}</strong><small>Since {dayOf(granted.since)}</small></div>
                    <button type="button" className="danger" onClick={() => onTakeBack(granted.app)}>Revoke</button>
                </li>
            ))}
        </ul>
        <p className="fine">{apps.length ? "Revoking access stops future requests from using this permission." : "No apps have permission yet."}</p>
    </div>
);
