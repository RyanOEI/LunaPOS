import React from "react";
import type { LucideIcon } from "lucide-react";

export interface KpiCardItem {
  label: string;
  value: string;
  sublabel?: string;
  icon: LucideIcon;
  tone?: "indigo" | "emerald" | "amber" | "rose" | "slate";
  onClick?: () => void;
  active?: boolean;
}

const TONE_MAP: Record<NonNullable<KpiCardItem["tone"]>, string> = {
  indigo: "bg-indigo-500/15 text-indigo-400 border-indigo-500/30",
  emerald: "bg-emerald-500/15 text-emerald-400 border-emerald-500/30",
  amber: "bg-amber-500/15 text-amber-400 border-amber-500/30",
  rose: "bg-rose-500/15 text-rose-400 border-rose-500/30",
  slate: "bg-slate-800 text-slate-300 border-slate-700",
};

export const ReportKpiGrid: React.FC<{
  items: KpiCardItem[];
  columns?: 3 | 4 | 5 | 6;
}> = ({ items, columns = 4 }) => {
  const gridCols =
    columns === 3
      ? "grid-cols-1 md:grid-cols-3"
      : columns === 5
      ? "grid-cols-1 sm:grid-cols-2 lg:grid-cols-5"
      : columns === 6
      ? "grid-cols-2 md:grid-cols-3 xl:grid-cols-6"
      : "grid-cols-1 sm:grid-cols-2 xl:grid-cols-4";

  return (
    <div className={`grid ${gridCols} gap-4`}>
      {items.map((item) => {
        const Icon = item.icon;
        const tone = TONE_MAP[item.tone ?? "indigo"];
        const Wrapper = item.onClick ? "button" : "div";
        return (
          <Wrapper
            key={item.label}
            type={item.onClick ? "button" : undefined}
            onClick={item.onClick}
            className={`p-4 rounded-2xl bg-slate-900 border text-left transition ${
              item.active
                ? "border-indigo-500 ring-1 ring-indigo-500/40"
                : "border-slate-800"
            } ${item.onClick ? "hover:border-slate-700 cursor-pointer" : ""}`}
          >
            <div className="flex items-center justify-between gap-2 mb-2">
              <span className="text-xs font-medium text-slate-400 truncate">
                {item.label}
              </span>
              <span className={`p-1.5 rounded-lg border ${tone}`}>
                <Icon className="w-4 h-4" />
              </span>
            </div>
            <div className="text-lg font-bold text-white font-mono truncate">
              {item.value}
            </div>
            {item.sublabel && (
              <div className="text-[11px] text-slate-500 mt-1 truncate">
                {item.sublabel}
              </div>
            )}
          </Wrapper>
        );
      })}
    </div>
  );
};
