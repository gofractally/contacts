// Contacts' approval page: a view of the contacts app's client plugin. See
// approve.html. It WATCHES one request by the id in the address (and, for a
// suggestion, whether that account is a contact already; for a pick, the
// list), says what is
// asked (lib/suggestion.ts: the words, tested apart), and tells the plugin
// what the user decided: `answer_suggestion` for an app's suggestion of a
// contact, `answer_request` for an app that wants to look up names,
// `choose` for an app that wants one contact. After the decision it does
// nothing: in the dock the dock takes this page away and the asking app's
// call goes on; on this app's own host the host sends the person back to
// the app that asked.
import type { ClientPluginState } from "@psibase/common-lib";

import { livePlugin } from "./lib/live";
import { type Asking, type Contact, ROWS, type Stop, watchRows } from "./lib/plugin";
import { type Words, detailsOf, suggestionOf, wordsFor } from "./lib/suggestion";
import { APPROVE, detailNames, detailValue, type Details } from "./lib/private-card";
import { why } from "./lib/words";

import { drawFace } from "./lib/face";

const plugin = livePlugin();
const $ = <T extends HTMLElement>(id: string) => document.getElementById(id) as T;

const asked = new URLSearchParams(window.location.search);
const id = asked.get("request") ?? "";
const forUser = asked.get("user");

const add = $<HTMLButtonElement>("add");
const skip = $<HTMLButtonElement>("skip");
const nickname = $<HTMLInputElement>("called");
const choices = $<HTMLUListElement>("choices");
const moreChoices = $<HTMLButtonElement>("more-choices");
const status = $("status");
const say = (text: string, bad = false) => {
    status.className = bad ? "fine bad" : "fine";
    status.textContent = text;
};

let asking: Asking | null = null;
let words: Words = wordsFor(null, null, forUser, false);
/** The request as its watch said it last (while the person's answer is on its way, that is not drawn). */
let latest: Asking | null = null;
/** The person decided: nothing a watch says is drawn any more. */
let over = false;
/** The person's answer is on its way. */
let held = false;

let stopDetails: Stop | undefined;
let reviewed: bigint | undefined;
let displayed: Details | undefined;
const closePreview = () => {
    stopDetails?.();
    stopDetails = undefined;
    displayed = undefined;
    reviewed = undefined;
    $("preview").replaceChildren();
    $("purpose").textContent = "";
    $("disclosure").hidden = true;
};
const review = (owner: string | null | undefined) => {
    const request = detailsOf(asking);
    if (words.answer !== "details" || !owner || !request) {
        closePreview();
        return;
    }
    $("disclosure").hidden = false;
    $("purpose").textContent = request.purpose;
    const preview = $("preview");
    const render = () => {
        if (held || over || words.answer !== "details") return;
        const person = displayed?.cards[0];
        let ready = !!person;
        preview.replaceChildren(...request.parts.map(key => {
            const line = document.createElement("div");
            const label = document.createElement("dt");
            label.textContent = detailNames[key];
            const value = document.createElement("dd");
            value.dir = "auto";
            const text = person ? detailValue(person,key) : "";
            value.textContent = text || (displayed ? "Missing" : "Waiting…");
            if (!text.trim() || (key === "address" && !person?.street.trim())) {
                ready = false;
                value.className = "missing";
                if (key === "address" && text) value.textContent += "\nStreet address missing";
            }
            line.append(label, value);
            return line;
        }));
        reviewed = ready ? displayed?.revision : undefined;
        add.disabled = reviewed === undefined;
        say(displayed && !ready ? "Add the missing details in Contacts under My card before sharing." : "");
    };
    const fail = (error: unknown) => {
        if (over) return;
        displayed = undefined;
        reviewed = undefined;
        preview.replaceChildren();
        add.disabled = true;
        say(why(error), true);
    };
    render();
    if (!plugin.cards) return fail("Private details are unavailable");
    if (stopDetails) return;
    try {
        stopDetails = plugin.cards.watch(owner, owner, details => {
            if (over) return;
            displayed = details;
            render();
        }, fail);
    } catch (cause) { fail(cause); }
};

const draw = (user: string | null | undefined, known: boolean) => {
    words = wordsFor(asking, user, forUser, known);
    $("title").textContent = words.title;
    $("about").textContent = words.about;
    $("more").textContent = words.more;
    $("naming").hidden = !words.naming;
    add.hidden = !words.add;
    add.textContent = words.add;
    skip.hidden = !words.skip;
    skip.textContent = words.skip;
    review(user);
    choices.hidden = words.answer !== "pick";
    const suggestion = words.add ? suggestionOf(asking) : undefined;
    const face = $("face");
    face.hidden = !suggestion;
    if (suggestion) drawFace(plugin, face, suggestion.account, 96, knownPhoto);
    else face.replaceChildren();
    return suggestion;
};

/** Every button of the page, on or off together: one answer is given at a time. */
const hold = (off: boolean) => {
    held = off;
    add.disabled = skip.disabled = moreChoices.disabled = off;
    for (const button of choices.querySelectorAll("button")) button.disabled = off;
};

/** Decided. Where nobody takes this page away or sends the person back, it says what was done. */
const decided = (text: string) => {
    over = true;
    closePreview();
    asking = null;
    $("naming").hidden = add.hidden = skip.hidden = choices.hidden = moreChoices.hidden = true;
    $("more").textContent = "";
    $("about").textContent = text;
};

/** One press. `call`: the plugin's answer; a problem it says (a nickname that is taken) leaves the question open. */
const answer = (call: () => Promise<{ problem: string; text: string } | null>, done: string) => {
    hold(true);
    say("");
    call().then(
        (outcome) => {
            if (!outcome?.problem) return decided(done);
            hold(false);
            show();
            say(outcome.text, true);
        },
        (e) => {
            if (over) return;
            hold(false);
            show();
            say(why(e), true);
        },
    );
};

// ---- `pick`: the user's contacts, each a button ----

const row = (contact: Contact) => {
    const button = document.createElement("button");
    button.type = "button";
    button.className = "choice";
    button.dataset.account = contact.account;
    button.disabled = held;
    const face = document.createElement("span");
    face.className = "face";
    face.setAttribute("aria-hidden","true");
    drawFace(plugin, face,contact.account,36,contact.avatar);
    const lines = document.createElement("span");
    button.append(face,lines);
    const name = contact.nickname || contact.display_name;
    if (name) lines.append(Object.assign(document.createElement("b"), { textContent: name }));
    lines.append(Object.assign(document.createElement("span"), { className: "acct", textContent: `@${contact.account}` }));
    button.addEventListener("click", () => answer(() => plugin.call("choose", { id, account: contact.account }), `The ${asking?.app ?? ""} app is given @${contact.account}.`));
    const item = document.createElement("li");
    item.append(button);
    return item;
};
/** How many contacts are offered, and the watch of them: another when more are asked for. */
let offered = ROWS;
let stopChoices: Stop | undefined;
const watchChoices = () => {
    stopChoices?.();
    stopChoices = watchRows(plugin, offered, null, (item) => {
        if (over) return;
        if (item.data === undefined) return say(item.error ?? "", true);
        choices.replaceChildren(...item.data.contacts.map(row));
        moreChoices.hidden = item.data.contacts.length >= item.data.total;
        if (!item.data.total) say("You have no contacts yet.");
    });
};
moreChoices.addEventListener("click", () => {
    offered += ROWS;
    watchChoices();
});

/** Whether the account suggested is a contact already, as its watch said; undefined: not said yet. */
let known: boolean | undefined;
let knownPhoto = "";
let stopKnown: Stop | undefined;
let offeredName = false;

/** Draws the request as it was said last. */
const show = () => {
    // (While the person's answer is on its way nothing is drawn over the question: `decided` says what became of it,
    // or the question is drawn again as it is then.)
    if (over || held) return;
    asking = latest;
    const suggestion = suggestionOf(asking);
    if (suggestion && !stopKnown) {
        // (Said before the question is drawn: "Add" is not offered for somebody who is a contact.)
        stopKnown = plugin.watchContact(suggestion.account, (item) => {
            if (item.data === undefined) {
                known ??= false;
                show();
                return say(item.error ?? "", true);
            }
            known = !!item.data;
            knownPhoto = item.data?.avatar || "";
            show();
        });
    }
    if (suggestion && known === undefined) return;
    if (draw(user, !!known) && !known && !offeredName) {
        offeredName = true;
        nickname.value = suggestion?.nickname ?? "";
    }
    if (words.answer === "pick" && !stopChoices) watchChoices();
};

let user: string | null | undefined;
const begin = (state: ClientPluginState) => {
    user = state.user;
    if (!state.user || !id || (forUser && forUser !== state.user)) return void draw(state.user, false);
    plugin.watchRequest(id, (item) => {
        if (over) return;
        if (item.data === undefined) {
            draw(user, false);
            return say(item.error ?? "", true);
        }
        latest = item.data;
        show();
    });
};

add.addEventListener("click", () => {
    if (words.answer === "details" && plugin.cards && user && reviewed !== undefined && !held && !over) {
        const revision = reviewed;
        const owner = user;
        answer(async () => {
            await plugin.cards!.request(owner, {op: APPROVE, text: id, revision});
            return null;
        }, "The selected details were shared once.");
    } else if (words.answer === "add") answer(() => plugin.call("answer_suggestion", { id, add: true, nickname: nickname.value }), "They are one of your contacts.");
    else if (words.answer === "field") answer(() => plugin.call("answer_request", { id, allow: true }), "Only the selected contact field was shared.");
    else if (words.answer === "trust") answer(() => plugin.call("answer_request", { id, allow: true }), `${asking?.app} may check contact membership.`);
    else if (words.answer === "resolve") answer(() => plugin.call("answer_request", { id, allow: true }), `The ${asking?.app ?? ""} app may look up names in your contacts.`);
});
skip.addEventListener("click", () => {
    if (words.answer === "add") answer(() => plugin.call("answer_suggestion", { id, add: false, nickname: "" }), "Nothing was added.");
    else if (words.answer === "resolve" || words.answer === "trust" || words.answer === "field" || words.answer === "details") answer(() => plugin.call("answer_request", { id, allow: false }), "Not allowed. Nothing was kept.");
    else if (words.answer === "pick") answer(() => plugin.call("choose", { id, account: "" }), "Nobody was chosen.");
});
nickname.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !add.disabled && words.answer === "add") answer(() => plugin.call("answer_suggestion", { id, add: true, nickname: nickname.value }), "They are one of your contacts.");
});

let started = false;
plugin.onSession(() => {
    if (started && !over) decided("The session changed. Open the request again.");
});
plugin.onState((state) => {
    if (started || state.status === "starting") return;
    started = true;
    begin(state);
});
