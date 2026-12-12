// Product photo thumbnail (M9, Task B). Shows the product's photo when
// it has one, otherwise a clean fallback tile (category icon, no emoji,
// no fake photo). Photos load lazily through product_photo_data and are
// cached per product id for the session, so the POS list does not
// re-fetch the same data URL on every render. A failed load (photo file
// missing on disk) falls back to the tile instead of a broken image.
import { useEffect, useState } from "react";
import { Package } from "lucide-react";
import { productPhotoData } from "../lib/ipc";

const photoCache = new Map<string, string>();

export function useProductPhotoUrl(
  productId: string,
  photoPath: string | null,
): string | null {
  const [url, setUrl] = useState<string | null>(
    () => photoCache.get(productId) ?? null,
  );
  useEffect(() => {
    if (!photoPath) {
      setUrl(null);
      return;
    }
    const cached = photoCache.get(productId);
    if (cached) {
      setUrl(cached);
      return;
    }
    let cancelled = false;
    productPhotoData(productId)
      .then((data) => {
        photoCache.set(productId, data.dataUrl);
        if (!cancelled) setUrl(data.dataUrl);
      })
      .catch(() => {
        if (!cancelled) setUrl(null);
      });
    return () => {
      cancelled = true;
    };
  }, [productId, photoPath]);
  return url;
}

export default function ProductPhoto({
  productId,
  photoPath,
  alt,
  className,
}: {
  productId: string;
  photoPath: string | null;
  alt: string;
  className: string;
}) {
  const url = useProductPhotoUrl(productId, photoPath);
  if (url) {
    return <img src={url} alt={alt} className={`object-cover ${className}`} />;
  }
  return (
    <span
      className={`flex items-center justify-center bg-bg-subtle text-text-secondary ${className}`}
      aria-hidden="true"
    >
      <Package size={20} />
    </span>
  );
}
