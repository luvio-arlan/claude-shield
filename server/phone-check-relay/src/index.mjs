import PAGE_HTML from "./page.html";
import { createRelayRuntime } from "./relay.mjs";

const { handler, PhoneCheckRoom } = createRelayRuntime(PAGE_HTML);

export { PhoneCheckRoom };
export default handler;
