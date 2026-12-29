import {
    AVAILABLE, MINE, SEARCH, REFRESH, PARSE, EXPORT, SAVE, CLEAR, blankCard,
    type CardAction, type Cards, type DeviceCard, type Details,
} from "../lib/private-card";

export const exampleCard = {
    ...blankCard(), name: "Test Person", phone: "555-0101", email: "person@example.test",
    street: "Test street", city: "Test City", os_id: "opaque-local-reference",
};
export const vcard = "BEGIN:VCARD\r\nVERSION:3.0\r\nFN:Test Person\r\nEND:VCARD\r\n";

export function cardFixture(initial?: DeviceCard) {
    const calls: CardAction[] = [];
    const sessions: string[] = [];
    let send: ((value: Details) => void) | undefined;
    let current = initial;
    let rev = 4294967300n;
    const reply = (extra: Partial<Details> = {}): Details => ({
        cards: current ? [current] : [], revision: rev, available:true, more:false, text:"", ...extra,
    });
    const push = (card?: DeviceCard) => { current = card; rev++; send?.(reply()); };
    const api: Cards = {
        blocked() { throw Error("Unexpected list access"); },
        watchBlock() { throw Error("Unexpected block access"); },
        watch(owner, account, next) {
            sessions.push([owner,account].join("/"));
            send = next;
            next(reply());
            return () => { send = undefined; sessions.push("closed"); };
        },
        async request(_, action) {
            calls.push(action);
            switch (action.op) {
                case AVAILABLE: return reply({cards:[]});
                case MINE: return reply({cards:[exampleCard]});
                case SEARCH: return reply({cards:[exampleCard, {...exampleCard, name:"Another Person"}]});
                case REFRESH: return reply({cards:[{...exampleCard, city:"New City"}]});
                case PARSE: return reply({cards:[{...blankCard(), name:exampleCard.name}]});
                case EXPORT: return reply({text:vcard});
                case SAVE: push(action.card); break;
                case CLEAR: push(); break;
            }
            return reply();
        },
    };
    return { calls, sessions, api, push };
}
