import React, { useMemo, useState } from "react";
import { ArrowDown, ArrowUp, ArrowUpDown, Loader2 } from "lucide-react";

export interface ReportColumn<T> {
  key: string;
  header: string;
  align?: "left" | "right" | "center";
  sortValue?: (row: T) => string | number;
  render: (row: T) => React.ReactNode;
  className?: string;
}

interface ReportDataTableProps<T> {
  columns: ReportColumn<T>[];
  data: T[];
  rowKey: (row: T, index: number) => string | number;
  isLoading?: boolean;
  emptyMessage?: string;
  onRowClick?: (row: T) => void;
  expandedRowKey?: string | number | null;
  renderExpanded?: (row: T) => React.ReactNode;
}

export function ReportDataTable<T>({
  columns,
  data,
  rowKey,
  isLoading = false,
  emptyMessage = "Tidak ada data yang cocok dengan filter.",
  onRowClick,
  expandedRowKey,
  renderExpanded,
}: ReportDataTableProps<T>) {
  const [sortKey, setSortKey] = useState<string | null>(null);
  const [sortDir, setSortDir] = useState<"asc" | "desc">("asc");

  const sortedData = useMemo(() => {
    if (!sortKey) return data;
    const col = columns.find((c) => c.key === sortKey);
    if (!col?.sortValue) return data;
    const getter = col.sortValue;
    return [...data].sort((a, b) => {
      const va = getter(a);
      const vb = getter(b);
      let cmp = 0;
      if (typeof va === "number" && typeof vb === "number") {
        cmp = va - vb;
      } else {
        cmp = String(va).localeCompare(String(vb), "id-ID");
      }
      return sortDir === "asc" ? cmp : -cmp;
    });
  }, [columns, data, sortDir, sortKey]);

  const handleSort = (col: ReportColumn<T>) => {
    if (!col.sortValue) return;
    if (sortKey === col.key) {
      setSortDir((d) => (d === "asc" ? "desc" : "asc"));
    } else {
      setSortKey(col.key);
      setSortDir("asc");
    }
  };

  if (isLoading) {
    return (
      <div className="p-12 rounded-2xl bg-slate-900 border border-slate-800 flex items-center justify-center gap-3 text-slate-400 text-sm">
        <Loader2 className="w-5 h-5 animate-spin text-indigo-400" />
        Memuat data laporan...
      </div>
    );
  }

  return (
    <div className="rounded-2xl bg-slate-900 border border-slate-800 overflow-hidden">
      <div className="overflow-x-auto">
        <table className="w-full text-left border-collapse">
          <thead>
            <tr className="bg-slate-950/70 border-b border-slate-800 text-[11px] font-semibold uppercase tracking-wider text-slate-400">
              {columns.map((col) => {
                const alignCls =
                  col.align === "right"
                    ? "text-right"
                    : col.align === "center"
                    ? "text-center"
                    : "text-left";
                const sortable = Boolean(col.sortValue);
                return (
                  <th
                    key={col.key}
                    onClick={() => handleSort(col)}
                    className={`px-4 py-3 whitespace-nowrap ${alignCls} ${
                      sortable
                        ? "cursor-pointer select-none hover:text-white transition"
                        : ""
                    }`}
                  >
                    <span className="inline-flex items-center gap-1">
                      {col.header}
                      {sortable &&
                        (sortKey === col.key ? (
                          sortDir === "asc" ? (
                            <ArrowUp className="w-3 h-3 text-indigo-400" />
                          ) : (
                            <ArrowDown className="w-3 h-3 text-indigo-400" />
                          )
                        ) : (
                          <ArrowUpDown className="w-3 h-3 opacity-40" />
                        ))}
                    </span>
                  </th>
                );
              })}
            </tr>
          </thead>
          <tbody className="divide-y divide-slate-800/70 text-xs">
            {sortedData.length === 0 ? (
              <tr>
                <td
                  colSpan={columns.length}
                  className="px-4 py-10 text-center text-slate-500"
                >
                  {emptyMessage}
                </td>
              </tr>
            ) : (
              sortedData.map((row, idx) => {
                const key = rowKey(row, idx);
                const isExpanded =
                  expandedRowKey !== undefined &&
                  expandedRowKey !== null &&
                  expandedRowKey === key;
                return (
                  <React.Fragment key={key}>
                    <tr
                      onClick={() => onRowClick?.(row)}
                      className={`hover:bg-slate-800/40 transition ${
                        onRowClick ? "cursor-pointer" : ""
                      } ${isExpanded ? "bg-slate-800/50" : ""}`}
                    >
                      {columns.map((col) => {
                        const alignCls =
                          col.align === "right"
                            ? "text-right"
                            : col.align === "center"
                            ? "text-center"
                            : "text-left";
                        return (
                          <td
                            key={col.key}
                            className={`px-4 py-3 text-slate-200 ${alignCls} ${
                              col.className ?? ""
                            }`}
                          >
                            {col.render(row)}
                          </td>
                        );
                      })}
                    </tr>
                    {isExpanded && renderExpanded && (
                      <tr className="bg-slate-950/70">
                        <td colSpan={columns.length} className="px-4 py-4">
                          {renderExpanded(row)}
                        </td>
                      </tr>
                    )}
                  </React.Fragment>
                );
              })
            )}
          </tbody>
        </table>
      </div>
    </div>
  );
}
