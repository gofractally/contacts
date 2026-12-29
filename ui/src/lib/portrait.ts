// The user selects a region of a local raster. The contact card receives only its
// 256px square, recompressed without the source file's EXIF or location.
export type Crop = {x:number; y:number; zoom:number};
export const centered:Crop = {x:0.5,y:0.5,zoom:1};
const clamp = (x:number) => Math.max(0,Math.min(1,x));


export async function openPortrait(file: File) {
    if (!file.size || file.size > 16*1024*1024) throw Error("Choose a photo up to 16 MB.");
    if (!/^image\/(png|jpeg|webp|gif)$/i.test(file.type))
        throw Error("Choose a JPEG, PNG, WebP or GIF photo.");
    const bitmap = await createImageBitmap(file).catch(() => {throw Error("That photo couldn’t be opened. Choose another file.");});
    if (!bitmap.width || !bitmap.height || bitmap.width*bitmap.height > 50_000_000) {
        bitmap.close();
        throw Error("Choose a smaller photo.");
    }
    return bitmap;
}

export function square({width,height}: Pick<ImageBitmap,"width"|"height">, crop:Crop) {
    const side = Math.min(width,height)/crop.zoom;
    const x = Math.max(0,Math.min(width-side,crop.x*width-side/2));
    const y = Math.max(0,Math.min(height-side,crop.y*height-side/2));
    return {x,y,side};
}
export function pan(image: ImageBitmap, crop: Crop, dx:number, dy:number):Crop {
    const {x,y,side} = square(image,crop);
    return {x:clamp((x+side*(.5-dx))/image.width), y:clamp((y+side*(.5-dy))/image.height), zoom:crop.zoom};
}
// The same 256px pixels are used in the cropper and for the final JPEG.
// A draft is local to this view. Only saved images enter the plugin.
export function drawPortrait(canvas:HTMLCanvasElement, image:ImageBitmap, crop:Crop) {
    const {x,y,side} = square(image,crop);
    if (canvas.width !== 256) canvas.width = 256;
    if (canvas.height !== 256) canvas.height = 256;
    const ctx = canvas.getContext("2d");
    if (!ctx) throw Error("Couldn’t prepare this photo.");
    ctx.fillStyle = "white";
    ctx.fillRect(0,0,256,256);
    ctx.imageSmoothingQuality = "high";
    ctx.drawImage(image,x,y,side,side,0,0,256,256);
}

export async function encodePortrait(canvas:HTMLCanvasElement, largest=102400):Promise<Blob> {
    for (const quality of [.88,.72,.55,.35]) {
        const result = await new Promise<Blob|null>(resolve => canvas.toBlob(resolve,"image/jpeg",quality));
        if (result && result.size && result.size <= largest && result.type === "image/jpeg") return result;
    }
    throw Error("Couldn’t fit this photo. Try a different one.");
}

export async function portrait(image:ImageBitmap, crop:Crop, largest=102400):Promise<Blob> {
    const canvas=document.createElement("canvas");
    drawPortrait(canvas,image,crop);
    return encodePortrait(canvas,largest);
}
