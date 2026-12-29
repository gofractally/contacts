import { useLayoutEffect, useRef, useState } from "react";
import type { Contact } from "../lib/plugin";
import { usePicture } from "../hooks/use-picture";
import { source } from "../lib/face";

type Person = Pick<Contact, "account" | "avatar"> & Partial<Pick<Contact, "nickname" | "display_name">>;

export function Face({contact, size, photo, onBroken, privatePhoto}: {contact: Person; size: number; photo?: string; onBroken?:()=>void; privatePhoto?:boolean}) {
    const [broken, setBroken] = useState("");
    const src = source(contact, photo);
    const portrait = !!src && broken !== src;
    const local = privatePhoto && photo?.startsWith("blob:") && portrait;
    const {src: art, diameter = "100%"} = usePicture(local ? "" : contact.account, size, portrait ? "rings" : "pictures") ?? {};
    // Veil can hide a decoded photo later. Restore the complete account
    // robot on that signal, exactly as we do on a failed image load.
    const picture=useRef<HTMLImageElement>(null);
    useLayoutEffect(()=>{
        const img=picture.current;
        if (!img) return;
        function unavailable(){
            if (picture.current!==img) return;
            setBroken(src);
            onBroken?.();
        }
        img.addEventListener("veil-blocked",unavailable);
        return ()=>img.removeEventListener("veil-blocked",unavailable);
    },[src,portrait,onBroken]);
    // Only sealed private bytes or a local private draft may omit the rim.
    if (local)
        return <span aria-hidden="true" className="person-face" data-testid="local-portrait" style={{width:size,height:size}}>
            <img ref={picture} key={src} alt="" data-testid="private-picture" src={src}
                style={{width:"100%",height:"100%"}} onError={()=>{setBroken(src);onBroken?.();}} />
        </span>;
    return <span aria-hidden="true" className="person-face" data-testid={portrait ? "portrait" : "robot"}
        style={{width:size, height:size}}>
        {art && <img className="account-art" src={art} alt="" />}
        {portrait && <img ref={picture} key={src} alt="" data-testid="picture" src={src}
            style={{width:diameter, height:diameter}} onError={() => {setBroken(src);onBroken?.();}} />}
    </span>;
}
