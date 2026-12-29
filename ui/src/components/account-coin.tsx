import { createContext, useContext, useEffect, useMemo, useRef, useState, useSyncExternalStore, type ReactNode } from "react";
import type { Cards, PhotoRecord } from "../lib/private-card";
import type { Contact } from "../lib/plugin";
import type { ProfileEditor } from "../lib/profile";
import { why } from "../lib/words";
import { centered, portrait } from "../lib/portrait";
import { source } from "../lib/face";
import { EditProfile } from "./profile-editor";
import { Face } from "./face";
import "./account-coin.css";

type Person = Pick<Contact,"account"|"avatar">;
type Local = {url:string; revision:bigint; error?:string};
const empty:Local = {url:"", revision:0n};
const objectUrl = (data:Uint8Array) => data.length
    ? URL.createObjectURL(new Blob([new Uint8Array(data)],{type:"image/jpeg"})) : "";

// The list and the open card share a single watch and a single object URL.
// No durable browser cache. The account-scoped plugin owns the sealed bytes.
function photos(cards:Cards|undefined,owner:string) {
    const entries = new Map<string, {value?:Local; listeners:Set<()=>void>; stop?:()=>void}>();
    return (account:string) => ({
        get:()=>entries.get(account)?.value,
        watch(listener:()=>void) {
            if (!cards?.watchPhoto || !owner) return ()=>{};
            let entry = entries.get(account);
            if (!entry) {
                entry = {listeners:new Set()};
                entries.set(account,entry);
                const send = (value:Local)=>{
                    if (entries.get(account)!==entry) {if(value.url) URL.revokeObjectURL(value.url);return;}
                    if(entry?.value?.url) URL.revokeObjectURL(entry.value.url);
                    entry!.value=value;
                    entry!.listeners.forEach(fn=>fn());
                };
                entry.stop=cards.watchPhoto(owner,account,([revision,data]:PhotoRecord)=>{
                    send({revision:BigInt(revision),url:objectUrl(data)});
                },err=>send({...empty,error:why(err)}));
            }
            entry.listeners.add(listener);
            return ()=>{
                entry.listeners.delete(listener);
                if(!entry.listeners.size) {
                    entries.delete(account);
                    entry.stop?.();
                    if(entry.value?.url) URL.revokeObjectURL(entry.value.url);
                }
            };
        },
    });
}
const Context=createContext({api:undefined as Cards|undefined, owner:"", preview:false,store:photos(undefined,"")});
export function PhotoBook({api,owner,preview,children}:{api?:Cards;owner:string;preview:boolean;children:ReactNode}) {
    const ctx=useMemo(()=>({api,owner,preview,store:photos(api,owner)}),[api,owner,preview]);
    return <Context.Provider value={ctx}>{children}</Context.Provider>;
}
function usePhoto(account:string) {
    const {store}=useContext(Context);
    const channel=useMemo(()=>store(account),[account,store]);
    return useSyncExternalStore(channel.watch,channel.get,()=>undefined);
}

export function PhotoPreference(){
    const {api,owner}=useContext(Context);
    const preference=usePhoto("");
    const robot=preference?.revision===1n;
    const [busy,setBusy]=useState(false);
    const [error,setError]=useState("");
    if (!api?.photo) return null;
    return <><button className="photo-preference" type="button" role="switch" aria-checked={robot}
        disabled={!preference || busy} data-testid="prefer-robot" onClick={async()=>{
            setBusy(true);setError("");
            try {await api.photo!(owner,"",0n,robot?4:3);}
            catch(e) {setError(why(e));}
            finally { setBusy(false); }
        }}>
        <span>Prefer Robohash<small>Use robots before public photos. Your private photos always come first.</small></span>
        <span aria-hidden="true" className="coin-toggle" />
    </button>{(error||preference?.error) && <p role="alert">{error||preference?.error}</p>}</>;
}

type Side="private"|"public"|"robot";
const labels={private:"Private photo",public:"Public photo",robot:"Robohash"};
/** Prefer a private mark even when the public image was deliberately copied.
 * A new card, account or picture always opens on the preferred side. */
export function sides(local:boolean,published:boolean,robot:boolean):[Side,Side?] {
    if (local) return ["private",published?"public":"robot"];
    if (published) return robot?["robot","public"]:["public","robot"];
    return ["robot"];
}
export function AccountCoin({contact,size,detail=false,edit,photo,reviewChange,dismiss}:{
    contact:Person;size:number;detail?:boolean;edit?:()=>void;photo?:string;reviewChange?:boolean;dismiss?:()=>void;
}) {
    const {api,owner,preview}=useContext(Context);
    const local=usePhoto(contact.account);
    const preference=usePhoto("");
    const [hover,setHover]=useState(false);
    const [turned,setTurned]=useState(false);
    const [failed,setFailed]=useState("");
    const [problem,setProblem]=useState("");
    const [review,setReview]=useState<{url:string;data:Uint8Array;rev:bigint;source:string;account:string}>();
    const [working,setWorking]=useState(false);
    const coin=useRef<HTMLDivElement>(null);
    const generation=useRef(0);
    useEffect(()=>()=>{++generation.current;},[contact.account,local?.revision,photo,contact.avatar]);
    useEffect(()=>()=>{if(review) URL.revokeObjectURL(review.url);},[review]);
    const publicUrl=source(contact,photo);
    const available=!api?.watchPhoto || (!!preference && !preference.error && !!local && !local.error);
    const [front,back]=sides(!!local?.url,available && !!publicUrl && failed!==publicUrl,preference?.revision===1n);
    const flipped=!!back && (turned || hover);
    useEffect(()=>{setHover(false);setTurned(false);},[contact.account,local?.url,front,back,publicUrl]);
    async function promote(){
        // Snapshot the actual displayed pixels once. Never download a new
        // image after the user decides which face they recognise.
        const img=coin.current?.querySelector<HTMLImageElement>('img[data-testid="picture"]');
        setProblem("");
        if (!local || !img?.complete || !img.naturalWidth || img.getAttribute("src")!==publicUrl ||
            (!preview && img.dataset.veilStatus!=="pass")) {
            setProblem("The public photo must finish loading and pass its image check first.");
            return;
        }
        const id=++generation.current;
        setWorking(true);
        try {
            const pixels=await createImageBitmap(img);
            try {
                const jpeg=await portrait(pixels,centered,65536);
                const data=new Uint8Array(await jpeg.arrayBuffer());
                if(id===generation.current) setReview({url:URL.createObjectURL(jpeg),data,rev:local.revision,source:publicUrl,account:contact.account});
            } finally {pixels.close();}
        } catch {setProblem("This photo couldn’t be copied. Choose a photo from this device.");}
        finally {setWorking(false);}
    }
    async function keep(){
        if(!review || !api?.photo || working) return;
        setWorking(true);
        try {
            await api.photo(owner,review.account,review.rev,1,review.data);
            setReview(undefined);dismiss?.();
        } catch(e) {setProblem(why(e));}
        finally {setWorking(false);}
    }
    const render=(which:Side)=><Face contact={contact} size={reviewChange?82:size} privatePhoto={which==="private"}
        onBroken={which==="public"?()=>setFailed(publicUrl):undefined}
        photo={which==="private"?local?.url:which==="public"?photo:""} />;
    const active=flipped && back?back:front;
    const picture=<span className="coin-wrap" style={{width:size,height:size}} data-face={active} data-testid="account-coin">
        <span className="coin-spin" data-flip={flipped}>
            <span className="coin-front">{render(front)}</span>
            {detail && back && <span className="coin-back">{render(back)}</span>}
        </span>
    </span>;
    if(!detail) return picture;
    return <div className="coin-control" ref={coin}>
        {reviewChange && <section className="coin-copy" aria-label="Compare photos" data-testid="compare-photos">
            <strong>Review @{contact.account}’s card</strong>
            <div className="photo-pair">
                <div>{render(local?.url?"private":"robot")}<small>{local?.url?"Your photo":"Robohash"}</small></div>
                <div>{render(publicUrl && failed!==publicUrl?"public":"robot")}<small>Public profile</small></div>
            </div>
            <button type="button" onClick={dismiss}>Keep mine</button>
        </section>}
        {reviewChange?null:back?<button type="button" className="coin-button" aria-pressed={turned}
            aria-label={`${labels[active]} for @${contact.account}. Flip to ${labels[flipped?front:back]}`}
            onPointerEnter={event=>{if(event.pointerType==="mouse") setHover(true);}}
            onPointerLeave={()=>setHover(false)}
            onBlur={()=>setHover(false)}
            onClick={()=>{setTurned(!turned);setHover(false);}}>{picture}</button>
            :edit?<button type="button" data-testid="edit-photo" aria-label="Edit public photo" onClick={edit}>{picture}</button>:picture}
        {!reviewChange && back && <span className="coin-label" aria-live="polite">{labels[active]} · Flip</span>}
        {local?.error && <small role="status">Private photo unavailable</small>}
        {api?.photo && available && publicUrl && failed!==publicUrl && (
            review && review.account===contact.account && review.source===publicUrl && review.rev===local?.revision?
            <div className="coin-copy" role="group" aria-label="Save a private copy">
                <Face contact={contact} size={64} photo={review.url} />
                <strong>Use this photo for @{contact.account}?</strong>
                <small>{local?.url?"This replaces your private photo. ":""}The copy stays on this device and won’t change when the public photo changes.</small>
                <div><button type="button" disabled={working} onClick={()=>{setProblem("");setReview(undefined);}}>Cancel</button>
                    <button type="button" data-testid="confirm-copy" disabled={working} onClick={keep}>Save private copy</button></div>
            </div>:
            <button type="button" className="public-photo-link" data-testid="promote-photo" disabled={working} onClick={promote}>
                Use public photo as my private photo
            </button>)}
        {problem && <small role="alert">{problem}</small>}
        {edit && <button className="public-photo-link" type="button" onClick={edit} data-testid={back?"edit-photo":"change-public-photo"}>
            {publicUrl?"Change public photo":"Add public photo"}
        </button>}
    </div>;
}

// Reuse the cropper, but the only write path here is the private card ABI.
export function LocalPhoto({account,back}:{account:string;back:()=>void}){
    const {api,owner,preview}=useContext(Context);
    const url=useRef("");
    const editor=useMemo<ProfileEditor>(()=>({
        preview,
        async read(){
            const [rev,data]=await api!.photo!(owner,account,0n,0);
            if(url.current) URL.revokeObjectURL(url.current);
            url.current=objectUrl(data);
            return {displayName:"",bio:"",avatar:url.current,token:String(rev),provider:""};
        },
        async save({picture,image,token}){
            if(!picture) throw Error("Choose a private photo.");
            await api!.photo!(owner,account,BigInt(token),picture,image);
            return "";
        },
    }),[api,owner,account,preview]);
    useEffect(()=>()=>{if(url.current) URL.revokeObjectURL(url.current);},[editor]);
    return <EditProfile local owner={account} editor={editor} cancel={back} saved={back}/>;
}
