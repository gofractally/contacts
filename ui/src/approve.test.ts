import markup from "../../site/approve.html?raw";
import * as entry from "./approve";
//
// THE APPROVAL PAGE (approve.html, src/approve.ts) over the plugin mocked at the pages' contract: what it draws is
// what its watches are answered (the request by its id; for a suggestion, whether that account is a contact; for a
// pick, the list), and what a press becomes as a call of the plugin. It reads nothing.
import { suite } from "../../tests/spec";
const { beforeEach, describe, expect, it } = suite("Approve");

import type { Asking } from "./lib/plugin";
import { FakePlugin } from "./test/fake-plugin";
import { exampleCard, cardFixture } from "./test/private";
import { APPROVE } from "./lib/private-card";

import { made } from "../../tests/host";

const body = /<body[^>]*>([\s\S]*?)<\/body>/.exec(markup)![1];
const settle = async () => {
    for (let i = 0; i < 10; i++) await new Promise((done) => setTimeout(done, 0));
};
const at = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const asking = (what: string, text = ""): Asking => ({ id: "r1", app: "shop", origin: "shop", what, text, asked_at: 1_796_385_600 });
const choices = () => Array.from(at("choices").querySelectorAll("button"), (button) => button.dataset.account);

/** The page, opened for the request `r1` of `plugin`. */
const open = async (plugin: FakePlugin, search = "?request=r1") => {
    made.plugin = plugin;
    document.body.innerHTML = body;
    window.history.replaceState(null, "", `/approve.html${search}`);
    (entry as unknown as { mount(): void }).mount();
    await settle();
};
const alice = () => new FakePlugin("alice").has("carol", "Aunt Carol").has("bob", "Buddy");

beforeEach(() => {
    document.body.innerHTML = "";
});

describe("a suggestion of a contact", () => {
    it("is asked once it is known whether the account is a contact, and adding is one call", async () => {
        const plugin = alice();
        plugin.accounts.add("erin");
        plugin.waiting = [asking("add", "erin\nRin\n/")];
        await open(plugin);
        expect(plugin.opened).toEqual(["request r1", "contact erin"]);
        expect(at("title").textContent).toBe("Add @erin as a contact?");
        expect(at<HTMLInputElement>("called").value).toBe("Rin");
        at("add").click();
        await settle();
        expect(plugin.calls).toEqual([{ method: "answer_suggestion", args: { id: "r1", add: true, nickname: "Rin" } }]);
        // Decided: what the watches say from here on (the request is gone) is not drawn over it.
        expect(at("about").textContent).toBe("They are one of your contacts.");
        expect(at("title").textContent).toBe("Add @erin as a contact?");
        expect(at("add").hidden).toBe(true);
    });

    it("says they are a contact already, also when they become one elsewhere while the page is open", async () => {
        const plugin = alice();
        plugin.waiting = [asking("add", "erin\nRin\n/")];
        await open(plugin);
        expect(at("add").textContent).toBe("Add contact");
        plugin.has("erin");
        plugin.push();
        await settle();
        expect(at("title").textContent).toBe("@erin is one of your contacts");
        expect(at("add").textContent).toBe("OK");
        expect(plugin.calls).toEqual([]);
    });

    it("keeps the question open with the plugin's sentence when it was not done", async () => {
        const plugin = alice();
        plugin.accounts.add("erin");
        plugin.waiting = [asking("add", "erin\nBuddy\n/")];
        await open(plugin);
        at("add").click();
        await settle();
        expect(at("status").textContent).toBe("You already call bob “Buddy”. A nickname is one contact's.");
        expect([at("title").textContent, at("add").hidden, at<HTMLButtonElement>("add").disabled]).toEqual(["Add @erin as a contact?", false, false]);
    });
});

describe("a request that is not waiting", () => {
    it("is said so: nothing waits under that id, or it was answered elsewhere while the page was open", async () => {
        const plugin = alice();
        plugin.waiting = [asking("resolve", "buddy")];
        await open(plugin);
        expect(at("title").textContent).toBe("Let the shop app look up names in your contacts?");
        plugin.waiting = [];
        plugin.push();
        await settle();
        expect(at("title").textContent).toBe("Nothing waits here");
        expect([at("add").hidden, at("skip").hidden]).toEqual([true, true]);
        expect(plugin.calls).toEqual([]);
    });

    it("an answer that could not be read is said in its words", async () => {
        const plugin = alice();
        plugin.waiting = [asking("resolve", "buddy")];
        await open(plugin);
        plugin.fail("request r1", "Contacts was updated. Reload this page.");
        expect(at("status").textContent).toBe("Contacts was updated. Reload this page.");
    });
});

describe("an app that wants to look up names", () => {
    it("is allowed or not with one call", async () => {
        const plugin = alice();
        plugin.waiting = [asking("resolve", "buddy")];
        await open(plugin);
        expect(plugin.opened).toEqual(["request r1"]);
        at("skip").click();
        await settle();
        expect(plugin.calls).toEqual([{ method: "answer_request", args: { id: "r1", allow: false } }]);
        expect(at("about").textContent).toBe("Not allowed. Nothing was kept.");
    });
});

describe("a one-time disclosure of My card", () => {
    it("previews only the requested values and app purpose, binds approval to the reviewed revision and releases its watch", async () => {
        const details = cardFixture(exampleCard);
        const plugin = Object.assign(alice(), {cards:details.api});
        plugin.waiting = [asking("details", "name,email\nSend a receipt")];
        await open(plugin);
        expect(details.sessions).toEqual(["alice/alice"]);
        expect(at("purpose").textContent).toBe("Send a receipt");
        expect(at("title").textContent).toContain("shop");
        for (const part of [exampleCard.name, exampleCard.email]) expect(at("preview").textContent).toContain(part);
        for (const part of [exampleCard.phone,exampleCard.street,exampleCard.os_id]) expect(document.body.textContent).not.toContain(part);
        expect(details.calls).toEqual([]);
        details.push({...exampleCard,email:"changed@example.test"});
        await settle();
        expect(at("preview").textContent).toContain("changed@example.test");
        at("add").click();
        await settle();
        expect(details.calls).toEqual([{op:APPROVE,text:"r1",revision:4294967301n}]);
        expect(at("preview").textContent).toBe("");
        expect(details.sessions).toEqual(["alice/alice","closed"]);
    });
    it("disables sharing when a requested address has no street and keeps refusal available", async () => {
        const details = cardFixture({...exampleCard, street:""});
        const plugin = Object.assign(alice(), {cards:details.api});
        plugin.waiting = [asking("details", "address\nShip an order")];
        await open(plugin);
        expect(at<HTMLButtonElement>("add").disabled).toBe(true);
        expect(at("preview").textContent).toContain(exampleCard.city);
        expect(at("preview").textContent).not.toContain(exampleCard.email);
        at("skip").click();
        await settle();
        expect(plugin.calls).toEqual([{method:"answer_request",args:{id:"r1",allow:false}}]);
        expect(details.calls).toEqual([]);
    });
});

describe("a membership request", () => {
    it("names the actual requesting app and grants that app individual membership checks", async () => {
        const plugin = alice();
        plugin.waiting = [{ ...asking("trust"), app: "garden", origin: "garden" }];
        await open(plugin);
        expect(at("title").textContent).toContain("garden");
        expect(at("about").textContent).toContain("only yes or no");
        at("add").click();
        await settle();
        expect(plugin.calls).toEqual([{method:"answer_request", args:{id:"r1", allow:true}}]);
        expect(at("about").textContent).toContain("garden");
    });
});

describe("a request for a specific contact field", () => {
    it("names the app, contact and field without reading the private value", async () => {
        const plugin = alice();
        plugin.waiting = [asking("field", "bob\nnote")];
        await open(plugin);
        expect(plugin.opened).toEqual(["request r1"]);
        expect(at("title").textContent).toBe("Let shop read the private note for @bob?");
        expect(at("add").textContent).toBe("Allow this field only");
        at("add").click();
        await settle();
        expect(plugin.calls).toEqual([{ method: "answer_request", args: { id: "r1", allow: true } }]);
    });
});

describe("an app that wants one contact", () => {
    it("is offered the list as it is watched: who is added elsewhere is there by themselves, and more when asked for", async () => {
        const plugin = new FakePlugin("alice");
        for (let i = 0; i < 25; i++) plugin.has(`friend${String(i).padStart(2, "0")}`);
        plugin.waiting = [asking("pick")];
        await open(plugin);
        expect(plugin.opened).toEqual(["request r1", "list 0 20 null"]);
        expect(choices()).toHaveLength(20);
        expect(at("more-choices").hidden).toBe(false);
        plugin.has("aaron");
        plugin.push();
        await settle();
        expect(choices()[0]).toBe("aaron");
        at("more-choices").click();
        await settle();
        expect([plugin.open(), choices().length, at("more-choices").hidden]).toEqual([["request r1", "list 0 40 null"], 26, true]);
        at("choices").querySelector<HTMLButtonElement>('[data-account="friend03"]')!.click();
        await settle();
        expect(plugin.calls).toEqual([{ method: "choose", args: { id: "r1", account: "friend03" } }]);
        expect(at("about").textContent).toBe("The shop app is given @friend03.");
    });
});

describe("whose question it is", () => {
    it("nobody signed in, or another account than the request is for: nothing is watched and nothing asked", async () => {
        const nobody = new FakePlugin("");
        nobody.waiting = [asking("resolve")];
        await open(nobody);
        expect([at("about").textContent, nobody.open(), nobody.calls]).toEqual(["Sign in first.", [], []]);
        const other = alice();
        other.waiting = [asking("resolve")];
        await open(other, "?request=r1&user=bob");
        expect([at("about").textContent, other.opened, other.calls]).toEqual(["This question is for @bob. You are signed in as @alice.", [], []]);
    });
});
