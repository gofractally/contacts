import f0 from "../ui/src/fixtures/contact.answer.bin?bytes";
import f1 from "../ui/src/fixtures/contact.nobody.answer.bin?bytes";
import f2 from "../ui/src/fixtures/contact.none.answer.bin?bytes";
import f3 from "../ui/src/fixtures/contact.request.bin?bytes";
import f4 from "../ui/src/fixtures/list.answer.bin?bytes";
import f5 from "../ui/src/fixtures/list.found.request.bin?bytes";
import f6 from "../ui/src/fixtures/list.more.request.bin?bytes";
import f7 from "../ui/src/fixtures/list.nobody.answer.bin?bytes";
import f8 from "../ui/src/fixtures/list.request.bin?bytes";
import f9 from "../ui/src/fixtures/permissions.answer.bin?bytes";
import f10 from "../ui/src/fixtures/permissions.request.bin?bytes";
import f11 from "../ui/src/fixtures/request.answer.bin?bytes";
import f12 from "../ui/src/fixtures/request.decided.answer.bin?bytes";
import f13 from "../ui/src/fixtures/request.request.bin?bytes";
const fixtures: Record<string, Uint8Array> = {
    "contact.answer": f0,
    "contact.nobody.answer": f1,
    "contact.none.answer": f2,
    "contact.request": f3,
    "list.answer": f4,
    "list.found.request": f5,
    "list.more.request": f6,
    "list.nobody.answer": f7,
    "list.request": f8,
    "permissions.answer": f9,
    "permissions.request": f10,
    "request.answer": f11,
    "request.decided.answer": f12,
    "request.request": f13,
};
export function fixture(name:string) {
    if (!fixtures[name]) throw Error("Missing fixture " + name);
    return fixtures[name].slice();
}
