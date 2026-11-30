// Public options adapt to the same byte staging and owned string result as Pages.
import { encode as encodePacket } from "../../site/encoder-host.mjs";

const modes = ["none", "fast", "secure"];

export function encodeBytes(api, bytes, { packing = "pair", integrity = "secure", effort = "full" } = {}) {
  if (!ArrayBuffer.isView(bytes) || Object.prototype.toString.call(bytes) !== "[object Uint8Array]")
    throw new TypeError("Expected a Uint8Array");
  if (effort !== "fast" && effort !== "full") throw Error("Unsupported encoder effort");
  return encodePacket(api, bytes, modes.indexOf(integrity), effort === "full", packing);
}
