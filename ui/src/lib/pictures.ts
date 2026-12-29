import type { ContactsPlugin } from "./plugin";

// Coalesce a list's requests in the same turn. Keep only a small working set
// per plugin instance. No photos, URLs or credentials go to Accounts.
export type Picture = { src: string; diameter: string };
type Answer = (value: Picture | undefined) => void;
type Reader = {
    waiting: Map<number, Map<string, Answer>>;
    cached: Map<string, Promise<Picture | undefined>>;
};
const readers = new WeakMap<ContactsPlugin, Reader>();

// The last field border of the 100-unit picture bounds an ordinary <img>.
// The returned SVG is used only in image context, never as DOM or markup.
function image(svg: string): Picture | undefined {
    if (!svg?.startsWith("<svg ")) return;
    const border = /<circle cx="50" cy="50" r="([\d.]+)" fill="none" stroke="[^"]+" stroke-width="([\d.]+)"\/><\/svg>$/.exec(svg);
    const width = border ? Number(border[1]) * 2 - Number(border[2]) : 0;
    return {
        src: `data:image/svg+xml,${encodeURIComponent(svg)}`,
        diameter: width > 0 && width <= 100 ? Number(width.toFixed(3)) + "%" : "100%",
    };
}

async function send(plugin: ContactsPlugin, size: number, pending: Map<string, Answer>) {
    const entries = Array.from(pending);
    for (let i = 0; i < entries.length; i += 64) {
        const group = entries.slice(i, i + 64);
        const accounts = group.map(([name]) => name);
        try {
            const images = await plugin.call("pictures", { accounts, size });
            if (images.length === accounts.length) {
                group.forEach(([, answer], j) => answer(image(images[j])));
                continue;
            }
        } catch {
            // The local plugin may be unavailable while signing out.
        }
        for (const [, answer] of group) answer(undefined);
    }
}

export function picture(plugin: ContactsPlugin, account: string, size: number) {
    let reader = readers.get(plugin);
    if (!reader) {
        reader = { waiting: new Map(), cached: new Map() };
        readers.set(plugin, reader);
    }
    const { waiting, cached } = reader;
    const key = size + ":" + account;
    const known = cached.get(key);
    if (known) return known;
    let batch = waiting.get(size);
    if (!batch) {
        batch = new Map();
        waiting.set(size, batch);
        const pending = batch;
        void Promise.resolve().then(() => {
            waiting.delete(size);
            return send(plugin, size, pending);
        });
    }
    const pending = batch;
    const result = new Promise<Picture | undefined>((answer) => pending.set(account, answer));
    cached.set(key, result);
    void result.then((value) => {
        if (!value) cached.delete(key);
        else if (cached.size > 128) cached.delete(cached.keys().next().value!);
    });
    return result;
}
