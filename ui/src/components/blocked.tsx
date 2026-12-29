import { useEffect, useState } from "react";
import { accountNamePattern } from "../../shared/lib/account-form.ts";
import { Button } from "../../shared/shadcn/ui/button";
import { Toolbar } from "./chrome";
import { Input } from "../../shared/shadcn/ui/input";
import { Label } from "../../shared/shadcn/ui/label";
import { BLOCK, UNBLOCK, type Cards, type Details } from "../lib/private-card";
import { why } from "../lib/words";
import { Face } from "./face";
import "./private-details.css";

type Context = { owner: string; cards: Cards };
const normalize = (word: string) => word.trim().replace(/^@/, "").toLowerCase();
const limit = 280;

function BlockReason({ cards, owner, account, back }: Context & { account: string; back: () => void }) {
    const [current, setCurrent] = useState<Details>();
    const [draft, setDraft] = useState<{ text: string; revision: bigint }>();
    const [pending, setPending] = useState(false);
    const [message, setMessage] = useState("");
    const [error, setError] = useState("");
    useEffect(() => {
        let closed = false;
        const failed = (e: unknown) => {
            if (closed) return;
            setCurrent(undefined);
            setDraft(undefined);
            setError(why(e));
        };
        try {
            const stop = cards.watchBlock(owner,account,value => {
                if (closed) return;
                setCurrent(value);
                setError("");
                setMessage("");
            },failed);
            return () => { closed = true; stop(); };
        } catch (e) { failed(e); }
    }, [cards,owner,account]);
    const text = draft?.text ?? current?.text ?? "";
    const bytes = new TextEncoder().encode(text).length;
    const stale = draft && draft.revision !== current?.revision;
    const submit = async (op: typeof BLOCK | typeof UNBLOCK) => {
        if (!current || stale || pending || (op === BLOCK && bytes > limit)) return;
        setPending(true);
        setError("");
        setMessage("");
        try {
            await cards.request(owner, {op, account, revision:current.revision, ...(op === BLOCK ? {text} : {})});
            setDraft(undefined);
            setMessage(op === UNBLOCK ? "Unblocked. Private reason removed." :
                current.available ? "Private reason saved." : "Account blocked.");
        } catch (e) { setError(why(e)); }
        finally { setPending(false); }
    };
    return <div className="device-grid" data-testid="block-reason">
        <div className="device-wide">
            <Face contact={{account,avatar:""}} size={56} /><strong>@{account}</strong>
            <p>{current ? current.available ? "Blocked" : "Not blocked" : !error && "Checking…"}</p>
        </div>
        {current && <div className="device-wide">
            <Label htmlFor="block-why">Private reason (optional)</Label>
            <textarea id="block-why" readOnly={!!stale || pending} rows={3} autoComplete="off" spellCheck={false}
                value={text} aria-describedby="reason-limit" aria-invalid={bytes > limit}
                onChange={e => { setDraft({text:e.target.value,revision:current.revision}); setMessage(""); }} />
            <p id="reason-limit" role={bytes > limit ? "alert" : undefined}>{bytes > limit ? "Shorten your reason before saving." : "Only you can read this."}</p>
        </div>}
        {stale && <p className="device-wide" role="alert">This block changed elsewhere. Reload before saving.</p>}
        {error && <p className="device-wide" role="alert">{error}</p>}
        {message && <p className="device-wide" role="status">{message}</p>}
        <div className="device-wide">
            <div className="device-actions">
                <Button variant="outline" disabled={pending} onClick={back}>Blocked list</Button>
                {stale ? <Button variant="outline" onClick={() => setDraft(undefined)}>Reload reason</Button> :
                    current && <>
                        {current.available && <Button variant="outline" disabled={pending} onClick={() => void submit(UNBLOCK)}>Unblock</Button>}
                        <Button disabled={pending || bytes > limit || (current.available && text === current.text)}
                            onClick={() => void submit(BLOCK)}>
                            {current.available ? "Save reason" : "Block account"}
                        </Button>
                    </>}
            </div>
        </div>
    </div>;
}

export function Blocked({ cards, owner, account }: Context & { account?: string }) {
    const [input, setInput] = useState("");
    const [selected, setSelected] = useState(account === owner ? "" : account || "");
    const [list, setList] = useState<string[]>();
    const [error, setError] = useState("");
    const who = normalize(input);
    const valid = who !== owner && accountNamePattern.test(who);
    useEffect(() => {
        let closed = false;
        const fail = (e: unknown) => { if (!closed) setError(why(e)); };
        try {
            const stop = cards.blocked(owner, values => {
                if (!closed) { setList(values); setError(""); }
            },fail);
            return () => { closed = true; stop(); };
        } catch (e) { fail(e); }
    }, [cards,owner]);
    return <div className="private-details" data-testid="blocked">
        <Toolbar title="Blocked" />
        <p>Apps that support blocking may hide incoming messages. Your list and reasons stay private. This won’t remove a contact.</p>
        {selected ? <BlockReason key={selected} account={selected} cards={cards} owner={owner}
            back={() => { setSelected(""); setInput(""); }} /> :
            <>
                <form className="space-y-2" onSubmit={event => {
                    event.preventDefault();
                    if (valid) setSelected(who);
                }}>
                    <Label htmlFor="block-who">Account to block or review</Label>
                    <div className="device-actions">
                        <Input id="block-who" placeholder="@account" value={input} autoComplete="off" autoCapitalize="none"
                            spellCheck={false} onChange={e => setInput(e.target.value)} />
                        <Button type="submit" disabled={!valid}>Review</Button>
                    </div>
                    {!valid && who && <p role="alert">{who === owner ? "You can’t block yourself." : "Enter a valid account name."}</p>}
                </form>
                {error ? <p role="alert">{error}</p> : !list ? <p role="status">Loading…</p> :
                    !list.length ? <p>No accounts blocked.</p> :
                    <ul className="group-list" aria-label="Blocked accounts">{list.map(name =>
                        <li key={name}>
                            <button className="hover:bg-muted flex w-full items-center gap-3 rounded-lg px-2 py-3 text-left"
                                onClick={() => setSelected(name)} data-testid="blocked-account" data-account={name}>
                                <Face contact={{account:name, avatar:""}} size={32} />
                                <strong className="min-w-0 truncate">@{name}</strong>
                                <span className="text-muted-foreground ml-auto">Review</span>
                            </button>
                        </li>)}</ul>}
            </>}
    </div>;
}
