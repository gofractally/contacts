import { useRef, useState } from "react";
import { CheckIcon, ChevronRightIcon } from "../../vendor/lucide-react.js";
import { DialogTitle } from "../../shared/shadcn/ui/dialog";
import type { Imported } from "../lib/plugin";
import { broughtIn } from "../lib/words";
import { Toolbar } from "./chrome";
import "./transfer.css";

function ContactFile() {
    return <svg className="transfer-icon" width="34" height="34" viewBox="0 0 34 34"
        fill="none" stroke="currentColor" strokeWidth="1.65" strokeLinecap="round"
        strokeLinejoin="round" aria-hidden="true">
        <path d="M11 6h8l6 6v13a3 3 0 0 1-3 3H11a3 3 0 0 1-3-3V9a3 3 0 0 1 3-3ZM19 6v4a2 2 0 0 0 2 2h4"/>
        <circle cx="16.5" cy="16.5" r="2.25"/>
        <path d="M12 23.5c.8-4 8.2-4 9 0"/>
    </svg>;
}

export function SaveList({onSave, onCancel}: {
    onSave: () => Promise<string | null>;
    onCancel: () => void;
}) {
    const [said, setSaid] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);
    async function save() {
        setBusy(true);
        try { setSaid(await onSave()); }
        finally { setBusy(false); }
    }
    return <div className="transfer-page" data-testid="save-list">
        <Toolbar title="Export Contacts" cancel={onCancel}
            action={<button type="button" disabled={busy} onClick={save}>Export</button>} />
        <section>
            <div className="transfer-file">
                <ContactFile />
                <div>contacts.json<small>Accounts, nicknames, and notes</small></div>
            </div>
            <p className="transfer-note">Anyone who has the file can read your contacts&apos; names and notes.</p>
        </section>
        {said && <p className="transfer-note" role="alert" data-testid="said">{said}</p>}
    </div>;
}

export function BringIn({onBringIn, onCancel}: {
    onBringIn: (text: string, replace: boolean) => Promise<string | null>;
    onCancel: () => void;
}) {
    const input = useRef<HTMLInputElement>(null);
    const [file, setFile] = useState<File | null>(null);
    const [replace, setReplace] = useState(false);
    const [said, setSaid] = useState<string | null>(null);
    const [busy, setBusy] = useState(false);

    async function submit() {
        if (!file || busy) return;
        setBusy(true);
        setSaid(null);
        try {
            const text = await file.text();
            if (input.current) setSaid(await onBringIn(text, replace));
        } catch {
            setSaid("Couldn’t read the file. Choose it again or try another file.");
        } finally {
            setBusy(false);
        }
    }
    return <form className="transfer-page" data-testid="bring-in-form" aria-busy={busy}
        onSubmit={event => {event.preventDefault(); void submit();}}>
        <Toolbar title="Import Contacts" cancel={onCancel}
            action={<button type="submit" disabled={!file || busy}>Import</button>} />
        <section>
            <button className="transfer-file" type="button" onClick={() => input.current?.click()} disabled={busy}>
                <ContactFile />
                <span>
                    {file && <bdi data-testid="file-name" title={file.name}>{file.name}</bdi>}
                    <span className="transfer-choose">{file ? "Choose Another File…" : "Choose File…"}</span>
                </span>
                <ChevronRightIcon size={17} aria-hidden="true" />
            </button>
            <input ref={input} type="file" hidden data-testid="file-input" aria-label="Contacts file"
                onChange={event => {
                    const selection = event.currentTarget.files?.[0];
                    if (selection) {
                        // Match the import_list limit before reading the file into memory.
                        if (selection.size > 512 * 1024) {
                            setFile(null);
                            setSaid("This file is too large. Choose a file up to 512 KB.");
                        } else {
                            setFile(selection);
                            setSaid(null);
                        }
                        event.currentTarget.value = "";
                    }
                }} />
            {said ? <p className="transfer-note" role="alert" data-testid="said">{said}</p> :
                busy ? <p role="status" className="transfer-note">Importing contacts…</p> :
                <p className="transfer-note">{file ? "New contacts will be added on this device." : "Choose a file you exported from Contacts."}</p>}
        </section>
        <fieldset disabled={busy} aria-describedby="duplicate-hint">
            <legend>Duplicate Contacts</legend>
            <div className="transfer-options">
                <label>
                    <input type="radio" name="replace" checked={!replace} onChange={() => setReplace(false)} data-testid="keep-mine" />
                    Keep Existing Details
                    <CheckIcon size={20} strokeWidth={2.6} aria-hidden="true" />
                </label>
                <label>
                    <input type="radio" name="replace" checked={replace} onChange={() => setReplace(true)} data-testid="use-file" />
                    Use Details from File
                    <CheckIcon size={20} strokeWidth={2.6} aria-hidden="true" />
                </label>
            </div>
            <p id="duplicate-hint" className="transfer-note" aria-live="polite">
                {replace ? "Imported nicknames and notes will replace yours for matching accounts."
                         : "Your existing nicknames and notes won’t change."}
            </p>
        </fieldset>
    </form>;
}

export function BroughtIn({result, onDone}: {result: Imported; onDone: () => void}) {
    return <div className="transfer-page" data-testid="brought-in">
        <div className="card-toolbar">
            <span aria-hidden="true" />
            <DialogTitle>Import Complete</DialogTitle>
            <div><button type="button" autoFocus onClick={onDone}>Done</button></div>
        </div>
        <p role="status" className="transfer-file"><ContactFile />{broughtIn(result)}</p>
        {result.skipped.length > 0 && <section>
            <h3>Skipped Contacts</h3>
            <dl className="transfer-options">
                {result.skipped.map((skipped, i) => (
                    <div key={i} data-testid="left-out">
                        <dt>{skipped.account}</dt>
                        <dd>{skipped.text}</dd>
                    </div>
                ))}
            </dl>
        </section>}
    </div>;
}
