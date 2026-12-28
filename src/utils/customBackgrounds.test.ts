import { describe, expect, it } from "vitest";
import { isGifSignature, optimizeImageFile } from "./customBackgrounds";

describe("customBackgrounds GIF handling", () => {
  it("detects GIF87a and GIF89a magic bytes", () => {
    expect(isGifSignature(new Uint8Array([0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01]))).toBe(true);
    expect(isGifSignature(new Uint8Array([0x47, 0x49, 0x46, 0x38, 0x37, 0x61, 0x01]))).toBe(true);
    expect(isGifSignature(new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a]))).toBe(false);
  });

  it("passes GIF > 6 MB through as an in-memory image/gif Blob even with empty MIME", async () => {
    const size = 7 * 1024 * 1024;
    const data = new Uint8Array(size);
    data.set([0x47, 0x49, 0x46, 0x38, 0x39, 0x61]);
    const file = new File([data], "anim.gif", { type: "" });
    const result = await optimizeImageFile(file);
    expect(result.mime).toBe("image/gif");
    expect(result.blob.type).toBe("image/gif");
    expect(result.blob.size).toBe(size);
    expect(result.blob).not.toBe(file);
  });

  it("detects GIF by magic bytes when both MIME and extension are misleading", async () => {
    const data = new Uint8Array([0x47, 0x49, 0x46, 0x38, 0x39, 0x61, 0x01, 0x00]);
    const file = new File([data], "upload.bin", { type: "application/octet-stream" });
    const result = await optimizeImageFile(file);
    expect(result.mime).toBe("image/gif");
    expect(result.blob.size).toBe(data.byteLength);
  });

  it("rejects GIFs larger than 20 MB with a clear error instead of hanging on canvas", async () => {
    const data = new Uint8Array(21 * 1024 * 1024);
    data.set([0x47, 0x49, 0x46, 0x38, 0x39, 0x61]);
    const file = new File([data], "huge.gif", { type: "image/gif" });
    await expect(optimizeImageFile(file)).rejects.toThrow("20 MB");
  });
});
