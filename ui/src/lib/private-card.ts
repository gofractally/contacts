// Binary counterpart of contacts_client_api::cards. This module never reads
// browser storage or a network service. Only Contacts sees the local OS link.
// @ts-ignore The PSIO browser runtime is bundled as JavaScript.
import { PsszSchema } from "../../psio/pssz.js";
import type { ClientPlugin } from "@psibase/common-lib";
import type { Methods, Stop } from "./plugin";
import type { PanelMethods } from "./settings";

export const AVAILABLE = 0, MINE = 1, SEARCH = 2, REFRESH = 3, PARSE = 4,
    EXPORT = 5, SAVE = 6, CLEAR = 7, APPROVE = 9, BLOCK = 11, UNBLOCK = 12;
export const MAX_VCARD = 512 * 1024;
export const blankCard = () => ({
    name: "", phone: "", email: "", street: "", city: "",
    region: "", postal: "", country: "", os_id: "",
});
export type DeviceCard = ReturnType<typeof blankCard>;
export type DetailKey = Exclude<keyof DeviceCard, "os_id">;
export type Part = "name" | "phone" | "email" | "address";
export type Details = { revision: bigint; cards: DeviceCard[]; available: boolean; more: boolean; text: string };
export type CardAction = { op: number; account?: string; revision?: bigint; text?: string; card?: DeviceCard };
export type CardMethods = {
    private_cards: {args: {request: Uint8Array}; result: Uint8Array};
};
type Fail = (error: unknown) => void;
export type PhotoRecord = [bigint, Uint8Array];
export interface Cards {
    watchPhoto?(owner:string,account:string,update:(item:PhotoRecord)=>void,fail:Fail):Stop;
    photo?(owner:string,account:string,revision:bigint,op:0|1|2|3|4,image?:Uint8Array):Promise<PhotoRecord>;
    blocked(owner: string, update: (accounts: string[]) => void, fail: Fail): Stop;
    watchBlock(owner: string, account: string, update: (item: Details) => void, fail: Fail): Stop;
    request(owner: string, action: CardAction): Promise<Details>;
    watch(owner: string, account: string, update: (item: Details) => void, fail: (error: unknown) => void): Stop;
}

const schema = new PsszSchema({
    byte: { Int: { bits: 8, isSigned: false } },
    // The PSSZ byte-list adapter keeps the photo as Uint8Array on both sides.
    bytes: { Custom: { id: "hex", type: { List: "byte" } } },
    u64: { Int: { bits: 64, isSigned: false } },
    bool: { Custom: { id: "bool", type: { Int: { bits: 1, isSigned: false } } } },
    str: { Custom: { id: "utf8", type: { List: "byte" } } },
    DeviceCard: { Object: {
        name: "str", phone: "str", email: "str", street: "str", city: "str",
        region: "str", postal: "str", country: "str", os_id: "str",
    } },
    PrivateRequest: { Object: {
        op: "byte", account: "str", revision: "u64", text: "str", card: "DeviceCard",
    } },
    PrivateReply: { Object: {
        revision: "u64", available: "bool", more: "bool", cards: { List: "DeviceCard" }, text: "str",
    } },
});
const requestType = schema.type("PrivateRequest");
const replyType = schema.type("PrivateReply");
const photoRequest = schema.type({ Tuple:["str","u64","byte","bytes"] });
const photoResult = schema.type({ Tuple:["u64","bytes"] });
const blockedType = schema.type({ List: "str" });

export function privateCards(plugin: ClientPlugin<Methods & PanelMethods & CardMethods, Record<string, never>>): Cards {
    const check = (owner: string) => {
        if (!owner || plugin.state().user !== owner) throw Error("The signed-in account changed.");
    };
    const subscribe = <T>(owner: string, query: string, type: {decode: (bytes: Uint8Array) => T}, update: (item:T) => void, fail: Fail) => {
        check(owner);
        let closed = false;
        const stop = plugin.live(new TextEncoder().encode(query), ({answer}) => {
            if (closed || plugin.state().user !== owner) return;
            try {
                update(type.decode(answer));
            } catch (error) {
                fail(error);
            }
        }, (error) => {
            if (!closed && plugin.state().user === owner) fail(error || "Private details are unavailable.");
        });
        return () => { closed = true; stop(); };
    };
    return {
        watchPhoto: (owner,account,update,fail) => subscribe(owner,"CP01"+account,photoResult,update,fail),
        async photo(owner, account, revision, op, image=new Uint8Array()) {
            check(owner);
            const data=photoRequest.encode([account,revision,op,image]);
            const request=new Uint8Array(data.length+4);
            request.set([67,80,48,49]);
            request.set(data,4);
            const answer=await plugin.callAs(owner,"private_cards",{request});
            check(owner);
            return photoResult.decode(answer);
        },
        async request(owner, action) {
            check(owner);
            const request = requestType.encode({ account: "", revision: 0n, text: "", card: blankCard(), ...action });
            const bytes = await plugin.callAs(owner, "private_cards", { request });
            check(owner);
            return replyType.decode(bytes);
        },
        watch: (owner, account, update, fail) => subscribe(owner, "CD01"+account, replyType, update, fail),
        blocked: (owner, update, fail) => subscribe(owner, "CB01", blockedType, update, fail),
        watchBlock: (owner, account, update, fail) => subscribe(owner, "CB01"+account, replyType, update, fail),
    };
}

export const detailNames: Record<Part, string> = {
    name: "Full name", phone: "Phone", email: "Email", address: "Postal address",
};
export function detailValue(card: DeviceCard, key: Part) {
    if (key !== "address") return card[key];
    return [card.street, [card.city, card.region, card.postal].filter(Boolean).join(" "), card.country]
        .filter(Boolean).join("\n");
}
