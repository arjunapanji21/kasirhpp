// Product photo processing (M9, Task B): the picker is a plain WebView
// <input type="file" accept="image/*"> — no new plugin, because
// tauri-plugin-dialog / tauri-plugin-fs are not in the offline cargo
// cache. The file is downscaled on a canvas (max 512px, JPEG 0.8)
// before upload, so the stored file stays small and the database keeps
// only a file name. The camera variant uses the same input with
// capture="environment". What is NOT verified here: the picker itself
// on a real phone (no Android device on this machine) — the gallery /
// camera input and the canvas downscale in the Android WebView still
// need Arjuna's device screenshots as verification.
export const MAX_PHOTO_DIMENSION = 512;
export const PHOTO_JPEG_QUALITY = 0.8;

export interface ProcessedPhoto {
  mimeType: string;
  /** Base64 of the downscaled JPEG, without any data-URL prefix. */
  base64: string;
  /** Local data URL for an immediate preview, before the upload. */
  previewUrl: string;
}

function readAsDataUrl(blob: Blob): Promise<string> {
  return new Promise((resolve, reject) => {
    const reader = new FileReader();
    reader.onload = () => resolve(String(reader.result));
    reader.onerror = () => reject(new Error("Tidak dapat membaca gambar."));
    reader.readAsDataURL(blob);
  });
}

export async function processProductPhoto(file: File): Promise<ProcessedPhoto> {
  if (!file.type.startsWith("image/")) {
    throw new Error("File yang dipilih bukan gambar.");
  }
  const bitmap = await createImageBitmap(file);
  try {
    const scale = Math.min(
      1,
      MAX_PHOTO_DIMENSION / Math.max(bitmap.width, bitmap.height),
    );
    const width = Math.max(1, Math.round(bitmap.width * scale));
    const height = Math.max(1, Math.round(bitmap.height * scale));
    const canvas = document.createElement("canvas");
    canvas.width = width;
    canvas.height = height;
    const ctx = canvas.getContext("2d");
    if (!ctx) {
      throw new Error("Tidak dapat memproses gambar di perangkat ini.");
    }
    ctx.drawImage(bitmap, 0, 0, width, height);
    const blob = await new Promise<Blob | null>((resolve) =>
      canvas.toBlob(resolve, "image/jpeg", PHOTO_JPEG_QUALITY),
    );
    if (!blob) {
      throw new Error("Tidak dapat memproses gambar di perangkat ini.");
    }
    const dataUrl = await readAsDataUrl(blob);
    const base64 = dataUrl.split(",", 2)[1] ?? "";
    if (!base64) {
      throw new Error("Tidak dapat membaca gambar.");
    }
    return { mimeType: "image/jpeg", base64, previewUrl: dataUrl };
  } finally {
    bitmap.close();
  }
}
