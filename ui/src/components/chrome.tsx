import type { ReactNode } from "react";
import { DialogClose, DialogTitle } from "../../shared/shadcn/ui/dialog";
import { ChevronRightIcon } from "../../vendor/lucide-react.js";

export function Toolbar({title, back, cancel, action}: {
    title:string; back?:()=>void; cancel?:()=>void; action?:ReactNode;
}) {
    return <div className="card-toolbar">
        {cancel ? <button type="button" onClick={cancel}>Cancel</button> :
          back ? <button type="button" onClick={back}><ChevronRightIcon />Back</button> :
          <DialogClose type="button" aria-label="Back to contacts"><ChevronRightIcon />Contacts</DialogClose>}
        <DialogTitle>{title}</DialogTitle>
        <div>{action}</div>
    </div>;
}
export function Row({action,children,id,danger}: {action:()=>void;children:ReactNode;id?:string;danger?:boolean}) {
    return <button type="button" className={"card-link"+(danger ? " danger" : "")} onClick={action} data-testid={id}>
        <span>{children}</span><ChevronRightIcon size={17} aria-hidden="true" />
    </button>;
}
export function SearchIcon() {
    return <svg width="19" height="19" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2"
        strokeLinecap="round" aria-hidden="true"><circle cx="10" cy="10" r="7"/><path d="M15 15l6 6"/></svg>;
}
