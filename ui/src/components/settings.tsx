import { useEffect, useRef, useState } from "react";
import { ChevronRightIcon } from "../../vendor/lucide-react.js";
import { appNamePattern } from "../../shared/lib/account-form.ts";
import { Button } from "../../shared/shadcn/ui/button";
import { Input } from "../../shared/shadcn/ui/input";
import { why } from "../lib/words";
import type { ContactsPlugin, Stop } from "../lib/plugin";
import {
    TOGGLE, SLIDER, TEXT, CHOICE, STATUS, METRIC, LINK,
    type AppInfo, type Field, type LocalSettings, type Schema, type Snapshot, type Value,
} from "../lib/settings";
import "./settings.css";

type Context = { api: LocalSettings; owner: string; account: string };
type Provider = Context & { app: string; openApp: (app: string, path: string) => void };
type Installed = AppInfo & {app:string; revision:number; duplicate:boolean};
const initials = typeof Intl.Segmenter === "function" ? new Intl.Segmenter(undefined, {granularity:"grapheme"}) : null;
function monogram(name:string) {
    return (initials?.segment(name).containing(0)?.segment ?? Array.from(name)[0] ?? "").toLocaleUpperCase();
}
function tone(app:string) {
    let hash = 0;
    for (const char of app) hash = (hash * 31 + char.charCodeAt(0)) >>> 0;
    return hash % 8;
}
const nameKey = (name:string) => name.normalize("NFKC").toLocaleLowerCase();
function useApps(api:LocalSettings,owner:string,approved?:readonly string[]) {
    const [apps,setApps] = useState<Installed[]>();
    const [problem,setProblem] = useState("");
    useEffect(() => {
        if (approved && !approved.length) {
            setApps(undefined);
            return;
        }
        let active = true;
        let serial = 0;
        const fail = (error:unknown) => {
            if (!active) return;
            serial++;
            setApps([]);
            setProblem(why(error));
        };
        try {
            const stop = api.inventory(owner,names => {
                if (!active) return;
                const revision = ++serial;
                // An update can also replace an installed app's schema or disclosure.
                setApps(undefined);
                setProblem("");
                const installed = [...new Set(names.filter(name => appNamePattern.test(name) && (!approved || approved.includes(name))))];
                void Promise.allSettled(installed.map(async app => ({
                    ...await api.info(owner,app), app, revision,
                }))).then(results => {
                    if (!active || revision !== serial) return;
                    const rows = results.flatMap(row => row.status === "fulfilled"
                        ? [{...row.value, name:row.value.name.trim() || row.value.app}] : []);
                    const counts = new Map<string,number>();
                    for (const {name} of rows) {
                        const key = nameKey(name);
                        counts.set(key,(counts.get(key) ?? 0) + 1);
                    }
                    setApps(rows.map(row => ({...row, duplicate:counts.get(nameKey(row.name))! > 1})));
                    if (results.some(row => row.status === "rejected")) setProblem("Some apps couldn’t load.");
                });
            },fail);
            return () => {active = false; stop();};
        } catch (e) {fail(e);}
    },[api,owner,approved]);
    return {apps,problem};
}

function Control({ field, value, revision, save, pending, openLink }: {
    field: Field; value: Value; revision: bigint;
    save: (next: Value, base: bigint) => Promise<boolean>;
    pending: boolean; openLink: (path: string) => void;
}) {
    const [draft, setDraft] = useState<{ value: Value; base: bigint }>();
    const current = draft?.value ?? value;
    const change = (part: Partial<Value>) => setDraft({
        value: { ...current, ...part, inherited: false }, base: draft?.base ?? revision,
    });
    const { id, label, kind, help, min, max, step, choices } = field;
    const editable = kind >= TOGGLE && kind <= CHOICE;
    const stale = draft && revision !== draft.base;
    const length = kind === TEXT ? new TextEncoder().encode(current.text).length : 0;
    const oversized = kind === TEXT && length > max;
    const title = "setting-" + id;
    const submit = async () => {
        if (draft && !stale && !pending && !oversized && await save(draft.value, draft.base)) setDraft(undefined);
    };
    const link = kind === LINK && /^\/(?!\/)/.test(value.text) && !/[\\\x00-\x20]/.test(value.text);
    if (kind===LINK) return <div className="contact-field action-field" data-field={id}>
        <button className="contact-action" type="button" disabled={!link} onClick={()=>{if(link) openLink(value.text);}}>
            <span>{label}</span><span aria-hidden="true">↗</span>
        </button>
        <small>{link?help:"This action isn’t available."}</small>
    </div>;
    return (
        <div className="contact-field" data-field={id} role="group" aria-labelledby={title}>
            <div className="field-line">
                <div>
                    <strong id={title}>{label}</strong>
                    {editable && value.inherited && !draft && <small className="field-default">Default</small>}
                </div>
                {kind === TOGGLE && <button type="button" role="switch" aria-labelledby={title}
                    aria-checked={value.number !== 0} disabled={pending} className="field-switch"
                    onClick={() => void save({ id, number: value.number ? 0 : 1, inherited: false, text: "" }, revision)}>
                    <span />
                </button>}
                {kind === SLIDER && <output>{current.number}</output>}
                {kind === METRIC && <output>{value.text || value.number}</output>}
            </div>
            {help && <p className="text-muted-foreground">{help}</p>}
            {kind === STATUS && <p className="field-status">{value.text || "No activity"}</p>}
            {kind === METRIC && max > min && <meter aria-labelledby={title} min={min} max={max} value={value.number} />}
            {kind === SLIDER && <input aria-labelledby={title} disabled={pending} type="range"
                min={min} max={max} step={step || 1} value={current.number}
                onChange={(e) => change({ number: Number(e.target.value), text: "" })} />}
            {kind === CHOICE && <select aria-labelledby={title} disabled={pending} value={current.number}
                onChange={(e) => change({ number: Number(e.target.value), text: "" })}>
                {choices.map((name, index) => <option key={index} value={index}>{name}</option>)}
            </select>}
            {kind === TEXT && <Input aria-labelledby={title} autoComplete="off" spellCheck={false}
                disabled={pending} value={current.text} onChange={(e) => change({ text: e.target.value, number: 0 })}
                onKeyDown={(e) => { if (e.key === "Enter" && !e.nativeEvent.isComposing) void submit(); }} />}
            {oversized && <p role="alert">Shorten this entry before saving.</p>}
            {stale && <p role="alert">Settings changed while you were editing. Reload this field before saving.</p>}
            {draft ? <div className="field-actions">
                <Button type="button" size="sm" variant="outline" disabled={pending} onClick={() => setDraft(undefined)}>
                    {stale ? "Reload field" : "Cancel"}
                </Button>
                {!stale && <Button type="button" size="sm" disabled={pending || oversized} onClick={() => void submit()}>Save setting</Button>}
            </div> : editable && !value.inherited && <button type="button" className="field-reset"
                aria-label={`Restore default for ${label}`} disabled={pending}
                onClick={() => void save({ id, inherited: true, number: 0, text: "" }, revision)}>Restore default</button>}
        </div>
    );
}

// This component is mounted only after a positive, app-specific decision.
function Panel({ api, owner, app, account, openApp, retry }: Provider & {retry: () => void}) {
    const [schema, setSchema] = useState<Schema>();
    const [snapshot, setSnapshot] = useState<Snapshot>();
    const [fault, setFault] = useState("");
    const [feedback, setFeedback] = useState("");
    const [pending, setPending] = useState(false);
    useEffect(() => {
        let closed = false;
        let stop: (() => void) | undefined;
        const fail = (error: unknown) => {
            if (closed) return;
            setSnapshot(undefined);
            setSchema(undefined);
            setFault(why(error));
        };
        setFault("");
        setSchema(undefined);
        setSnapshot(undefined);
        setFeedback("");
        void api.schema(owner, app).then((result) => {
            if (closed) return;
            setSchema(result);
            stop = api.watch(owner, app, account, (live) => {
                if (!closed) setSnapshot(live);
            }, fail);
        }).catch(fail);
        return () => { closed = true; stop?.(); };
    }, [api, owner, app, account]);

    const save = async (value: Value, revision: bigint) => {
        if (pending || snapshot?.revision !== revision) return false;
        setPending(true);
        setFeedback("");
        try {
            await api.save(owner, app, { account, revision, value });
            setFeedback(value.inherited ? "Default restored." : "Saved on this device.");
            return true;
        } catch (error) {
            setFeedback(why(error));
            return false;
        } finally {
            setPending(false);
        }
    };
    if (fault) return <div className="contact-field">
        <p role="alert">{fault}</p>
        <Button type="button" variant="outline" size="sm" onClick={retry}>Try again</Button>
    </div>;
    if (!schema || !snapshot) return <div className="contact-field" role="status">Opening settings…</div>;
    return (
        <div className="contact-fields" aria-busy={pending}>
            {schema.fields.length === 0 && <p className="contact-field">No settings for this person.</p>}
            {schema.fields.map(field => {
                const value = snapshot.values.find(v => v.id === field.id);
                if (!value || field.kind < TOGGLE || field.kind > LINK) return (
                    <p key={field.id} className="contact-field">{field.label} · Unavailable</p>
                );
                return <Control key={field.id} field={field} value={value} revision={snapshot.revision}
                    save={save} pending={pending} openLink={path => openApp(app, path)} />;
            })}
            <p role="status" aria-live="polite" className="field-feedback">{pending ? "Saving…" : feedback}</p>
        </div>
    );
}

function PermissionPanel(props: Provider & AppInfo & { cancel: () => void }) {
    const {api, owner, app, account, cancel} = props;
    const [allowed, setAllowed] = useState<boolean>();
    const [busy, setBusy] = useState(false);
    const [error, setError] = useState("");
    const [attempt, setAttempt] = useState(0);
    const consent = useRef<HTMLDivElement>(null);
    useEffect(() => {
        if (allowed === false) consent.current?.scrollIntoView({block:"nearest"});
    },[allowed]);
    useEffect(() => {
        let closed = false;
        void api.access(owner, app).then(value => {
            if (!closed) setAllowed(value);
        }).catch(cause => { if (!closed) setError(why(cause)); });
        return () => { closed = true; };
    }, [owner,api,app,attempt]);
    const retry = () => {
        setAllowed(undefined);
        setError("");
        setAttempt(last => last + 1);
    };
    const change = async (allow: boolean) => {
        if (busy) return;
        setBusy(true);
        setAllowed(undefined); // Withdraw the watch immediately when revoking.
        setError("");
        try {
            const result = await api.allow(owner, app, allow, allow && props.blockChecks);
            if (result !== allow) throw Error("The permission change was not saved.");
            setAllowed(result);
        } catch (cause) {
            setError(why(cause));
        } finally {
            setBusy(false);
        }
    };
    if (error) return <div className="contact-field">
        <p role="alert">{error}</p>
        <Button type="button" size="sm" variant="outline" onClick={retry}>Check permission again</Button>
    </div>;
    if (allowed === undefined) return <p className="contact-field" role="status">
        {busy ? "Updating permission…" : "Checking access…"}
    </p>;
    if (!allowed) return <div ref={consent} className="contact-field card-consent">
        <strong>Let <bdi>{props.name}</bdi> add to contact cards?</strong>
        <p>@{app} will see @{account} and the account name on each card you open.</p>
        {props.blockChecks && <p>It can also check whether an account is blocked. Your reason stays private.</p>}
        <p>Your contact list, notes and addresses stay private. Checking who’s in your contacts needs separate permission.</p>
        <div className="field-actions">
            <Button type="button" size="sm" variant="outline" onClick={cancel}>Cancel</Button>
            <Button type="button" size="sm" data-testid="allow-card" onClick={() => void change(true)}>Allow card access</Button>
        </div>
    </div>;
    return <>
        <div className="contact-grant">
            <span>@{app} can see whose cards you open{props.blockChecks ? " and check if someone is blocked" : ""}.</span>
            <Button type="button" size="sm" data-testid="revoke-card" variant="outline"
                onClick={() => void change(false)}>Revoke card access</Button>
        </div>
        <Panel {...props} retry={retry} />
    </>;
}

/** Use only read-only status and metric fields. An unresponsive app must
 * never stop the personal note editor or another provider from appearing. */
function Annotation({api,owner,account,app,name,open}: Context & {app:string; name:string; open:()=>void}) {
    const [rows, setRows] = useState<{id:number; label:string; value:string}[]>([]);
    useEffect(() => {
        let closed = false;
        let stop: Stop | undefined;
        const fail = () => {
            if (closed) return;
            closed = true;
            setRows([]);
            stop?.();
        };
        const start = async () => {
            if (!await api.access(owner,app) || closed) return;
            const schema = await api.schema(owner,app);
            const fields = schema.fields.filter(f => f.kind === STATUS || f.kind === METRIC);
            if (closed || !fields.length) return;
            stop = api.watch(owner, app, account, snapshot => {
                if (closed) return;
                const next = [];
                for (const field of fields) {
                    const value = snapshot.values.find(v => v.id === field.id);
                    if (!value) continue;
                    const text = value.text || (field.kind === METRIC ? String(value.number) : "");
                    if (text) next.push({id:field.id,label:field.label,value:text});
                }
                setRows(next);
            },fail);
            if (closed) stop();
        };
        void start().catch(fail);
        return () => { closed = true; stop?.(); };
    },[api,owner,account,app]);
    if (!rows.length) return null;
    return <button type="button" className="card-annotation" data-provider={app}
        onClick={open} aria-label={`Open ${app} settings`}>
        <span className="annotation-app"><strong>{name}</strong><ChevronRightIcon size={14} aria-hidden="true" /></span>
        {rows.map(row => <span key={row.id} className="annotation-row">
            <span>{row.label}</span><bdi>{row.value}</bdi>
        </span>)}
    </button>;
}

export function CardAnnotations({api,owner,account,permissions,open}: Context & {
    permissions: Pick<ContactsPlugin,"watchPermissions">; open: (app:string) => void;
}) {
    const [approvedApps, setApps] = useState<string[]>([]);
    const {apps} = useApps(api,owner,approvedApps);
    useEffect(() => {
        let closed = false;
        const stop = permissions.watchPermissions(item => {
            if (closed) return;
            const approved = new Set<string>();
            if (item.data && !item.error) for (const grant of item.data) {
                if ((grant.what !== "annotate" && grant.what !== "annotate-blocks") || !grant.app.endsWith("/annotate")) continue;
                const name = grant.app.slice(0, -"/annotate".length);
                if (appNamePattern.test(name)) approved.add(name);
            }
            const next = [...approved];
            setApps(previous => previous.length === next.length && previous.every(name => approved.has(name)) ? previous : next);
        });
        return () => { closed = true; stop(); };
    }, [permissions,owner]);
    if (!apps?.some(({app})=>approvedApps.includes(app))) return null;
    return <section className="card-annotations" data-testid="card-annotations" aria-label="Information from allowed apps">
        {apps.filter(({app})=>approvedApps.includes(app)).map(({app,name,revision,duplicate}) =>
            <Annotation key={app + "/" + revision} name={duplicate ? name+" · @"+app : name} api={api} app={app} owner={owner} account={account} open={() => open(app)} />)}
    </section>;
}

export function ContactSettings({ api, owner, account, openApp, initialApp }: Context & Pick<Provider, "openApp"> & {initialApp?:string}) {
    const {apps:providers,problem} = useApps(api,owner);
    const [selected,setSelected] = useState(initialApp || "");
    useEffect(() => {
        if (providers && !providers.some(p => p.app === selected)) setSelected("");
    }, [providers,selected]);
    return (
        <div className="contact-settings" data-testid="contact-settings">
            <p className="text-muted-foreground">Choose an app to see what it can add to this card.</p>
            {problem ? <p role="alert">{problem}</p> : !providers ? <p role="status">Loading apps…</p>
                : !providers.length && <p>No apps offer settings.</p>}
            {providers?.map(({app,name,blockChecks,revision,duplicate}) => {
                const active = selected === app;
                return <section key={app+"/"+revision} className="contact-provider" data-app={app}>
                    <button type="button" aria-expanded={active} aria-controls={active ? "contact-panel" : undefined}
                        onClick={() => setSelected(active ? "" : app)}>
                        <span className="provider-letter" data-tone={tone(app)} aria-hidden="true">{monogram(name)}</span>
                        <span className="provider-name"><strong dir="auto">{name}</strong>{duplicate && <small>@{app}</small>}</span>
                        <ChevronRightIcon aria-hidden="true" size={16} />
                    </button>
                    {active && <div id="contact-panel">
                        <PermissionPanel name={name} blockChecks={blockChecks} api={api} owner={owner} account={account} app={app}
                            openApp={openApp} cancel={() => setSelected("")} />
                    </div>}
                </section>;
            })}

        </div>
    );
}
