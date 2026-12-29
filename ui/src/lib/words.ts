// The page's own words: how a count, a day and the answer of an import are
// said. What went wrong with what the user typed is NOT here: those
// sentences are the plugin's (`Outcome.text`), shown as they are.
import type { Contact, Imported } from "./plugin";

/** "3 contacts · kept on this device only" */
export const countLine = (contacts: number): string =>
    `${contacts} ${contacts === 1 ? "contact" : "contacts"} · kept on this device only`;

/** The first line of a row: the user's own nickname for the person, else the name their profile gives, else the account. */
export const nameShown = (contact: Pick<Contact, "account" | "nickname"> & { display_name?: string }) =>
    contact.nickname || contact.display_name || contact.account;

/** "4 December 2026", of seconds since 1970. */
export const dayOf = (seconds: number | string): string =>
    new Date(Number(seconds) * 1000).toLocaleDateString("en-GB", {
        day: "numeric",
        month: "long",
        year: "numeric",
    });

/** "12 added, 3 kept, 2 skipped." */
export const broughtIn = (result: Imported): string => {
    const said = [`${result.added} added`];
    if (result.changed > 0) said.push(`${result.changed} changed`);
    if (result.kept > 0) said.push(`${result.kept} kept`);
    if (result.skipped.length > 0) said.push(`${result.skipped.length} skipped`);
    return `${said.join(", ")}.`;
};


/** A call that gave no answer, in the words it came with. */
export const why = (error: unknown): string => {
    const text = ((error as { message?: string })?.message ?? String(error)).trim();
    return /[.!?]$/.test(text) ? text : `${text}.`;
};

/** Encode the raw account segment once. A literal # would start a fragment.
 * Keep the photo revision outside the encoded segment for cache invalidation. */
export const pictureUrl = (avatar: string): string => {
    const match = /^\/avatar\/([a-z0-9-]+|#[a-p][a-z2-7]{10}[aiqy]a)(\?v=[0-9]+)?$/.exec(avatar);
    return match ? `/avatar/${encodeURIComponent(match[1])}${match[2] ?? ""}` : "";
};
