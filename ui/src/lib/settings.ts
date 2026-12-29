// Mirrors contacts_client_api::contact_settings. Discovery, authorization and
// schema calls never contain a contact ID. A provider needs a local grant
// before it can receive any opened card's account ID.
// @ts-ignore The bundled PSIO runtime is vendored as JavaScript.
import { PsszSchema } from "../../psio/pssz.js";
import type { ClientPlugin } from "@psibase/common-lib";
import type { Methods, Stop } from "./plugin";

export const TOGGLE = 1, SLIDER = 2, TEXT = 3, CHOICE = 4, STATUS = 5, METRIC = 6, LINK = 7;
export type Field = {
    id: number; kind: number; label: string; help: string;
    min: number; max: number; step: number; choices: string[];
};
export type Schema = { version: number; fields: Field[] };
export type Value = { id: number; inherited: boolean; number: number; text: string };
export type Snapshot = { revision: bigint; values: Value[] };
export type Edit = { account: string; revision: bigint; value: Value };
type BinaryCall = { args: { request: Uint8Array }; result: Uint8Array };
export type PanelMethods = { app_panel: BinaryCall; card_access: BinaryCall };
export type AppInfo = {name:string; blockChecks:boolean};
// Declared by the installed bundle. The account is added only on click.
export type QuickAction=[app:string,name:string,icon:string,label:string,tooltip:string,path:string];
export interface LocalSettings {
    actions?(owner:string,update:(items:QuickAction[])=>void,fail:(e:unknown)=>void):Stop;
    info(owner:string,app:string):Promise<AppInfo>;
    inventory(owner:string,update:(apps:string[])=>void,fail:(e:unknown)=>void):Stop;
    providers(owner: string): Promise<string[]>;
    access(owner: string, app: string): Promise<boolean>;
    allow(owner: string, app: string, allow: boolean, blockChecks?: boolean): Promise<boolean>;
    schema(owner: string, app: string): Promise<Schema>;
    save(owner: string, app: string, edit: Edit): Promise<void>;
    watch(owner: string, app: string, account: string, update: (state: Snapshot) => void, fail: (error: unknown) => void): Stop;
}

const wire = new PsszSchema({
    u8: { Int: { bits: 8, isSigned: false } },
    u32: { Int: { bits: 32, isSigned: false } },
    u64: { Int: { bits: 64, isSigned: false } },
    i32: { Int: { bits: 32, isSigned: true } },
    bool: { Custom: { id: "bool", type: { Int: { bits: 1, isSigned: false } } } },
    str: { Custom: { id: "utf8", type: { List: "u8" } } },
    strings: { List: "str" },
    Field: { Object: {
        id: "u32", kind: "u8", label: "str", help: "str", min: "i32", max: "i32", step: "u32", choices: "strings",
    } },
    Schema: { Object: { version: "u32", fields: { List: "Field" } } },
    Value: { Object: { id: "u32", inherited: "bool", number: "i32", text: "str" } },
    Snapshot: { Object: { revision: "u64", values: { List: "Value" } } },
    Edit: { Object: { account: "str", revision: "u64", value: "Value" } },
});
const actions=wire.type({List:{Tuple:["str","str","str","str","str","str"]}});
const providers = wire.type("strings");
const metadata = wire.type({ Tuple: ["str", "bool"] });
const appName = wire.type("str");
const granted = wire.type("bool");
const grantRequest = wire.type({ Tuple: ["str", "bool"] });
const scopedGrant = wire.type({ Tuple: ["str", "bool", "bool"] });
const schema = wire.type("Schema");
const snapshot = wire.type("Snapshot");
const editPair = wire.type({ Tuple: ["str", "Edit"] });
const selectPair = wire.type({ Tuple: ["str", "str"] });
const utf8 = new TextEncoder();
const prefix = (head: Uint8Array, payload: Uint8Array) => {
    const bytes = new Uint8Array(head.length + payload.length);
    bytes.set(head);
    bytes.set(payload, head.length);
    return bytes;
};

export function localSettings(plugin: ClientPlugin<Methods & PanelMethods, Record<string, never>>): LocalSettings {
    const call = (owner: string, request: Uint8Array) => plugin.callAs(owner, "app_panel", { request });
    return {
        async info(owner,app) {
            const [name,blockChecks] = metadata.decode(await call(owner,prefix(Uint8Array.of(4),utf8.encode(app))));
            return {name,blockChecks};
        },
        actions(owner,update,fail){
            if(!owner || owner!==plugin.state().user) throw Error("The signed-in account changed.");
            let active=true;
            const stop=plugin.live(utf8.encode("CX01"),({answer})=>{
                if(!active || owner!==plugin.state().user) return;
                try {update(actions.decode(answer));} catch(e) {fail(e);}
            },error=>{if(active) fail(error);});
            return ()=>{active=false;stop();};
        },
        inventory(owner,update,fail) {
            if (!owner || owner !== plugin.state().user) throw Error("The signed-in account changed.");
            let active = true;
            const stop = plugin.live(utf8.encode("CI01"), ({answer}) => {
                if (!active || owner !== plugin.state().user) return;
                try {update(providers.decode(answer));} catch (e) {fail(e);}
            }, error => { if (active) fail(error || "Apps unavailable."); });
            return () => {active = false; stop();};
        },
        providers: async (owner) => providers.decode(await call(owner, Uint8Array.of(0))),
        access: async (owner, app) => granted.decode(await call(owner, prefix(Uint8Array.of(3), appName.encode(app)))),
        allow: async (owner, app, allow, blockChecks) => {
            const request = allow && blockChecks ? scopedGrant.encode([app,true,true]) : grantRequest.encode([app, allow]);
            return granted.decode(await plugin.callAs(owner, "card_access", { request }));
        },
        schema: async (owner, app) => schema.decode(await call(owner, prefix(Uint8Array.of(1), utf8.encode(app)))),
        save: async (owner, app, edit) => {
            // Wait for acceptance. Only the live subscription updates the displayed state.
            snapshot.decode(await call(owner, prefix(Uint8Array.of(2), editPair.encode([app, edit]))));
        },
        watch(owner, app, account, update, fail) {
            if (!owner || owner !== plugin.state().user) throw Error("The signed-in account changed.");
            const query = prefix(utf8.encode("CA01"), selectPair.encode([app, account]));
            let active = true;
            const stop = plugin.live(query, ({ answer }) => {
                if (!active || plugin.state().user !== owner) return;
                try {
                    update(snapshot.decode(answer));
                } catch (error) {
                    fail(error);
                }
            }, (error) => {
                if (active) fail(error || "The app stopped sending updates.");
            });
            return () => { active = false; stop(); };
        },
    };
}
