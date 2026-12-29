import { useEffect, useRef, useState } from "react";
import { Button } from "../../shared/shadcn/ui/button";
import { Toolbar } from "./chrome";
import { Input } from "../../shared/shadcn/ui/input";
import { Label } from "../../shared/shadcn/ui/label";
import {
    AVAILABLE, MINE, SEARCH, REFRESH, PARSE, EXPORT, SAVE, CLEAR,
    MAX_VCARD, blankCard, type Cards, type DeviceCard, type DetailKey, type Details,
} from "../lib/private-card";
import { devicePicker, type DeviceContact, type Picker } from "../lib/device";
import { why } from "../lib/words";
import "./private-details.css";

const fields: [DetailKey, string, number][] = [
    ["name", "Full name", 254], ["email", "Email", 254], ["phone", "Phone", 64],
    ["street", "Street address", 512], ["city", "City", 120], ["region", "State or region", 120],
    ["postal", "Postal code", 32], ["country", "Country", 120],
];
const length = (text: string) => new TextEncoder().encode(text).length;
const tooLong = (card: DeviceCard) => fields.some(([key, , limit]) => length(card[key]) > limit);
const first = (values?: string[]) => values?.find(v => v.trim())?.trim() || "";
const fromPicker = (person: DeviceContact): DeviceCard => {
    const a = person.address?.[0];
    return {
        ...blankCard(), name: first(person.name), phone: first(person.tel), email: first(person.email),
        street: a?.addressLine?.filter(Boolean).join("\n") || "", city: a?.city || "",
        region: a?.region || "", country: a?.country || "", postal: a?.postalCode || "",
    };
};

export type Download = (name: string, data: string, type: string) => void;
type Props = {
    api: Cards;
    owner: string;
    account: string;
    back: () => void;
    download: Download;
};
type Draft = { revision: bigint; card: DeviceCard };
type Choices = { revision: bigint; options: DeviceCard[]; more: boolean; source: string };

export function PrivateDetails({ api, owner, account, back, download }: Props) {
    const [live, setLive] = useState<Details>();
    const [draft, setDraft] = useState<Draft>();
    const [choices, setChoices] = useState<Choices>();
    const [picker, setPicker] = useState<Picker>();
    const [mac, setMac] = useState(false);
    const [search, setSearch] = useState("");
    const [pending, setPending] = useState("");
    const [error, setError] = useState("");
    const [notice, setNotice] = useState("");
    const [confirm, setConfirm] = useState<"clear" | "export" | "">("");
    const fileInput = useRef<HTMLInputElement>(null);
    const alive = useRef(false);
    useEffect(() => {
        alive.current = true;
        let closed = false;
        let stop: (() => void) | undefined;
        const failed = (cause: unknown) => {
            if (closed) return;
            setLive(undefined);
            setDraft(undefined);
            setChoices(undefined);
            setError(why(cause));
        };
        try {
            stop = api.watch(owner, account, value => {
                if (closed) return;
                setLive(value);
                setChoices(undefined);
                setConfirm("");
            }, failed);
        } catch (cause) { failed(cause); }
        // These two capability checks never read the user's address book.
        void api.request(owner, {op: AVAILABLE}).then(result => {
            if (!closed) setMac(result.available);
        }).catch(() => {});
        void devicePicker().then(pick => {
            if (!closed && pick) setPicker(() => pick);
        }).catch(() => {});
        return () => { closed = true; alive.current = false; stop?.(); };
    }, [api, owner, account]);

    const saved = live?.cards[0];
    const card = draft?.card ?? saved ?? blankCard();
    const stale = draft && draft.revision !== live?.revision;
    const hasDetails = fields.some(([key]) => card[key].trim());
    const busy = !!pending;
    function stage(next: DeviceCard, revision: bigint, message = "") {
        setDraft({revision, card: next});
        setChoices(undefined);
        setConfirm("");
        setNotice(message);
        setError("");
    }
    const run = async (message: string, operation: () => Promise<void>) => {
        if (busy || !live) return;
        setError("");
        setNotice("");
        setPending(message);
        try {
            await operation();
        } catch (cause) {
            if (alive.current && (cause as Error)?.name !== "AbortError") setError(why(cause));
        } finally {
            if (alive.current) setPending("");
        }
    };

    if (!live) return <div className="space-y-4">
        <Toolbar title="Private details" back={back} />
        <p role={error ? "alert" : "status"}>{error || "Opening…"}</p>
        <Button variant="outline" onClick={back}>Back to card</Button>
    </div>;
    const { revision } = live;
    const offer = (items: Details, source: string) => {
        if (!alive.current) return;
        if (!items.cards.length) throw Error("No matching details found.");
        if (items.cards.length === 1 && !items.more) {
            stage(items.cards[0], revision, "Review the imported details, then save to keep them.");
        } else {
            setChoices({revision, source, options: items.cards, more: items.more});
        }
    };
    const fromFile = (file: File) => run("Reading vCard…", async () => {
        if (file.size > MAX_VCARD) throw Error("Choose a vCard file of 512 KiB or less.");
        const text = new TextDecoder("utf-8", {fatal:true}).decode(await file.arrayBuffer());
        if (alive.current) offer(await api.request(owner, {op: PARSE, text}), "vCard");
    });
    const find = () => run("Searching Mac Contacts…", async () => {
        const text = search.trim();
        if (!text || length(text) > 120) throw Error("Try a shorter name.");
        offer(await api.request(owner, {op: SEARCH, text}), "Mac Contacts");
    });
    const loadMac = (op: typeof MINE | typeof REFRESH) => run("Reading Mac Contacts…", async () => {
        const link = {...blankCard(), os_id: op === REFRESH ? card.os_id : ""};
        offer(await api.request(owner, {op, card: link}), "Mac Contacts");
    });
    const commit = (op: typeof CLEAR | typeof SAVE) => run("Saving…", async () => {
        if (stale || (op === SAVE && (!draft || !hasDetails || tooLong(card)))) return;
        await api.request(owner, {op, account, revision, ...(op === SAVE ? {card} : {})});
        if (!alive.current) return;
        setDraft(undefined);
        setConfirm("");
        setNotice(op === CLEAR ? "Private details cleared." : "Details saved.");
    });
    const exportFile = () => run("Preparing vCard…", async () => {
        const result = await api.request(owner, {op: EXPORT, account, revision});
        if (!alive.current) return;
        download("contact.vcf", result.text, "text/vcard;charset=utf-8");
        setConfirm("");
        setNotice("vCard prepared.");
    });
    const importing = choices && choices.revision === revision;
    return <div className="private-details" data-testid="private-details">
        <Toolbar title="Private details" back={back} />
        <p>Only you can see these details for @{account}. Apps must ask before you share them.</p>

        <details className="device-source">
            <summary>Import contact details</summary>
            <p>Review imported details before saving.</p>
            <fieldset disabled={busy || !!stale} className="device-actions">
                <input ref={fileInput} type="file" hidden data-testid="vcard-input"
                    accept=".vcf,.vcard,text/vcard,text/x-vcard" onChange={e => {
                        const file = e.currentTarget.files?.[0];
                        e.currentTarget.value = "";
                        if (file) void fromFile(file);
                    }} />
                <Button type="button" variant="outline" onClick={() => fileInput.current?.click()}>Import vCard</Button>
                {picker && <Button type="button" variant="outline" onClick={() => void run("Choosing a contact…", async () => {
                    const picked = await picker();
                    if (picked && alive.current) stage(fromPicker(picked), revision, "Review these details before saving.");
                })}>Choose a contact</Button>}
                {mac && owner === account && <Button type="button" variant="outline" onClick={() => void loadMac(MINE)}>Use Mac My Card</Button>}
            </fieldset>
            {mac && <div className="device-mac">
                <Label htmlFor="device-query">Find a person in Mac Contacts</Label>
                <div className="device-actions">
                    <Input id="device-query" value={search} autoComplete="off" spellCheck={false}
                        onChange={e => { setSearch(e.target.value); setChoices(undefined); }}
                        onKeyDown={e => { if (e.key === "Enter" && !e.nativeEvent.isComposing && !stale) void find(); }} />
                    <Button type="button" variant="outline" disabled={busy || !!stale || !search.trim()} onClick={() => void find()}>Search Mac</Button>
                </div>
            </div>}
            {!mac && !picker && <p>Use a .vcf file from your address book.</p>}
            {importing && <div className="device-options">
                <p>{choices.source} · Choose one person</p>
                {choices.options.map((person,i) => <button key={i} type="button" disabled={busy}
                    onClick={() => stage(person, choices.revision, "Review the imported details, then save to keep them.")}>
                    <strong>{person.name || "Unnamed person"}</strong>
                    <span>{[person.email, person.phone, person.street].filter(Boolean).join(" · ")}</span>
                </button>)}
                {choices.more && <p>Showing the first matches. Try a narrower search or a smaller file.</p>}
                <Button type="button" variant="outline" onClick={() => setChoices(undefined)}>Cancel selection</Button>
            </div>}
        </details>
        {card.os_id && <section className="device-source">
            <strong>Linked to Mac Contacts</strong>
            <p>Refresh to review changes. Unlink keeps the current details. Neither action edits the original.</p>
            <div className="device-actions">
                {mac && <Button type="button" variant="outline" disabled={busy || !!stale} onClick={() => void loadMac(REFRESH)}>Refresh from Mac</Button>}
                <Button type="button" variant="outline" disabled={busy || !!stale}
                    onClick={() => stage({...card, os_id: ""}, revision, "Save to remove the link on this device.")}>Unlink</Button>
            </div>
        </section>}
        {stale && <p role="alert">Details changed elsewhere. Reload before saving.</p>}
        <fieldset disabled={busy || !!stale || !!confirm} className="device-grid">
            {fields.map(([key, label, limit], index) => {
                const id = "device-part-" + index;
                const value = card[key];
                const bytes = length(value);
                const props = {
                    id, value, autoComplete:"off", spellCheck:false, "aria-invalid":bytes > limit,
                    onChange: (e: {target:{value:string}}) => stage({...card, [key]:e.target.value}, revision),
                };
                return <div key={key} className={index < 4 ? "device-wide" : undefined}>
                    <Label htmlFor={id}>{label}</Label>
                    {key === "street" ? <textarea rows={2} {...props} /> :
                        <Input {...props} inputMode={key === "phone" ? "tel" : key === "email" ? "email" : "text"} />}
                    {bytes > limit && <small role="alert">Please shorten this field.</small>}
                </div>;
            })}
        </fieldset>
        {error && <p role="alert">{error}</p>}
        <p role="status">{pending || notice}</p>
        {draft ? <div className="device-actions">
            <Button variant="outline" disabled={busy} onClick={() => {
                setDraft(undefined); setError(""); setNotice("");
            }}>{stale ? "Reload details" : "Discard draft"}</Button>
            <Button disabled={busy || !!stale || !hasDetails || tooLong(card)} onClick={() => void commit(SAVE)}>Save private details</Button>
        </div> : confirm ? <div className="device-source">
            <p>{confirm === "clear" ? "Clear these details and any link to your address book? Your original contact won’t change." :
                "The file includes the saved details shown above. Anyone who receives it can read them."}</p>
            <div className="device-actions">
                <Button variant="outline" disabled={busy} onClick={() => setConfirm("")}>Cancel</Button>
                {confirm === "clear" ? <Button variant="destructive" disabled={busy} onClick={() => void commit(CLEAR)}>Clear details</Button> :
                    <Button disabled={busy} onClick={() => void exportFile()}>Download vCard</Button>}
            </div>
        </div> : <div className="device-actions">
            <Button variant="outline" onClick={back}>Back to card</Button>
            {saved && <>
                <Button variant="outline" disabled={busy} onClick={() => setConfirm("export")}>Export vCard</Button>
                <Button variant="destructive" disabled={busy} onClick={() => setConfirm("clear")}>Clear</Button>
            </>}
        </div>}
    </div>;
}
