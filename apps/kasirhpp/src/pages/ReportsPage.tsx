import { BarChart3 } from "lucide-react";
import ModulePlaceholder from "../components/ModulePlaceholder";

export default function ReportsPage() {
  return (
    <ModulePlaceholder
      icon={BarChart3}
      title="Laporan"
      description="Laba Rugi, Arus Kas, dan Neraca dari jurnal double-entry."
      milestone="M5 — Laporan Keuangan"
    />
  );
}
