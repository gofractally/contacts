// The photo stays a typed byte array across the web bridge. Only the
// public fields can travel to the Contacts service. Private records have another API.
import type { ClientPlugin } from "@psibase/common-lib";
// @ts-ignore The locked PSIO implementation is JavaScript.
import { PsszSchema } from "../../psio/pssz.js";

export type PublicProfile = { displayName: string; bio: string; avatar: string; token: string; provider:string };
export type ProfileChange = {
    account:string; display_name:string; bio:string; change_words:boolean;
    picture:0|1|2; image:Uint8Array; token:string; change_provider:boolean; provider:string;
};
export type ProfileMethods = {
    edit_my_profile: { args: { request:Uint8Array }; result:Uint8Array };
    save_my_profile: { args: ProfileChange; result:string };
};
export type ProfileEditor = {
    read(account:string):Promise<PublicProfile>;
    save(change:ProfileChange):Promise<string>;
    readonly preview?:boolean;
};
const wire = new PsszSchema({
    u8: { Int:{bits:8,isSigned:false} },
    text:{Custom:{id:"utf8",type:{List:"u8"}}},
});
const snapshot = wire.type({Tuple:["text","text","text","text","text"]});
export function profileEditor(plugin: ClientPlugin<ProfileMethods,Record<string, never>>):ProfileEditor {
    function current(account:string) {
        if (!account || plugin.state().user !== account) throw Error("The signed-in account changed.");
    }
    return {
        async read(account) {
            current(account);
            const answer = await plugin.callAs(account,"edit_my_profile",{request:wire.type("text").encode(account)});
            current(account);
            if (!(answer instanceof Uint8Array)) throw Error("Please update Contacts to edit your profile.");
            const [displayName,bio,avatar,token,provider] = snapshot.decode(answer);
            return {displayName,bio,avatar,token,provider};
        },
        async save(change) {
            current(change.account);
            const result = await plugin.callAs(change.account,"save_my_profile",change);
            current(change.account);
            return result;
        },
    };
}
