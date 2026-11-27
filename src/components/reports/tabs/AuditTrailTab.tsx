import React, { useState } from "react";
import { ChevronDown, ChevronRight, FileClock } from "lucide-react";
import type { AuditLogRow, AuditTrailData } from "../../../types/reports";
import { JsonDiffViewer } from "../JsonDiffViewer";
import { ReportDataTable, type ReportColumn } from "../ReportDataTable";
import { formatDateTimeId } from "../formatters";

export const AuditTrailTab: React.FC<{
  data?: AuditTrailData;
  isLoading: boolean;
}> = ({ data, isLoading }) => {
  const [expandedId, setExpandedId] = useState<number | null>(null);

  const cols: ReportColumn<AuditLogRow>[] = [
    {
      key: "expand",
      header: "",
      render: (r) =>
        expandedId === r.id ? (
          <ChevronDown className="w-4 h-4 text-indigo-400" />
        ) : (
          <ChevronRight className="w-4 h-4 text-slate-500" />
        ),
    },
    {
      key: "created_at",
      header: "Waktu",
      sortValue: (r) => r.id,
      render: (r) => <span className="font-mono">{formatDateTimeId(r.created_at)}</span>,
    },
    {
      key: "username",
      header: "User",
      sortValue: (r) => r.username,
      render: (r) => <span className="font-medium text-white">{r.username}</span>,
    },
    {
      key: "action",
      header: "Aksi",
      sortValue: (r) => r.action,
      render: (r) => {
        const act = r.action.toUpperCase();
        const cls = act.includes("VOID") || act.includes("DELETE")
          ? "bg-rose-500/15 text-rose-400 border-rose-500/30"
          : act.includes("UPDATE")
          ? "bg-amber-500/15 text-amber-300 border-amber-500/30"
          : "bg-indigo-500/15 text-indigo-300 border-indigo-500/30";
        return (
          <span className={`px-2 py-0.5 rounded-full border text-[10px] font-bold ${cls}`}>
            {r.action}
          </span>
        );
      },
    },
    {
      key: "entity_name",
      header: "Entitas / Modul",
      sortValue: (r) => r.entity_name,
      render: (r) => <span className="font-mono text-slate-300">{r.entity_name}</span>,
    },
    {
      key: "entity_id",
      header: "ID Entitas",
      render: (r) => (
        <span className="font-mono text-[11px] text-slate-400">
          {r.entity_id || "-"}
        </span>
      ),
    },
    {
      key: "diff",
      header: "Payload",
      align: "right",
      render: (r) => (
        <span className="text-[11px] text-indigo-400 font-semibold">
          {expandedId === r.id ? "Tutup Diff" : "Lihat Diff"}
        </span>
      ),
    },
  ];

  return (
    <div className="space-y-3">
      <div className="flex items-center justify-between px-4 py-2.5 rounded-xl bg-slate-900 border border-slate-800 text-xs text-slate-400">
        <span className="flex items-center gap-2">
          <FileClock className="w-4 h-4 text-indigo-400" />
          Menampilkan {data?.items.length ?? 0} dari {data?.total_count ?? 0} catatan audit.
        </span>
        <span className="text-[11px] text-slate-500">
          Klik baris untuk melihat perbandingan JSON (old vs new values)
        </span>
      </div>

      <ReportDataTable
        columns={cols}
        data={data?.items ?? []}
        rowKey={(r) => r.id}
        isLoading={isLoading}
        onRowClick={(r) => setExpandedId((prev) => (prev === r.id ? null : r.id))}
        expandedRowKey={expandedId}
        renderExpanded={(r) => (
          <JsonDiffViewer
            oldValues={r.old_values}
            newValues={r.new_values}
            metadata={r.metadata}
          />
        )}
      />
    </div>
  );
};
