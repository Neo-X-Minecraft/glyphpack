export interface EncodeOptions {
  /** Packet representation. Defaults to "pair". */
  packing?: "pair" | "ans" | "windows" | "utf8" | "utf8-compact";
  /** Defaults to BLAKE3 ("secure"). "fast" appends XXH32, and "none" omits the checksum. */
  integrity?: "none" | "fast" | "secure";
  /** Automatic mask search for pair, ANS and Windows. Defaults to "full". */
  effort?: "fast" | "full";
}

/** Encode the bytes in the given view into an owned GlyphPack packet string. */
export declare function encode(bytes: Uint8Array, options?: EncodeOptions): string;
