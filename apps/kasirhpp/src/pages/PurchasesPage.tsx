import { Receipt } from "lucide-react";
import ModulePlaceholder from "../components/ModulePlaceholder";

export default function PurchasesPage() {
  return (
    <ModulePlaceholder
      icon={Receipt}
      title="Belanja & Biaya"
      description="Nota belanja bahan dan biaya operasional harian."
      milestone="M3 — Belanja & Biaya"
    />
  );
}
