import {pictureUrl} from "./words";
import {accountName, accountNumberFromString} from "../../shared/lib/account-codec";

// The app, welcome and approval pages each include /account-robots.js before
// their entry point. PsiDE otherwise copies the same artwork into all three.
declare global {
    function contactsPersonCoin(account: string, size: number, portrait: boolean): string;
}

// CommonApi draws the whole robot or the exact rim around a photo. SVG used as
// a CSS image can't load nested pictures. Keep the actual picture in a regular
// <img> for the local image filter and error handling. Its size is the square
// that personCoin reserves inside this account's rim in its 100-unit viewBox.
// Never parse a user's picture, URL or text as HTML.
export function drawing(account: string, size: number, portrait: boolean) {
    const svg = contactsPersonCoin(account, size, portrait);
    const slot = portrait && svg.match(/<image href="portrait" [^>]*?width="([\d.]+)"[^>]*\/>/);
    const art = slot ? svg.replace(slot[0], "") : svg;
    return {
        backgroundImage: `url("data:image/svg+xml,${encodeURIComponent(art)}")`,
        diameter: slot ? slot[1] + "%" : undefined,
    };
}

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
export function drawFace(node: HTMLElement, account: string, size: number, avatar = "") {
    const url = source({account, avatar});
    const {backgroundImage,diameter} = drawing(account, size, !!url);
    node.style.backgroundImage = backgroundImage;
    node.style.width = node.style.height = size + "px";
    node.replaceChildren();
    if (!url || !diameter) return;
    const photo = document.createElement("img");
    photo.alt = "";
    photo.style.width = photo.style.height = diameter;
    const unavailable = () => {
        if (node.contains(photo)) drawFace(node, account, size);
    };
    photo.onerror = unavailable;
    photo.addEventListener("veil-blocked",unavailable,{once:true});
    photo.src = url;
    node.append(photo);
}
