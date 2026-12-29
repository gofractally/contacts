import source0 from "./lib/plugin.ts?raw";
import source1 from "./lib/live.ts?raw";
import source2 from "./hooks/use-contacts.ts?raw";
import source3 from "./app.tsx?raw";
import source4 from "./approve.ts?raw";
import source5 from "./welcome.ts?raw";
import source6 from "./main.tsx?raw";
const sources:Record<string,string> = {"lib/plugin.ts": source0, "lib/live.ts": source1, "hooks/use-contacts.ts": source2, "app.tsx": source3, "approve.ts": source4, "welcome.ts": source5, "main.tsx": source6};
//
// The page itself over the plugin mocked at the page's contract: what the
// list draws from what its watch is answered (now, and whenever the plugin
// says more by itself), what a press becomes as a call of the client plugin,
// the plugin's own sentences under the forms, and that what was done shows
// only when the watch says so.
import { act, click as dispatchClick } from "../../tests/act";
import { type Root, createRoot } from "react-dom/client";
import { suite } from "../../tests/spec";
const { afterEach, beforeEach, describe, expect, it } = suite("Contacts in Home");

import { signIn, saveAs } from "../../tests/host";
import { FakePlugin } from "./test/fake-plugin";
import { devicePicker } from "./lib/device";
import { exampleCard, vcard, cardFixture } from "./test/private";
import { AVAILABLE, PARSE, SAVE, EXPORT, CLEAR, MINE, BLOCK, UNBLOCK, type Cards, type CardAction, type Details } from "./lib/private-card";
import { TOGGLE, TEXT, STATUS, METRIC, type Edit, type LocalSettings, type Snapshot } from "./lib/settings";

import { App, type Dock } from "./app";
import { Face } from "./components/face";
import { flushSync } from "react-dom";
import { Pictures } from "./hooks/use-picture";
import { picture } from "./lib/pictures";

// The account menu is the host's, not this app's.
// The browser's part of "Save file".

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT = true;

let root: Root;

const settle = async () => {
    for (let i = 0; i < 20; i++) await act(async () => { await new Promise((done) => setTimeout(done, 0)); });
};
const show = async (plugin: FakePlugin, dock?: Dock) => {
    const host = document.createElement("div");
    document.body.append(host);
    root = createRoot(host);
    await act(async () => root.render(<App plugin={plugin} dock={dock} />));
    await settle();
};
/** The plugin answers its open watches again. */
const pushed = async (plugin: FakePlugin) => {
    await act(async () => plugin.push());
    await settle();
};
const text = () => (document.body.textContent ?? "").replace(/\s+/g, " ");
const find = <T extends HTMLElement = HTMLElement>(id: string) => document.querySelector<T>(`[data-testid="${id}"]`);
const rows = () => Array.from(document.querySelectorAll<HTMLElement>('[data-testid="contact-row"]'), (el) => el.dataset.account);
const row = (account: string) => document.querySelector<HTMLElement>(`[data-testid="contact-row"][data-account="${account}"]`);
const press = async (el: Element | null | undefined) => {
    expect(el).toBeTruthy();
    await act(async () => { dispatchClick((el as HTMLElement)); });
    await settle();
};
const button = (label: string, within: ParentNode = document) =>
    Array.from(within.querySelectorAll("button")).find((b) => b.textContent?.trim() === label);
const type = async (input: HTMLInputElement | null, value: string) => {
    expect(input).toBeTruthy();
    await act(async () => {
        const set = Object.getOwnPropertyDescriptor(input instanceof HTMLTextAreaElement ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype, "value")!.set!;
        set.call(input, value);
        input!.dispatchEvent(new Event("input", { bubbles: true }));
    });
    await settle();
};
const field = (id: string) => document.querySelector<HTMLInputElement>(`#${id}`);
/** An entry of the "⋯" menu. */
const menu = async (entry: string) => {
    await act(async () => {
        find("more-menu")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    });
    await settle();
    await press(Array.from(document.querySelectorAll('[role="menuitem"]')).find((item) => item.textContent?.trim() === entry));
};
// Reading File bytes completes on a browser task. A fixed number of React
// turns can finish before WebKit delivers that task in the test iframe.
async function waitForFile(done: () => boolean) {
    const until = performance.now() + 4000;
    while (!done() && performance.now() < until) {
        await act(async () => { await new Promise(resolve => setTimeout(resolve, 20)); });
    }
    expect(done()).toBe(true);
}
const choose = async (file: File) => {
    const input = find<HTMLInputElement>("file-input")!;
    Object.defineProperty(input, "files", { value: [file], configurable: true });
    await act(async () => { input.dispatchEvent(new Event("change", { bubbles: true })); });
    await settle();
};

const alice = () =>
    new FakePlugin("alice")
        .has("carol", "Aunt Carol", "lives in Lyon", { display_name: "Carol Jones", avatar: "/avatar/carol", bio: "Gardener." })
        .has("bob", "Buddy", "owes me lunch")
        .has("dave");

beforeEach(() => {
    document.body.innerHTML = "";
    saveAs.mockClear();
    signIn.mockClear();
});
afterEach(async () => { await act(async () => root?.unmount()); });

describe("account images", () => {
    it("keeps Accounts artwork in image context and rejects untrusted photos", async () => {
        root = createRoot(document.body.appendChild(document.createElement("div")));
        const plugin = new FakePlugin("alice");
        for (const size of [32, 88]) {
            await act(() => root.render(<Pictures.Provider value={plugin}>
                <Face contact={{account:"bob",avatar:"https://pictures.invalid/bob"}} size={size} />
                <Face contact={{account:"carol",avatar:"/avatar/carol"}} size={size} photo="" />
                <Face contact={{account:"bob",avatar:""}} size={size} />
            </Pictures.Provider>));
            expect(find("picture")).toBeNull();
            const faces = Array.from(document.querySelectorAll<HTMLElement>('[data-testid="robot"]'));
            expect(faces).toHaveLength(3);
            expect(faces[0].querySelector<HTMLImageElement>("img.account-art")!.src).toContain("data:image/svg+xml,");
            expect(decodeURIComponent(faces[1].querySelector<HTMLImageElement>("img.account-art")!.src)).toContain('data-test="carol"');
            expect(faces[0].querySelector<HTMLImageElement>("img.account-art")!.src).toBe(faces[2].querySelector<HTMLImageElement>("img.account-art")!.src);
            expect(faces[0].querySelector("svg")).toBeNull();
        }
        expect(plugin.pictureRequests).toEqual([32,88].map(size => ({accounts:["bob","carol"],size})));
    });
    it("binds a hashed photo to its account and keeps its rim and revision", async () => {
        root = createRoot(document.body.appendChild(document.createElement("div")));
        const account = "walkbtmxgk";
        const raw = "/avatar/#jjrvopyredzqa?v=1428";
        // Inspect the rendered attributes in the same turn. The isolated UI
        // test browser rejects network images and then triggers onError.
        const show = (avatar:string) => {
            flushSync(() => root.render(<Face contact={{account,avatar}} size={88} />));
        };
        show(raw);
        expect(find("picture")?.getAttribute("src")).toBe("/avatar/%23jjrvopyredzqa?v=1428");
        for (const other of ["/avatar/#ijrvopyredzqa?v=1428", "/avatar/bob", "/avatar/%23jjrvopyredzqa", raw+"#other"]) {
            show(other);
            expect(find("picture")).toBeNull();
        }
    });
    it("restores the robot if the photo fails while its ring is still loading", async () => {
        root = createRoot(document.body.appendChild(document.createElement("div")));
        const plugin = new FakePlugin("alice");
        const face = (photo?:string) => <Pictures.Provider value={plugin}>
            <Face contact={{account:"bob", avatar:""}} size={88} photo={photo} />
        </Pictures.Provider>;
        await act(() => root.render(face()));
        const art = find("robot")!.querySelector<HTMLImageElement>("img.account-art")!.src;
        expect(art).toContain("data:image/svg+xml,");
        const preview = URL.createObjectURL(new Blob(["preview"]));
        try {
            // The isolated frame rejects blob images. Trigger the failure in
            // this turn, before the delayed ring can repaint the wrong face.
            flushSync(() => root.render(face(preview)));
            const img = find<HTMLImageElement>("picture")!;
            expect(img.src).toBe(preview);
            await act(() => img.dispatchEvent(new Event("error")));
            expect(plugin.ringRequests).toEqual([{accounts:["bob"],size:88}]);
            expect(find("picture")).toBeNull();
            expect(find("robot")!.querySelector<HTMLImageElement>("img.account-art")!.src).toBe(art);
            expect(plugin.pictureRequests).toHaveLength(1);
        } finally { URL.revokeObjectURL(preview); }
    });
});

describe("the list", () => {
    it("splits long picture lists at 64, preserving positions and deduplicating names", async () => {
        const plugin = new FakePlugin("alice");
        const names = Array.from({length: 66}, (_, n) => "account" + n);
        const result = await Promise.all([...names, names[0]].map(name => picture(plugin, name, 32)));
        const rings = await Promise.all([...names, names[0]].map(name => picture(plugin, name, 32, "rings")));
        expect(plugin.pictureRequests.map(r => r.accounts.length)).toEqual([64, 2]);
        expect(plugin.ringRequests).toEqual(plugin.pictureRequests);
        expect(rings[0]).toBe(rings[66]);
        expect(rings[0]!.diameter).toBe("72.34%");
        expect(rings[0]!.src).not.toBe(result[0]!.src);
        expect(result[0]).toBe(result[66]);
        expect(decodeURIComponent(result[64]!.src)).toContain('data-test="account64"');
    });

    it("draws the rows the plugin gives, in its order", async () => {
        const plugin = alice();
        // The sandbox blocks network images, so read the initial URL before
        // the browser reports the failed request and replaces the picture.
        let picture: string | null = null;
        const images = new MutationObserver(() => {
            picture ??= row("carol")?.querySelector('[data-testid="picture"]')?.getAttribute("src") ?? null;
        });
        images.observe(document.body,{childList:true,subtree:true});
        await show(plugin);
        // One watch: the first rows of the list, with the count.
        expect(plugin.opened).toEqual(["list 0 20 null"]);
        expect(plugin.calls).toEqual([]);
        expect(find("not-live")).toBeNull();
        expect(rows()).toEqual(["carol", "bob", "dave"]);
        expect(find("count")!.textContent).toBe("3");
        expect(find("whoami")!.textContent).toBe("alice");
        // The user's nickname; the account and the name its profile gives; the profile's few words; the user's note.
        expect(row("carol")!.textContent).toContain("Aunt Carol@carol");
        expect(row("carol")!.textContent).not.toContain("lives in Lyon");
        // The picture: the path Profiles gave, asked for through this page's own host.
        images.disconnect();
        expect(picture).toBe("/avatar/carol");
        // No profile photo means a locally generated account robot.
        expect(row("dave")!.textContent).toContain("dave");
        expect(row("bob")!.querySelector('[data-testid="robot"]')).not.toBeNull();
        expect(row("bob")!.querySelector('[data-testid="picture"]')).toBeNull();
    });

    function paginationFixture(count:number, digits:number) {
        const plugin = new FakePlugin("alice");
        for (let i = 0; i < count; i++) plugin.has("friend" + String(i).padStart(digits, "0"));
        return plugin;
    }

    it("shows more while there are more", async () => {
        const plugin = paginationFixture(25, 2);
        await show(plugin);
        expect(rows()).toHaveLength(20);
        await press(find("show-more"));
        // What is watched is longer; the watch of the shorter one is let go of.
        expect([plugin.opened, plugin.open()]).toEqual([["list 0 20 null", "list 0 40 null"], ["list 0 40 null"]]);
        expect(rows()).toHaveLength(25);
        expect(find("show-more")).toBeNull();
        expect(plugin.calls).toEqual([]);
    });

    it("watches a long list in as many windows as it takes, and draws it whole", async () => {
        const plugin = paginationFixture(230, 3);
        await show(plugin);
        for (let i = 0; i < 10; i++) await press(find("show-more"));
        expect(plugin.open()).toEqual(["list 0 200 null", "list 200 20 null"]);
        expect(rows()).toHaveLength(220);
        expect(rows().at(-1)).toBe("friend219");
        expect(find("show-more")).not.toBeNull();
    });

    it("finds by nickname as the user types", async () => {
        const plugin = alice();
        await show(plugin);
        await type(find<HTMLInputElement>("find"), "bu");
        expect([plugin.opened.at(-1), plugin.open()]).toEqual(["list 0 20 bu", ["list 0 20 bu"]]);
        expect(rows()).toEqual(["bob"]);
        expect(plugin.calls).toEqual([]);
    });

    it("draws what the plugin says by itself, and asks for nothing", async () => {
        const plugin = alice();
        await show(plugin);
        // (Another view added somebody; an account changed what it says of itself.)
        plugin.has("erin", "Erin");
        plugin.list[0].display_name = "Carol J.";
        await pushed(plugin);
        expect(rows()).toEqual(["carol", "bob", "dave", "erin"]);
        expect(find("count")!.textContent).toBe("4");
        expect(row("carol")!.textContent).toContain("Aunt Carol");
        expect([plugin.opened, plugin.calls]).toEqual([["list 0 20 null"], []]);
    });

    it("says \"Not live\" for as long as changes made elsewhere do not arrive by themselves", async () => {
        const plugin = alice();
        await show(plugin);
        expect(find("not-live")).toBeNull();
        plugin.followed = false;
        await pushed(plugin);
        expect(find("not-live")!.textContent).toBe("Updates paused");
        expect(rows()).toEqual(["carol", "bob", "dave"]);
        plugin.followed = true;
        await pushed(plugin);
        expect(find("not-live")).toBeNull();
    });

    it("keeps what is shown and says why when an answer could not be read", async () => {
        const plugin = alice();
        await show(plugin);
        await act(async () => plugin.fail("list 0 20 null", "Contacts was updated. Reload this page."));
        await settle();
        expect(find("fault")!.textContent).toBe("Contacts was updated. Reload this page.");
        expect(rows()).toEqual(["carol", "bob", "dave"]);
        // The next answer that can be read takes the sentence away.
        plugin.has("erin");
        await pushed(plugin);
        expect(find("fault")).toBeNull();
        expect(rows()).toHaveLength(4);
    });

    it("draws nothing until the watch has said, and nothing of it that the page guessed", async () => {
        const plugin = alice();
        plugin.late = true;
        await show(plugin);
        // (The watch is open and has not answered yet.)
        expect(plugin.open()).toEqual(["list 0 20 null"]);
        expect(find("count")).toBeNull();
        expect(rows()).toEqual([]);
        expect(text()).not.toContain("You have no contacts yet.");
        await pushed(plugin);
        expect(rows()).toEqual(["carol", "bob", "dave"]);
    });

    it("WHAT WAS DONE SHOWS ONLY WHEN THE WATCH SAYS SO: a call's own return draws nothing", async () => {
        const plugin = alice().allows("market");
        plugin.accounts.add("erin");
        plugin.silent = true;
        await show(plugin);
        // Added: the form closes; the list is the watch's, which has not said so.
        await press(find("add"));
        await type(field("contact-who"), "erin");
        await press(button("Add"));
        expect(plugin.made("add")).toHaveLength(1);
        expect(find("add-form")).toBeNull();
        expect([rows(), find("count")!.textContent]).toEqual([["carol", "bob", "dave"], "3"]);
        await pushed(plugin);
        expect([rows(), find("count")!.textContent]).toEqual([["carol", "bob", "dave", "erin"], "4"]);
        // Changed.
        await press(row("bob"));
        await press(find("edit-contact"));
        await type(field("contact-called"), "Bobby");
        await press(button("Done"));
        expect(row("bob")!.textContent).toContain("Buddy");
        await pushed(plugin);
        expect(row("bob")!.textContent).toContain("Bobby");
        // Removed.
        await press(row("dave"));
        await press(find("edit-contact"));
        await press(button("Remove"));
        await press(button("Remove", find("remove-confirm")!));
        expect(plugin.made("remove")).toEqual([{ account: "dave" }]);
        expect(rows()).toContain("dave");
        await pushed(plugin);
        expect(rows()).not.toContain("dave");
        // Names from Profiles.
        await press(button("Show profile names and photos"));
        expect(plugin.made("show_profiles")).toEqual([{ on: true }]);
        expect(find("profiles-line")!.textContent).toContain("Show profile names and photos");
        await pushed(plugin);
        expect(find("profiles-line")!.textContent).toContain("Hide profile names and photos");
        // An app's permission taken back.
        await menu("App permissions");
        await press(button("Revoke"));
        expect(plugin.made("revoke")).toEqual([{ app: "market" }]);
        expect(document.querySelector('[data-testid="app-row"]')).not.toBeNull();
        await pushed(plugin);
        expect(document.querySelector('[data-testid="app-row"]')).toBeNull();
        // Nothing was asked again for any of it.
        expect(plugin.opened).toEqual(["list 0 20 null", "permissions"]);
    });

    it("Contacts data is watched, and pictures are local calculations", () => {
        const source = (key: string) => sources[key];
        // What the person does, and nothing else. (`export_list` is the file the person asked for; `made_by_invite` is the welcome's question to the invite app.)
        const methods = source("lib/plugin.ts").match(/^ {4}(\w+): \{(?: args:|$)/gm)!.map((line) => line.trim().split(":")[0]);
        expect(methods).toEqual(["rings", "pictures", "add", "edit", "remove", "export_list", "import_list", "show_profiles", "made_by_invite", "revoke", "answer_request", "choose", "answer_suggestion"]);
        const plugin = new FakePlugin("alice") as unknown as Record<string, unknown>;
        for (const gone of ["on", "emit"]) expect(gone in plugin, gone).toBe(false);
        for (const watch of ["watchList", "watchContact", "watchPermissions", "watchRequest"]) expect(typeof plugin[watch], watch).toBe("function");
        for (const file of ["lib/plugin.ts", "lib/live.ts", "hooks/use-contacts.ts", "app.tsx", "approve.ts", "welcome.ts", "main.tsx"])
            expect(source(file), file).not.toMatch(/contacts_changed|requests_changed|permission_changed|pending_request|setInterval|setTimeout|\.on\(|call\("(contacts|find|contact|status|permissions|requests)"/);
    });

    it("says where names and pictures come from, and turns them on and off", async () => {
        const plugin = alice();
        await show(plugin);
        expect(find("profiles-line")!.textContent).toContain("Show profile names and photos");
        await press(button("Show profile names and photos"));
        expect(plugin.made("show_profiles")).toEqual([{ on: true }]);
        expect(find("profiles-line")!.textContent).toContain("Hide profile names and photos");
        await press(button("Hide profile names and photos"));
        expect(plugin.made("show_profiles")).toEqual([{ on: true }, { on: false }]);
        plugin.profilesOn = true;
        plugin.profilesRefused = true;
        await pushed(plugin);
        expect(find("profiles-line")!.textContent).toContain("Public cards couldn’t be reached.");
        expect(find("profiles-line")!.querySelector("a")).toBeNull();
    });
});

describe("in the dock", () => {
    it("draws no header or permission prompt and retries public reads within Contacts", async () => {
        const opened: string[] = [];
        const plugin = alice();
        plugin.profilesOn = true;
        plugin.profilesRefused = true;
        await show(plugin, { framed: true, ready: Promise.resolve({}), open: (app, path) => void opened.push(`${app}${path}`) });
        expect(document.querySelector("header")).toBeNull();
        expect(find("whoami")).toBeNull();
        expect(rows()).toEqual(["carol", "bob", "dave"]);
        expect(plugin.made("show_profiles")).toEqual([]);
        await press(find("ask-profiles"));
        expect(opened).toEqual([]);
        expect(plugin.made("show_profiles")).toEqual([{ on: true }]);
        plugin.has("erin");
        await pushed(plugin);
        expect(rows()).toHaveLength(4);
        expect(plugin.made("show_profiles")).toEqual([{ on: true }]);
    });

    it("keeps its header at its own address", async () => {
        await show(alice(), { framed: false, ready: Promise.resolve(null), open: () => {} });
        expect(document.querySelector("header")).not.toBeNull();
    });
});

describe("nobody yet", () => {
    it("shows the empty list when the plugin counts no contacts", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        expect(text()).toContain("No contacts yet");
        expect(text()).toContain("Your contacts stay private");
        expect(find("find")).toBeNull();
        await press(button("Import contacts"));
        expect(find("bring-in-form")).toBeTruthy();
    });

    it("says only to sign in when nobody is signed in", async () => {
        const plugin = new FakePlugin("");
        await show(plugin);
        expect(find("signed-out")!.textContent).toContain("Sign in to see your contacts.");
        expect([plugin.calls, plugin.open()]).toEqual([[], []]);
        await press(find("sign-in"));
        expect(signIn).toHaveBeenCalledTimes(1);
    });
});

describe("add, change, remove", () => {
    it("adds a contact by what was typed", async () => {
        const plugin = alice();
        plugin.accounts.add("erin");
        await show(plugin);
        await press(find("add"));
        await type(field("contact-who"), "erin");
        await type(field("contact-called"), "E");
        await type(field("note"), "from work");
        await press(button("Add"));
        expect(plugin.made("add")).toEqual([{ account: "erin", nickname: "E", note: "from work" }]);
        // Closed, and listed when the watch says so.
        expect(find("add-form")).toBeNull();
        expect(rows()).toEqual(["carol", "bob", "dave", "erin"]);
    });

    // THE FAULT THIS CATCHES: a command, once answered, closing whatever dialog is open (`close()` in `command`):
    // the list's watch is answered before the command's own answer comes, and a contact's form the person opened
    // meanwhile would shut under their hands.
    it("closes the form that sent a command, and not one opened while the command's answer was on its way", async () => {
        const plugin = alice();
        plugin.accounts.add("erin");
        await show(plugin);
        await press(find("add"));
        await type(field("contact-who"), "erin");
        plugin.holdCalls = true;
        await press(button("Add", find("add-form")!));
        // The list's watch has said it; the command's own answer has not come.
        expect(rows()).toContain("erin");
        await act(async () => { find("dialog")!.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true })); });
        await settle();
        expect(find("add-form")).toBeNull();
        await press(row("bob"));
        expect(find("contact-card")).not.toBeNull();
        await act(async () => plugin.release());
        await settle();
        expect(find("contact-card")).not.toBeNull();
        expect(find("account")!.textContent).toBe("bob");
    });

    it("shows the plugin's sentence when it was not done", async () => {
        const plugin = alice();
        await show(plugin);
        await press(find("add"));
        await type(field("contact-who"), "bbo");
        await press(button("Add"));
        expect(plugin.made("add")).toEqual([{ account: "bbo", nickname: "", note: "" }]);
        expect(find("said")!.textContent).toBe("There is no account named bbo on this network.");
        expect(find("add-form")).toBeTruthy();
    });

    it("fills the form of a change from the row as it was said, and saves it", async () => {
        const plugin = alice();
        await show(plugin);
        await press(row("bob"));
        // (Nothing is asked for it: the row is what the list's watch said.)
        expect([plugin.calls, plugin.opened]).toEqual([[], ["list 0 20 null"]]);
        expect(find("contact-card")).toBeTruthy();
        expect(field("contact-called")).toBeNull();
        await press(find("edit-contact"));
        expect(find("account")!.textContent).toBe("bob");
        expect(field("contact-called")!.value).toBe("Buddy");
        expect(field("note")!.value).toBe("owes me lunch");
        expect(text()).toContain("Added on 4 December 2026");
        await type(field("contact-called"), "Aunt Carol");
        await press(button("Done"));
        expect(find("said")!.textContent).toBe("You already call carol “Aunt Carol”. A nickname is one contact's.");
        await type(field("contact-called"), "Bobby");
        await press(button("Done"));
        expect(plugin.made("edit")).toEqual([
            { account: "bob", nickname: "Aunt Carol", note: "owes me lunch" },
            { account: "bob", nickname: "Bobby", note: "owes me lunch" },
        ]);
        expect(find("change-form")).toBeNull();
        expect(row("bob")!.textContent).toContain("Bobby");
    });

    it("opens the contact an address names (another app's \"In contacts\" link), and nothing for an account that is not one", async () => {
        window.history.replaceState(null, "", "/?contact=bob");
        const plugin = alice();
        await show(plugin);
        // That one contact is watched until it was said, and no longer.
        expect([plugin.opened.includes("contact bob"), plugin.open()]).toEqual([true, ["list 0 20 null"]]);
        expect(plugin.calls).toEqual([]);
        expect(find("contact-card")).toBeTruthy();
        expect(field("contact-called")).toBeNull();
        await press(find("edit-contact"));
        expect(field("contact-called")!.value).toBe("Buddy");
        expect(window.location.search).toBe("");
        await act(async () => root.unmount());
        document.body.innerHTML = "";
        window.history.replaceState(null, "", "/?contact=erin");
        await show(alice());
        expect(find("change-form")).toBeNull();
        expect(window.location.search).toBe("");
    });

    it("removes a contact after asking", async () => {
        const plugin = alice();
        await show(plugin);
        await press(row("bob"));
        await press(find("edit-contact"));
        await press(button("Remove"));
        expect(text()).toContain("Remove bob from your contacts?");
        expect(plugin.made("remove")).toEqual([]);
        await press(button("Keep"));
        expect(find("change-form")).toBeTruthy();
        await press(button("Remove"));
        await press(button("Remove", find("remove-confirm")!));
        expect(plugin.made("remove")).toEqual([{ account: "bob" }]);
        expect(rows()).toEqual(["carol", "dave"]);
    });
});

describe("saving the list and bringing it in", () => {
    it("hands the plugin's text to the browser as contacts.json", async () => {
        const plugin = alice();
        await show(plugin);
        await menu("Export contacts");
        expect(text()).toContain("Anyone who has the file can read your contacts' names and notes.");
        await press(button("Export"));
        expect(plugin.made("export_list")).toEqual([{}]);
        expect(saveAs.mock.calls).toEqual([["contacts.json", await plugin.call("export_list", {})]]);
    });

    it("brings in the chosen file and says what became of it", async () => {
        const plugin = alice();
        plugin.importing = {
            problem: "",
            text: "",
            added: 12,
            changed: 0,
            kept: 3,
            skipped: [
                { account: "oldfriend", problem: "no-such-account", text: "There is no account named oldfriend on this network." },
                { account: "erin", problem: "nickname-taken", text: "You already call bob “Buddy”. A nickname is one contact's." },
            ],
        };
        await show(plugin);
        await menu("Import contacts");
        await choose(new File(["the text"], "contacts.json"));
        expect(find("file-name")!.textContent).toBe("contacts.json");
        await press(find("use-file"));
        await press(button("Import"));
        await waitForFile(() => !!find("brought-in") || !!find("said"));
        expect(plugin.made("import_list")).toEqual([{ text: "the text", replace: true }]);
        expect(text()).toContain("Import Complete");
        expect(text()).toContain("12 added, 3 kept, 2 skipped.");
        expect(Array.from(document.querySelectorAll('[data-testid="left-out"]'), (el) => el.textContent)).toEqual([
            "oldfriendThere is no account named oldfriend on this network.",
            "erinYou already call bob “Buddy”. A nickname is one contact's.",
        ]);
        await press(button("Done"));
        expect(find("brought-in")).toBeNull();
    });

    it("keeps mine unless asked, and shows the plugin's sentence for a file that is not a list", async () => {
        const plugin = alice();
        await show(plugin);
        await menu("Import contacts");
        await choose(new File(["{"], "notes.txt"));
        await press(button("Import"));
        await waitForFile(() => !!find("brought-in") || !!find("said"));
        expect(plugin.made("import_list")).toEqual([{ text: "{", replace: false }]);
        expect(find("said")!.textContent).toBe("That text is cut off or was changed: it cannot be read as a list of contacts.");
        expect(find("brought-in")).toBeNull();
    });
});

describe("one person's device details", () => {
    it("permits only a user gesture from a supported secure top-level document", async () => {
        const requests: unknown[] = [];
        const who = {name: ["Test Person"], email: ["person@example.test"]};
        const owner = {} as Window & typeof globalThis;
        const contacts = {
            getProperties: async () => ["name","email","icon"],
            select: async (...args: unknown[]) => { requests.push(args); return [who]; },
        };
        const context = {isSecureContext:true, top:owner, self:owner, navigator:{contacts}};
        expect(await devicePicker({...context, top:null})).toBeUndefined();
        expect(await devicePicker({...context, isSecureContext:false})).toBeUndefined();
        expect(await devicePicker({...context, navigator:{}})).toBeUndefined();
        const pick = await devicePicker(context);
        expect(requests).toEqual([]);
        expect(await pick?.()).toEqual(who);
        expect(requests).toEqual([[["name","email"],{multiple:false}]]);
    });
});

describe("Blocked", () => {
    it("maintains an independent list and a private reason without creating or editing a contact", async () => {
        const calls: CardAction[] = [];
        let all!: (values:string[]) => void;
        let one!: (data:Details) => void;
        let current: Details = {available:false,revision:0n,text:"",more:false,cards:[]};
        const cards: Cards = {
            ...cardFixture().api,
            blocked(_, update) {
                all = update;
                all([]);
                return () => {};
            },
            watchBlock(_, account, update) {
                expect(account).toBe("eve");
                one = update;
                update(current);
                return () => {};
            },
            async request(_, action) {
                calls.push(action);
                current = {...current, available:action.op === BLOCK, text:action.text || "", revision:current.revision + 1n};
                all(current.available ? ["eve"] : []);
                one(current);
                return current;
            },
        };
        const plugin = Object.assign(new FakePlugin("alice"), {cards});
        await show(plugin);
        await press(find("open-blocked"));
        await type(field("block-who"), "alice");
        expect(button("Review")?.disabled).toBe(true);
        await type(field("block-who"), "@eve");
        await press(button("Review"));
        const reason = async (value:string) => {
            const input = document.getElementById("block-why") as HTMLTextAreaElement;
            await act(async () => {
                Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, "value")!.set!.call(input,value);
                input.dispatchEvent(new Event("input",{bubbles:true}));
            });
            await settle();
        };
        await reason("é".repeat(141));
        expect(button("Block account")?.disabled).toBe(true);
        await reason("Private reason");
        await press(button("Block account"));
        await press(button("Blocked list"));
        expect(text()).not.toContain("Private reason");
        await press(find("blocked-account"));
        expect(field("block-why")!.value).toBe("Private reason");
        await reason("Updated");
        await press(button("Save reason"));
        await press(button("Unblock"));
        await press(button("Blocked list"));
        expect(find("blocked-account")).toBeNull();
        expect(calls).toEqual([
            {account:"eve", op:BLOCK, text:"Private reason", revision:0n},
            {account:"eve", op:BLOCK, text:"Updated", revision:1n},
            {account:"eve", op:UNBLOCK, revision:2n},
        ]);
        expect(plugin.calls).toEqual([]);
        expect(plugin.list).toEqual([]);
    });
});

describe("private contact details", () => {
    it("stages a vCard locally, saves against the reviewed revision and confirms exports and deletion", async () => {
        const details = cardFixture();
        await show(Object.assign(alice(), {cards: details.api}));
        await press(row("bob"));
        expect(details.sessions).toEqual([]);
        await press(find("open-private"));
        expect(details.sessions).toEqual(["alice/bob"]);
        expect(details.calls).toEqual([{op: AVAILABLE}]);
        const upload = find<HTMLInputElement>("vcard-input")!;
        Object.defineProperty(upload, "files", {value:[new File([vcard],"contact.vcf")], configurable:true});
        await act(async () => upload.dispatchEvent(new Event("change",{bubbles:true})));
        await waitForFile(() => !!field("device-part-0")?.value);
        expect(details.calls.at(-1)).toEqual({op:PARSE, text:vcard});
        expect(field("device-part-0")!.value).toBe(exampleCard.name);
        expect(button("Export vCard")).toBeUndefined();
        await type(field("device-part-1"), "local@example.test");
        await press(button("Save private details"));
        expect(details.calls.at(-1)).toMatchObject({op:SAVE, account:"bob", revision:4294967300n,
            card:{name:exampleCard.name, email:"local@example.test", os_id:""}});
        await press(button("Export vCard"));
        expect(saveAs.mock.calls).toEqual([]);
        await press(button("Download vCard"));
        expect(details.calls.at(-1)).toEqual({op:EXPORT,account:"bob",revision:4294967301n});
        expect(saveAs.mock.calls).toEqual([["contact.vcf",vcard,"text/vcard;charset=utf-8"]]);
        await press(button("Clear"));
        await press(button("Clear details"));
        expect(details.calls.at(-1)).toEqual({op:CLEAR,account:"bob",revision:4294967301n});
        expect(field("device-part-0")!.value).toBe("");
        await press(button("Back to card"));
        expect(details.sessions).toEqual(["alice/bob","closed"]);
    });

    it("stages a simulated personal device card and requires an explicit save to link or unlink", async () => {
        const details = cardFixture();
        await show(Object.assign(new FakePlugin("alice"), {cards:details.api}));
        await press(find("my-card"));
        expect(details.sessions).toEqual([]);
        await press(find("open-private"));
        expect(details.sessions).toEqual(["alice/alice"]);
        await press(button("Use Mac My Card"));
        expect(details.calls.map(req => req.op)).toEqual([AVAILABLE,MINE]);
        expect(field("device-part-1")!.value).toBe(exampleCard.email);
        expect(text()).not.toContain(exampleCard.os_id);
        await press(button("Save private details"));
        expect(details.calls.at(-1)).toMatchObject({op:SAVE,account:"alice",card:exampleCard});
        await press(button("Refresh from Mac"));
        expect(field("device-part-4")!.value).toBe("New City");
        await press(button("Unlink"));
        await press(button("Save private details"));
        expect(details.calls.at(-1)).toMatchObject({op:SAVE,account:"alice",card:{os_id:"",city:"New City"}});
        await type(field("device-part-2"),"555-0123");
        await act(async () => details.push(exampleCard));
        expect(button("Save private details")!.disabled).toBe(true);
        await press(button("Reload details"));
        expect(field("device-part-2")!.value).toBe(exampleCard.phone);
    });

    it("asks only for an explicit search and imports a single selected Mac result into a saved account draft", async () => {
        const details = cardFixture();
        await show(Object.assign(alice(), {cards:details.api}));
        await press(row("bob"));
        await press(find("open-private"));
        expect(button("Use Mac My Card")).toBeUndefined();
        await type(field("device-query"), "Person");
        expect(details.calls).toEqual([{op:AVAILABLE}]);
        await press(button("Search Mac"));
        expect(field("device-part-0")!.value).toBe("");
        await press(document.querySelector(".device-options > button"));
        expect(field("device-part-0")!.value).toBe(exampleCard.name);
        await press(button("Discard draft"));
        expect(field("device-part-0")!.value).toBe("");
        expect(details.calls).toHaveLength(2);
    });
});

describe("My card", () => {
    it("pins the signed-in account once, separates public and local details, and stays in Contacts", async () => {
        const plugin = alice().has("alice", "Only me", "Never publish", { display_name: "Alice Smith", bio: "Painter" });
        const opened: string[] = [];
        await show(plugin, { framed: true, ready: Promise.resolve({}), open: (app, path) => opened.push(app + path) });
        expect(rows()).not.toContain("alice");
        await press(find("my-card"));
        expect(plugin.open()).toContain("contact alice");
        expect(find("self-card")!.textContent).toContain("Alice Smith");
        expect(find("self-card")!.textContent).toContain("Painter");
        expect(find("self-card")!.textContent).not.toContain("Never publish");
        expect(opened).toEqual([]);
        await press(button("Edit local nickname and note"));
        expect(field("contact-called")!.value).toBe("Only me");
        expect(plugin.open()).not.toContain("contact alice");
        expect(plugin.calls).toEqual([]);
    });

    it("does not require a contact record or a grant for the account's own card", async () => {
        const plugin = new FakePlugin("alice");
        await show(plugin);
        await press(find("my-card"));
        expect(find("self-card")!.textContent).toContain("@alice");
        expect(button("Edit public profile")).toBeUndefined();
        expect(button("Edit local nickname and note")).toBeUndefined();
        expect(plugin.calls).toEqual([]);
    });
});

describe("local app settings", () => {
    it("watches only the selected provider, renders its live value and rejects stale drafts", async () => {
        const watched: string[] = [];
        const saved: Edit[] = [];
        const defaults = { help: "", choices: [], min: 0, max: 8, step: 1 };
        let update!: (s: Snapshot) => void;
        const state = (revision: bigint, muted: boolean) => ({ revision, values: [
            { id: 1, inherited: !muted, number: muted ? 1 : 0, text: "" },
            { id: 2, inherited: true, number: 0, text: "" },
            { id: 3, inherited: false, number: 0, text: "Last active today" },
        ] });
        const changes: [string, string, boolean][] = [];
        const settings: LocalSettings = {
            providers: async () => ["garden", "lodge"],
            info: async (_,app) => ({name:"🧑🏽‍🌾 Journal",blockChecks:app === "garden"}),
            inventory(_,next) { next(["garden","lodge"]); return () => {}; },
            access: async () => false,
            allow: async (owner,app,grant,blockChecks) => {
                expect(blockChecks).toBe(grant && app === "garden");
                changes.push([owner,app,grant]);
                return grant;
            },
            schema: async () => ({ version: 1, fields: [
                { ...defaults, kind: TOGGLE, label: "Muted", id: 1 },
                { ...defaults, kind: TEXT, label: "Label", id: 2 },
                { ...defaults, kind: STATUS, label: "Activity", id: 3 },
            ] }),
            watch(owner, app, account, next) {
                watched.push([owner, app, account].join(" "));
                update = next;
                next(state(2n, false));
                return () => { watched.push("closed " + app); };
            },
            save: async (_owner, _app, edit) => { saved.push(edit); },
        };
        const plugin = Object.assign(alice(), { settings });
        await show(plugin);
        await press(row("bob"));
        expect(find("note")!.textContent).toBe("owes me lunch");
        await press(find("open-settings"));
        expect(watched).toEqual([]);
        const expand = (app:string) => press(document.querySelector(`[data-app="${app}"] > button`));
        const badge = (app:string) => document.querySelector<HTMLElement>(`[data-app="${app}"] .provider-letter`)!;
        expect(badge("garden").textContent).toBe("🧑🏽‍🌾");
        expect(badge("garden").dataset.tone).not.toBe(badge("lodge").dataset.tone);
        expect(find("contact-settings")!.textContent).toContain("@garden");
        expect(find("contact-settings")!.textContent).toContain("@lodge");
        await expand("garden");
        expect(watched).toEqual([]);
        expect(find("contact-settings")!.textContent).toContain("garden");
        expect(find("contact-settings")!.textContent).toContain("contact list, notes and addresses stay private");
        expect(find("contact-settings")!.textContent).toContain("whether an account is blocked");
        expect(find("contact-settings")!.textContent).not.toContain("Open another app");
        await press(button("Cancel"));
        expect(changes).toEqual([]);
        await expand("garden");
        await press(button("Allow card access"));
        expect(watched).toEqual(["alice garden bob"]);
        expect(find("contact-settings")!.textContent).toContain("Last active today");
        const toggle = () => document.querySelector('[role="switch"]')!;
        await press(toggle());
        expect(saved).toEqual([{ account: "bob", revision: 2n, value: { id: 1, number: 1, inherited: false, text: "" } }]);
        expect(toggle().getAttribute("aria-checked")).toBe("false");
        await act(async () => update(state(3n, true)));
        expect(toggle().getAttribute("aria-checked")).toBe("true");
        await press(button("Restore default"));
        expect(saved[1]).toEqual({ account: "bob", revision: 3n, value: { id: 1, number: 0, inherited: true, text: "" } });
        await type(document.querySelector('[data-field="2"] input'), "Friends");
        await act(async () => update(state(4n, false)));
        expect(button("Save setting")).toBeUndefined();
        await press(button("Reload field"));
        await expand("lodge");
        expect(watched).toEqual(["alice garden bob","closed garden"]);
        await press(button("Allow card access"));
        await press(button("Revoke card access"));
        expect(document.querySelector('[role="switch"]')).toBeNull();
        expect(find("contact-settings")!.textContent).not.toContain("Last active today");
        expect(changes).toEqual([["alice","garden",true],["alice","lodge",true],["alice","lodge",false]]);
        await press(button("Details"));
        expect(watched).toEqual(["alice garden bob", "closed garden", "alice lodge bob", "closed lodge"]);
        expect(find("note")!.textContent).toBe("owes me lunch");
        expect(saved).toHaveLength(2);
        expect(plugin.calls).toEqual([]);
    });

    it("shows only approved read-only annotations, opens the matching app, and clears data on revocation or failure", async () => {
        const plugin = alice();
        const allow = (app:string) => ({app:app+"/annotate", what:"annotate", since:1796212800});
        plugin.granted = [
            allow("orchard"), allow("revoked"),
            {app:"lodge/trust",what:"trust",since:1796212800},
        ];
        plugin.granted.push(allow("removed"));
        let inventory!:(apps:string[])=>void;
        const observed: string[] = [];
        const checks: string[] = [];
        const requested: string[] = [];
        const spec = {help:"", choices:[], min:0, max:100, step:1};
        let end!: (e:unknown) => void;
        let push!: (item:Snapshot) => void;
        const snapshot = (count:number): Snapshot => ({revision:1n,values:[
            {id:1, text:"Personal configuration", number:0, inherited:false},
            {id:2, text:"Local status", number:0, inherited:true},
            {id:3, text:"", number:count, inherited:true},
        ]});
        const settings: LocalSettings = {
            providers: async () => ["lodge","orchard","revoked"],
            info: async (_,app) => {requested.push(app);return {name:app,blockChecks:false};},
            inventory(_,next) {inventory=next; next(["lodge","orchard","revoked"]); return () => {};},
            access: async (_, app) => { checks.push(app); return app === "orchard"; },
            allow: async () => {throw Error("Unexpected access request");},
            schema: async () => ({version:1, fields:[
                {...spec, id:1,kind:TEXT, label:"Private"},
                {...spec, id:2,kind:STATUS, label:"Activity"},
                {...spec, id:3,kind:METRIC, label:"Visits"},
            ]}),
            watch(owner, app, account, next, fail) {
                observed.push([owner,app,account].join(" "));
                end = fail;
                push = next;
                next(snapshot(7));
                return () => { observed.push("closed"); };
            },
            save: async () => {throw Error("Unexpected edit");},
        };
        await show(Object.assign(plugin,{settings}));
        expect(observed).toEqual([]);
        await press(row("bob"));
        expect(checks).toEqual(["orchard","revoked"]);
        expect(requested).toEqual(["orchard","revoked"]);
        expect(observed).toEqual(["alice orchard bob"]);
        const summary = () => document.querySelector('[data-provider="orchard"]');
        expect(summary()!.textContent).toContain("Local status");
        expect(summary()!.textContent).toContain("Visits7");
        expect(summary()!.textContent).not.toContain("Personal configuration");
        await act(async () => push(snapshot(42)));
        expect(summary()!.textContent).toContain("Visits42");
        expect(find("note")!.textContent).toBe("owes me lunch");
        await press(summary());
        expect(document.querySelector('[data-app="orchard"] [aria-expanded=true]')).toBeTruthy();
        expect(button("Revoke card access")).toBeTruthy();
        await press(button("Details"));
        expect(find("note")!.textContent).toBe("owes me lunch");
        expect(summary()).toBeTruthy();
        plugin.granted = [];
        await pushed(plugin);
        expect(summary()).toBeNull();
        plugin.granted = [allow("orchard")];
        await pushed(plugin);
        expect(summary()).toBeTruthy();
        await act(async () => inventory(["lodge"]));
        await settle();
        expect(summary()).toBeNull();
        expect(checks).not.toContain("removed");
        await act(async () => inventory(["orchard"]));
        await settle();
        expect(summary()).toBeTruthy();
        await act(async () => end(Error("Unavailable")));
        expect(summary()).toBeNull();
        await act(async () => push(snapshot(15)));
        expect(summary()).toBeNull();
        expect(find("note")!.textContent).toBe("owes me lunch");
    });

    it("lets the user revoke annotation access without touching membership", async () => {
        const plugin = alice();
        plugin.granted = [
            {app:"garden/annotate",what:"annotate-blocks",since:1796212800},
            {app:"garden/trust",what:"trust",since:1796212800},
        ];
        await show(plugin);
        await menu("App permissions");
        const grant = document.querySelector('[data-app="garden/annotate"]')!;
        expect(grant.textContent).toContain("garden · See whose cards you open and check if someone is blocked");
        await press(button("Revoke", grant));
        expect(plugin.made("revoke")).toEqual([{app:"garden/annotate"}]);
        expect(find("apps")!.textContent).toContain("garden · Check if someone is a contact");
    });

    it("labels membership permission by app and revokes only that permission", async () => {
        const plugin = alice().allows("lodge");
        plugin.granted.push({app:"garden/trust", what:"trust", since:1796212800});
        await show(plugin);
        await menu("App permissions");
        const grant = document.querySelector('[data-app="garden/trust"]')!;
        expect(grant.textContent).toContain("garden · Check if someone is a contact");
        await press(button("Revoke", grant));
        expect(plugin.made("revoke")).toEqual([{app:"garden/trust"}]);
        expect(find("apps")!.textContent).toContain("lodge · Look up names");
    });

    it("lets the user revoke the exact field that was shared", async () => {
        const plugin = alice();
        const app = "shop/field/bob/note";
        plugin.granted.push({ app, what: "field", since: 1796212800 });
        await show(plugin);
        await menu("App permissions");
        expect(find("apps")!.textContent).toContain("shop · @bob · private note");
        await press(button("Revoke"));
        expect(plugin.made("revoke")).toEqual([{ app }]);
    });
});

describe("apps that may look up names", () => {
    it("allows revocation even when the last contact was removed", async () => {
        const plugin = new FakePlugin("alice").allows("market");
        await show(plugin);
        await press(button("App permissions"));
        await press(button("Revoke"));
        expect(plugin.made("revoke")).toEqual([{ app: "market" }]);
    });
    it("lists them and takes a permission back", async () => {
        const plugin = alice().allows("market");
        await show(plugin);
        await menu("App permissions");
        expect(plugin.open()).toEqual(["list 0 20 null", "permissions"]);
        expect(find("apps")!.textContent).toContain("App permissions");
        expect(document.querySelector('[data-testid="app-row"]')!.textContent).toBe("market · Look up namesSince 2 December 2026Revoke");
        await press(button("Revoke"));
        expect(plugin.made("revoke")).toEqual([{ app: "market" }]);
        // Gone when the watch says so; and the watch is let go of with the sheet.
        expect(document.querySelector('[data-testid="app-row"]')).toBeNull();
        expect(text()).toContain("No apps have permission yet.");
    });
});
