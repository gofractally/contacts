// The test iframe cannot navigate or create browser downloads. Keep routing and records local.
const url = new URL("https://contacts.psibase.example/");
function visit(_data:unknown,_title:string, path:string) { url.href = new URL(path,url).href; }
export const tab = {
    location: url,
    history: {replaceState:visit,pushState:visit},
    addEventListener: globalThis.addEventListener.bind(globalThis),
    removeEventListener: globalThis.removeEventListener.bind(globalThis),
    HTMLInputElement: globalThis.HTMLInputElement,
};
export const AccountMenu = () => null;
const spy = () => {
    const calls: unknown[][] = [];
    return Object.assign((...args:unknown[]) => { calls.push(args); }, { mock: { calls }, mockClear(){ calls.length = 0; } });
};
export const signIn = spy();
export const useConnectAccount = () => ({mutate:signIn});
export const saveAs = spy();
export const made = {plugin: undefined as unknown, opened: [] as string[]};
export const livePlugin = () => made.plugin;
export const clientPlugin = () => undefined;
export const dock = {app:"contacts",ready:Promise.resolve({}),open:(app:string,path:string)=>void made.opened.push(app+path)};
export const invitedBy = async () => ({inviter:"bob"});
type Respond = (url:string, init:{body:string})=>Promise<unknown>;
let answer: Respond | undefined;
export const setResponse = (respond?:Respond) => { answer = respond; };
export const fetch = (...args:Parameters<Respond>) => {
    if (!answer) throw Error("Unexpected request");
    return answer(...args);
};
export const siblingUrl = (_base: unknown, app: string, path: string) =>
    new URL(path, `https://${app}.psibase.example/`).href;
