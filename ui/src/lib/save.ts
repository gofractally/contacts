/** Downloads only the file that the user asked Contacts to export. */
export const saveAs = (name: string, data: string | Uint8Array, type = "application/json") => {
    const url = URL.createObjectURL(new Blob([typeof data === "string" ? data : data.slice()], { type }));
    const link = document.createElement("a");
    link.href = url;
    link.download = name;
    document.body.append(link);
    link.click();
    link.remove();
    requestAnimationFrame(() => URL.revokeObjectURL(url));
};
