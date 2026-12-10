import { ShoppingBag } from "lucide-react";
import ModulePlaceholder from "../components/ModulePlaceholder";

export default function PosPage() {
  return (
    <ModulePlaceholder
      icon={ShoppingBag}
      title="POS"
      description="Katalog produk, keranjang, dan pembayaran tunai, QRIS, atau transfer."
      milestone="M4 — POS & Cetak Struk"
    />
  );
}
