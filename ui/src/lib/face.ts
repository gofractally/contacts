import {pictureUrl} from "./words";
import {accountName, accountNumberFromString} from "../../shared/lib/account-codec";

import type { ContactsPlugin } from "./plugin";
import { picture } from "./pictures";

// The override is a local preview. An empty override previews photo removal.
// Contacts serves public account photos locally, never an external avatar service.
export function source({account, avatar}: {account:string; avatar:string}, photo?: string) {
    if (photo !== undefined) return photo.startsWith("blob:") ? photo : "";
    if (!avatar) return "";
    // The card may carry a friendly spelling while the service names its
    // picture by the canonical text of the same account number.
    const canonical = accountName(accountNumberFromString(account));
    if (!canonical || avatar.split("?", 1)[0] !== "/avatar/" + canonical) return "";
    return pictureUrl(avatar);
}

/** The standalone sheets use plain DOM elements, with the same artwork
 * and image boundaries as the React contact cards. */
const current = new WeakMap<HTMLElement, object>();

export function drawFace(plugin: ContactsPlugin, node: HTMLElement, account: string, size: number, avatar = "") {
    const url = source({account, avatar});
    const request = {};
    current.set(node, request);
    node.style.width = node.style.height = size + "px";
    node.replaceChildren();
    const photo = url ? document.createElement("img") : undefined;
    if (photo) {
        photo.alt = "";
        photo.style.width = photo.style.height = "100%";
        const unavailable = () => {
            if (current.get(node) === request) drawFace(plugin, node, account, size);
        };
        photo.onerror = unavailable;
        photo.addEventListener("veil-blocked", unavailable, {once:true});
        photo.src = url;
        node.append(photo);
    }
    void picture(plugin, account, size, photo ? "rings" : "pictures").then((art) => {
        if (current.get(node) !== request || !art) return;
        const base = document.createElement("img");
        base.alt = "";
        base.className = "account-art";
        base.src = art.src;
        node.prepend(base);
        if (photo) photo.style.width = photo.style.height = art.diameter;
    });
}
