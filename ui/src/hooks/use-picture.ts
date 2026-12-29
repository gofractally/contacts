import { createContext, useContext, useEffect, useState } from "react";
import type { ContactsPlugin } from "../lib/plugin";
import { picture, type Art, type Picture } from "../lib/pictures";

export const Pictures = createContext<ContactsPlugin | null>(null);

export function usePicture(account: string, size: number, kind: Art) {
    const plugin = useContext(Pictures);
    const [shown, show] = useState<{ account: string; size: number; kind: Art; plugin: ContactsPlugin; art?: Picture }>();
    useEffect(() => {
        if (!plugin || !account) return;
        let current = true;
        void picture(plugin, account, size, kind).then((art) => {
            if (current) show({ account, size, kind, plugin, art });
        });
        return () => { current = false; };
    }, [plugin, account, size, kind]);
    return shown?.account === account && shown.size === size && shown.kind === kind && shown.plugin === plugin ? shown.art : undefined;
}
