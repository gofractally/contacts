import { Button } from "../../shared/shadcn/ui/button";

/** Nobody is signed in: this sentence, and the client's own sign-in. */
export const SignedOut = ({ onSignIn }: { onSignIn: () => void }) => (
    <div className="mx-auto mt-10 flex w-full max-w-md items-center gap-3 p-6 text-sm" data-testid="signed-out">
        <p>Sign in to see your contacts.</p>
        <Button onClick={onSignIn} data-testid="sign-in">Sign in</Button>
    </div>
);

/** The list is empty (the list's watch says `status.contacts` is 0). */
export const NoContacts = ({
    onAdd,
    onBringIn,
    onPermissions,
}: {
    onAdd: () => void;
    onBringIn: () => void;
    onPermissions: () => void;
}) => (
    <div className="empty-note" data-testid="no-contacts">
        <h2>No contacts yet</h2>
        <p>Your contacts stay private until you choose to share them.</p>
        <button type="button" className="fill" onClick={onAdd} data-testid="add">Add a contact</button>
        <button type="button" onClick={onBringIn} data-testid="bring-in">Import contacts</button>
        <button type="button" onClick={onPermissions}>App permissions</button>
    </div>
);
