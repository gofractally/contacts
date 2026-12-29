import type { ContactsPlugin } from "./plugin";

// Coalesce a list's requests in the same turn. Keep only a small working set
// per plugin instance. No photos, URLs or credentials go to Accounts.
export type Art = "pictures" | "rings";
export type Picture = { src: string; diameter: string };
type Answer = (value: Picture | undefined) => void;
type Reader = {
    waiting: Map<string, Map<string, Answer>>;
    cached: Map<string, Promise<Picture | undefined>>;
};
const readers = new WeakMap<ContactsPlugin, Reader>();

// Accounts owns the geometry. The returned SVG is an image, never markup.
function image(value: string | { svg: string; inside: number }): Picture | undefined {
    const { svg, inside } = typeof value === "string" ? { svg: value, inside: 10000 } : value;
    if (!svg?.startsWith("<svg ") || !Number.isInteger(inside) || inside <= 0 || inside > 10000) return;
    return {
        src: `data:image/svg+xml,${encodeURIComponent(svg)}`,
        diameter: inside / 100 + "%",
    };
}

async function send(plugin: ContactsPlugin, size: number, art: Art, pending: Map<string, Answer>) {
    const entries = Array.from(pending);
    for (let i = 0; i < entries.length; i += 64) {
        const group = entries.slice(i, i + 64);
        const accounts = group.map(([name]) => name);
        try {
            const images = await plugin.call(art, { accounts, size });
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

export function picture(plugin: ContactsPlugin, account: string, size: number, art: Art = "pictures") {
    let reader = readers.get(plugin);
    if (!reader) {
        reader = { waiting: new Map(), cached: new Map() };
        readers.set(plugin, reader);
    }
    const { waiting, cached } = reader;
    const bucket = art + ":" + size;
    const key = bucket + ":" + account;
    const known = cached.get(key);
    if (known) return known;
    let batch = waiting.get(bucket);
    if (!batch) {
        batch = new Map();
        waiting.set(bucket, batch);
        const pending = batch;
        void Promise.resolve().then(() => {
            waiting.delete(bucket);
            return send(plugin, size, art, pending);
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
