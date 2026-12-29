import { createContext, useContext, useEffect, useState } from "react";
import type { ContactsPlugin } from "../lib/plugin";
import { picture, type Picture } from "../lib/pictures";

export const Pictures = createContext<ContactsPlugin | null>(null);

export function usePicture(account: string, size: number) {
    const plugin = useContext(Pictures);
    const [shown, show] = useState<{ account: string; size: number; plugin: ContactsPlugin; art?: Picture }>();
    useEffect(() => {
        if (!plugin || !account) return;
        let current = true;
        void picture(plugin, account, size).then((art) => {
            if (current) show({ account, size, plugin, art });
        });
        return () => { current = false; };
    }, [plugin, account, size]);
    return shown?.account === account && shown.size === size && shown.plugin === plugin ? shown.art : undefined;
}
