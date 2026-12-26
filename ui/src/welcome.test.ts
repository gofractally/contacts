import markup from "../../site/welcome.html?raw";
import * as entry from "./welcome";
//
// THE WELCOME PAGE (welcome.html, src/welcome.ts) over the plugin mocked at the pages' contract: whether the
// inviter is a contact already is what its one watch says, now and when that changes; adding is one call.
import { suite } from "../../tests/spec";
const { beforeEach, expect, it } = suite("Welcome");

import { FakePlugin } from "./test/fake-plugin";

import { made } from "../../tests/host";
// (Who invited the account is the invite's own record, read and tested apart: invited.ts.)

const body = /<body[^>]*>([\s\S]*?)<\/body>/.exec(markup)![1];
const settle = async () => {
    for (let i = 0; i < 10; i++) await new Promise((done) => setTimeout(done, 0));
};
const at = <T extends HTMLElement = HTMLElement>(id: string) => document.getElementById(id) as T;
const open = async (plugin: FakePlugin) => {
    made.plugin = plugin;
    made.opened.length = 0;
    document.body.innerHTML = body;
    window.history.replaceState(null, "", "/welcome.html?inviter=bob&invite=7");
    (entry as unknown as { mount(): void }).mount();
    await settle();
};

beforeEach(() => {
    document.body.innerHTML = "";
});

it("offers the inviter as a contact, and adding them is one call that ends the step", async () => {
    const plugin = new FakePlugin("alice");
    plugin.accounts.add("bob");
    await open(plugin);
    expect(plugin.opened).toEqual(["contact bob"]);
    expect([at("title").textContent, at("add").hidden, at("skip").textContent]).toEqual(["Add @bob as a contact?", false, "Not now"]);
    at("add").click();
    await settle();
    expect(plugin.calls).toEqual([{ method: "add", args: { account: "bob", nickname: "", note: "" } }]);
    expect(made.opened).toEqual(["contacts/"]);
    // (What the page says of them meanwhile is what the watch said: they are a contact now.)
    expect(at("title").textContent).toBe("@bob is one of your contacts");
});

it("says they are a contact where the watch says so, at the start or by itself later", async () => {
    const plugin = new FakePlugin("alice").has("bob", "", "", { avatar: "/avatar/bob?v=7" });
    await open(plugin);
    expect([at("title").textContent, at("add").hidden, at("skip").textContent]).toEqual(["@bob is one of your contacts", true, "Continue"]);
    const later = new FakePlugin("alice");
    await open(later);
    expect(at("add").hidden).toBe(false);
    later.has("bob");
    later.push();
    await settle();
    expect([at("title").textContent, at("add").hidden]).toEqual(["@bob is one of your contacts", true]);
    expect(later.calls).toEqual([]);
});

it("keeps the question with the plugin's sentence when adding was not done", async () => {
    const plugin = new FakePlugin("alice");
    await open(plugin);
    at("add").click();
    await settle();
    expect(at("status").textContent).toBe("There is no account named bob on this network.");
    expect([at<HTMLButtonElement>("add").disabled, made.opened]).toEqual([false, []]);
});
