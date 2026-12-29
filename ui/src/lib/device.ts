// The Contact Picker is available only to secure, top-level documents.
// Capability discovery never opens it. select() runs in the button's gesture.
export type DeviceContact = {
    name?: string[];
    email?: string[];
    tel?: string[];
    address?: {
        addressLine?: string[];
        city?: string;
        region?: string;
        postalCode?: string;
        country?: string;
        organization?: string;
    }[];
};
type Manager = {
    getProperties?: () => Promise<string[]>;
    select: (properties: string[], options: { multiple: false }) => Promise<DeviceContact[]>;
};
type Context = Pick<Window, "isSecureContext" | "top" | "self"> & {
    navigator: { contacts?: Manager };
};
export type Picker = () => Promise<DeviceContact | undefined>;
export async function devicePicker(context: Context = window as unknown as Context): Promise<Picker | undefined> {
    if (!context.isSecureContext || context.self !== context.top) return;
    const manager = context.navigator.contacts;
    if (!manager || typeof manager.select !== "function") return;
    const supported = manager.getProperties
        ? await manager.getProperties()
        : ["name", "email", "tel"];
    const properties = ["name", "email", "tel", "address"].filter(property => supported.includes(property));
    if (!properties.length) return;
    return async () => {
        const chosen = await manager.select(properties, { multiple: false });
        if (chosen.length > 1) throw Error("Choose one person at a time.");
        return chosen[0];
    };
}
