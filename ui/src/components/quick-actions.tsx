import {useEffect, useState} from "react";
import {appNamePattern,accountNamePattern} from "../../shared/lib/account-form.ts";
import type {LocalSettings, QuickAction} from "../lib/settings";
import "./quick-actions.css";

// A fixed vector vocabulary prevents an installed app from supplying markup
// or a tracking image. Unknown symbols get the general app glyph.
const paths:Record<string,string> = {
    message:"M21.5 11.1c0 4.8-4.2 8.5-9.5 8.5-1.5 0-2.9-.26-4.2-.8l-5.3 2.4 1.6-5C3 14.7 2.5 13 2.5 11.1 2.5 6.4 6.7 2.8 12 2.8s9.5 3.6 9.5 8.3Z",
    phone:"M6.8 2.6c.7-.2 1.5.12 1.8.8l1.7 4.2c.25.6.1 1.2-.4 1.7L8.2 11c1.25 2.2 2.75 3.65 4.9 4.8l1.7-1.7c.5-.5 1.1-.65 1.7-.4l4.1 1.7c.68.3 1.05 1.1.83 1.8l-.6 2.4c-.3 1.2-1.4 2-2.6 1.9C9.8 20.8 3.1 14.1 2.5 5.7c-.1-1.2.7-2.3 1.9-2.6Z",
    video:"M5 5.4h9a2.5 2.5 0 0 1 2.5 2.5v8.2a2.5 2.5 0 0 1-2.5 2.5H5a2.5 2.5 0 0 1-2.5-2.5V7.9A2.5 2.5 0 0 1 5 5.4ZM16.5 10 22 6.6v10.8L16.5 14",
    mail:"M5 4.6h14a2.6 2.6 0 0 1 2.6 2.6v9.6a2.6 2.6 0 0 1-2.6 2.6H5a2.6 2.6 0 0 1-2.6-2.6V7.2A2.6 2.6 0 0 1 5 4.6Zm-2 1.5 8 6.15a1.7 1.7 0 0 0 2 0l8-6.15",
    calendar:"M6 3v4M18 3v4M3 10h18M3 5h18v16H3Z",
    star:"m12 2 3 6.5 7 1-5 5 1.2 7-6.2-3.4-6.2 3.4 1.2-7-5-5 7-1Z",
    person:"M16.5 7.5a4.5 4.5 0 1 1-9 0 4.5 4.5 0 1 1 9 0ZM4 21a8 7 0 0 1 16 0",
    send:"M2 11 22 2 13 22l-2-9Zm9 2L22 2",
    folder:"M2 6a2 2 0 0 1 2-2h5l3 3h8a2 2 0 0 1 2 2v11H2Z",
    app:"M3 3h7v7H3ZM14 3h7v7h-7ZM3 14h7v7H3ZM14 14h7v7h-7Z",
};
const order=["message","phone","video","mail"];
const rank=(action:QuickAction)=>order.includes(action[2])?order.indexOf(action[2]):order.length;
const safe=(item:QuickAction)=>{
    const [app,,,label,,route]=item;
    const path=route.replace("{account}","x");
    return appNamePattern.test(app) && !!label && route.includes("{account}") &&
        /^\/(?!\/)[a-zA-Z0-9/_.?#&=+\-]*$/.test(path) && !path.split("/").some(s=>s==="."||s==="..");
};
export function QuickActions({api,owner,account,openApp}:{
    api?:LocalSettings; owner:string; account:string; openApp:(app:string,path:string)=>void
}) {
    const [items,set]=useState<QuickAction[]>([]);
    useEffect(()=>{
        set([]);
        return api?.actions?.(owner,list=>set(list.filter(safe).sort((a,b)=>rank(a)-rank(b))),()=>set([]));
    },[api,owner]);
    if(!items.length || account===owner || !accountNamePattern.test(account)) return null;
    return <div className="quick-actions" role="group" aria-label="Contact actions" data-testid="contact-actions">
        {items.map(([app,name,icon,label,tip,path])=>{
            const title=tip+" · @"+account+" · "+name+" (@"+app+")";
            const duplicate=items.filter(a=>a[2]===icon || a[3]===label).length>1;
            return <button type="button" key={app+":"+path} title={title} aria-label={title}
                data-service={app} data-action={icon}
                onClick={()=>openApp(app,path.replace("{account}",encodeURIComponent(account)))}>
                <svg width="24" height="24" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round" strokeLinecap="round" aria-hidden="true">
                    <path d={Object.hasOwn(paths,icon)?paths[icon]:paths.app}/>
                </svg>
                <span>{label}</span>
                {duplicate && <small>@{app}</small>}
            </button>;
        })}
    </div>;
}
