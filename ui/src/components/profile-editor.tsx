import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { ProfileEditor, PublicProfile } from "../lib/profile";
import { centered, drawPortrait, encodePortrait, openPortrait, pan, type Crop } from "../lib/portrait";
import { why } from "../lib/words";
import { usePicture } from "../hooks/use-picture";
import { Face } from "./face";
import { Toolbar } from "./chrome";
import "./profile-editor.css";

type Props = {
    owner:string; editor:ProfileEditor; cancel:()=>void; saved:()=>void;
    local?:boolean;
};
const portraitSize = 148;
const count=(value:string)=>Array.from(value).length;

// Draft words and the selected pixels are deliberately confined to this
// editor. Only pressing Publish passes a cropped JPEG to the client plugin.
export function EditProfile({owner,editor,cancel,saved,local=false}:Props) {
    const [original,setOriginal]=useState<PublicProfile>();
    const [name,setName]=useState("");
    const [bio,setBio]=useState("");
    const [loading,setLoading]=useState(false);
    const [attempt,setAttempt]=useState(0);
    const [problem,setProblem]=useState("");
    const [saving,setSaving]=useState(false);
    const [decoding,setDecoding]=useState(false);
    const [image,setImage]=useState<ImageBitmap>();
    const [remove,setRemove]=useState(false);
    const [crop,setCrop]=useState(centered);
    const preview=useRef<HTMLCanvasElement>(null);
    const rim=usePicture(local || !image ? "" : owner, portraitSize, "rings");
    const picker=useRef<HTMLInputElement>(null);
    const mounted=useRef(false);
    const choosing=useRef(0);
    const drag=useRef<{x:number;y:number;start:Crop}|undefined>(undefined);
    const [provider,setProvider] = useState("");
    useEffect(()=>{
        mounted.current=true;
        return ()=>{ mounted.current=false; ++choosing.current; };
    },[]);
    useEffect(()=>{
        let closed=false;
        setOriginal(undefined);

        setProblem("");
        setLoading(true);
        // The initial contact LiveQuery may still lack profile information.
        // Only populate an editable form from a confirmed owner snapshot.
        editor.read(owner).then(profile=>{
            if (closed) return;
            setOriginal(profile);
            setName(profile.displayName);
            setBio(profile.bio);
            setProvider(profile.provider);
        },e=>{ if (!closed) setProblem(why(e)); }).finally(()=>{ if (!closed) setLoading(false); });
        return ()=>{closed=true;};
    },[owner,editor,attempt]);
    useEffect(()=>()=>image?.close(),[image]);
    // Draw before paint. A slider change should never allocate a new photo URL,
    // queue a moderation job, or show a previous crop while a JPEG is encoding.
    useLayoutEffect(()=>{
        if (!image || !preview.current) return;
        try {
            drawPortrait(preview.current,image,crop);
        } catch (error) {
            setProblem(why(error));
            setImage(undefined);
        }
    },[image,crop,original]);

    async function choose(file?: File) {
        if (!file || saving) return;
        const id=++choosing.current;
        setDecoding(true);
        setProblem("");
        try {
            const bitmap=await openPortrait(file);
            if (id!==choosing.current) {bitmap.close();return;}
            setCrop(centered); setImage(bitmap); setRemove(false);
        } catch(e) {
            if (id===choosing.current) setProblem(why(e));
        } finally { if(id===choosing.current)setDecoding(false); }
    }
    const changeWords=!!original && (name!==original.displayName || bio!==original.bio);
    const changeProvider=!!original && provider!==original.provider;
    const changed=changeWords || changeProvider || !!image || remove;
    const valid=count(name)<=50 && count(bio)<=300 && provider.length<=128;
    const busy = saving || decoding;
    const canSave=original && changed && valid && !busy;
    async function publish(){
        if (!original || !canSave) return;
        setSaving(true);setProblem("");
        try {
            let bytes=new Uint8Array();
            if (image) {
                if (!preview.current) throw Error("Couldn’t prepare this photo.");
                const jpeg=await encodePortrait(preview.current,local?65536:102400);
                bytes=new Uint8Array(await jpeg.arrayBuffer());
            }
            if (!mounted.current) return;
            await editor.save({account:owner,change_words:changeWords,display_name:changeWords?name:"",
                bio:changeWords?bio:"",picture:image?1:remove?2:0,image:bytes,token:original.token,
                change_provider:changeProvider,provider:changeProvider?provider:""});
            if (mounted.current) saved();
        } catch(e) {
            if (mounted.current) {setProblem(why(e));setSaving(false);}
        }
    }

    const photo = remove ? "" : local || editor.preview ? original?.avatar : undefined;
    const choosePhoto=()=>picker.current?.click();
    const resetImage=(clear:boolean)=>{
        setImage(undefined);setRemove(clear);setProblem("");setCrop(centered);
    };
    return <form className="book-page profile-editor" data-testid="profile-editor"
        onSubmit={event=>{event.preventDefault();void publish();}}>
        <Toolbar title={local?"Private photo":"Edit my card"} cancel={()=>{if (!saving) cancel();}}
            action={original && <button type="submit" data-testid="save-profile" disabled={!canSave}>
                {saving?"Saving…":local || editor.preview?"Save":"Publish"}</button>} />
        {!original && (loading || !problem) && <p role="status">Opening your profile…</p>}
        {problem && <div className="profile-access group-list">
            <p role="alert">{problem}</p>
            {(!original || /changed|newer|expir|out of date/i.test(problem)) &&
                <button type="button" className="card-link" onClick={()=>{resetImage(false);setAttempt(v=>v+1);}}>
                    {original?"Discard draft and reload":"Try again"}</button>}
        </div>}
        {original && <>
            <section className="portrait-tools" aria-label="Profile photo">
                <input hidden disabled={busy} ref={picker} type="file" data-testid="choose-photo"
                    accept="image/jpeg,image/png,image/webp,image/gif" aria-label="Choose a photo"
                    onChange={e=>{const file=e.target.files?.[0];e.target.value="";void choose(file);}} />
                <button type="button" className="portrait-picker" data-movable={!!image} disabled={busy}
                    aria-label={image?"Move photo with the arrow keys":local?"Choose private photo":"Choose profile photo"}
                    onClick={()=>{if(!image) choosePhoto();}}
                    onPointerDown={e=>{
                        if (busy || !image || !e.isPrimary) return;
                        e.currentTarget.setPointerCapture(e.pointerId);
                        drag.current={x:e.clientX,y:e.clientY,start:crop};
                    }}
                    onPointerMove={e=>{
                        const from=drag.current;
                        if(busy || !image || !from || !e.currentTarget.hasPointerCapture(e.pointerId))return;
                        const side=e.currentTarget.clientWidth;
                        setCrop(pan(image,from.start,(e.clientX-from.x)/side,(e.clientY-from.y)/side));
                    }}
                    onLostPointerCapture={()=>{drag.current=undefined;}}
                    onKeyDown={e=>{
                        if (busy || !image) return;
                        const offset:Record<string,[number,number]>={ArrowLeft:[-.05,0],ArrowRight:[.05,0],ArrowUp:[0,-.05],ArrowDown:[0,.05]};
                        const delta=offset[e.key];
                        if(delta){e.preventDefault();setCrop(pan(image,crop,...delta));}
                    }}>
                    {image ? <span aria-hidden="true" className="person-face" data-testid="draft-portrait"
                        style={{width:portraitSize,height:portraitSize}}>
                        {rim && <img className="account-art" src={rim.src} alt="" />}
                        <canvas ref={preview} width={256} height={256}
                            style={{width:rim?.diameter ?? "100%",height:rim?.diameter ?? "100%",borderRadius:"50%"}} />
                    </span> : <Face contact={{account:owner,avatar:original.avatar}} photo={photo} privatePhoto={local} size={portraitSize} />}
                </button>
                {image && <>
                    <label className="portrait-zoom">Zoom<input type="range" min="1" max="4" step=".05"
                        disabled={busy} value={crop.zoom} onChange={e=>setCrop({...crop,zoom:e.target.valueAsNumber})} /></label>
                    <small>Drag to reposition the photo.</small>
                </>}
                <div className="portrait-actions">
                    <button type="button" disabled={busy} onClick={choosePhoto} data-testid="change-photo">
                        {decoding?"Opening…":(image || original.avatar && !remove)?"Change photo":"Choose photo"}</button>
                    {(image || original.avatar && !remove) && <button type="button" disabled={busy} onClick={()=>resetImage(!!original.avatar)}>{local?"Remove private photo":"Use default"}</button>}
                    {(remove || (image && original.avatar)) && <button type="button" disabled={busy} onClick={()=>resetImage(false)}>Undo</button>}
                </div>
            </section>
            {!local && <section className="group-list profile-fields">
                <label>Display name
                    <input autoComplete="off" disabled={saving} value={name} placeholder={owner} data-testid="profile-name-input"
                        aria-invalid={count(name)>50} onChange={e=>setName(e.target.value)} />
                    {count(name)>40 && <small>{count(name)} of 50</small>}
                </label>
                <label>Bio
                    <textarea disabled={saving} value={bio} rows={3} placeholder="A little about you" data-testid="profile-bio-input"
                        aria-invalid={count(bio)>300} onChange={e=>setBio(e.target.value)} />
                    <small>{count(bio)} of 300</small>
                </label>
                <details className="profile-provider">
                    <summary>Preferred provider</summary>
                    <label>Public server address<input disabled={saving} type="url" autoComplete="off"
                        placeholder="https://node.example" data-testid="profile-provider-input"
                        value={provider} maxLength={128} onChange={event=>setProvider(event.target.value)} /></label>
                    <small>Optional. Enter a server origin without a path.</small>
                </details>
            </section>}
            <p className="fine" data-testid="profile-visibility">{local
                ? (editor.preview ? "Only you see this photo. This sample resets when you reload." : "Only you see this photo. It stays in Contacts on this device.")
                : editor.preview
                ? "This sample profile stays in this tab and resets when you reload."
                : "Your name, bio, photo and preferred provider are public. Publishing records changes on the network. Private details stay on this device."}</p>
        </>}
    </form>;
}
