import React, { useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  AlertTriangle,
  Ban,
  History,
  Printer,
  Search,
  X,
} from "lucide-react";
import { api } from "../../lib/tauri";
import type { SaleDetail, SaleSummary } from "../../types/pos";
import { formatCurrency } from "./money";

interface SalesHistoryModalProps {
  isOpen: boolean;
  onClose: () => void;
  onOpenReceipt: (saleId: string, invoiceNumber: string, text: string) => void;
  currencyCode?: string;
  canVoid?: boolean;
}

export const SalesHistoryModal: React.FC<SalesHistoryModalProps> = ({
  isOpen,
  onClose,
  onOpenReceipt,
  currencyCode = "IDR",
  canVoid = true,
}) => {
  const fmtMoney = (val: number) => formatCurrency(val, currencyCode);
  const queryClient = useQueryClient();
  const [search, setSearch] = useState("");
  const [statusFilter, setStatusFilter] = useState("ALL");
  const [selectedSaleId, setSelectedSaleId] = useState<string | null>(null);
  const [voidReason, setVoidReason] = useState("");
  const [showVoidBox, setShowVoidBox] = useState(false);
  const [voidError, setVoidError] = useState<string | null>(null);

  const { data: sales = [], isLoading } = useQuery<SaleSummary[]>({
    queryKey: ["pos-sales", search, statusFilter],
    queryFn: () =>
      api.posSaleList({
        search: search.trim() || null,
        status: statusFilter,
        limit: 100,
      }),
    enabled: isOpen,
  });

  const { data: saleDetail } = useQuery<SaleDetail>({
    queryKey: ["pos-sale-detail", selectedSaleId],
    queryFn: () => api.posSaleGet(selectedSaleId!),
    enabled: isOpen && !!selectedSaleId,
  });

  const voidMutation = useMutation({
    mutationFn: ({ id, reason }: { id: string; reason: string }) =>
      api.posVoidSale(id, reason),
    onSuccess: () => {
      setShowVoidBox(false);
      setVoidReason("");
      setVoidError(null);
      queryClient.invalidateQueries({ queryKey: ["pos-sales"] });
      queryClient.invalidateQueries({ queryKey: ["pos-sale-detail"] });
      queryClient.invalidateQueries({ queryKey: ["pos-products"] });
      queryClient.invalidateQueries({ queryKey: ["ar-ap-list"] });
      queryClient.invalidateQueries({ queryKey: ["ar-ap-kpis"] });
    },
    onError: (err) => {
      setVoidError(String(err));
    },
  });

  if (!isOpen) return null;

  const handlePrint = async (saleId: string, invoiceNo: string) => {
    try {
      const res = await api.posPrintReceipt(saleId, 80);
      onOpenReceipt(saleId, invoiceNo, res.receipt_text);
    } catch (e) {
      setVoidError(String(e));
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
      <div className="w-full max-w-6xl h-[86vh] rounded-2xl bg-slate-900 border border-slate-800 shadow-2xl overflow-hidden flex flex-col">
        {/* Header */}
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-950/60">
          <div className="flex items-center gap-2.5">
            <div className="p-2 rounded-xl bg-indigo-600/20 text-indigo-400">
              <History className="w-5 h-5" />
            </div>
            <div>
              <h3 className="text-base font-bold text-white">
                Riwayat Transaksi &amp; Void Penjualan
              </h3>
              <p className="text-xs text-slate-400">
                Inspect faktur, cetak ulang struk, atau lakukan void dengan pengembalian stok FIFO
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onClose}
            className="p-1.5 rounded-lg text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        {/* Filter Bar */}
        <div className="px-6 py-3 border-b border-slate-800 flex flex-wrap items-center gap-3 bg-slate-900">
          <div className="relative flex-1 min-w-[220px]">
            <Search className="w-4 h-4 text-slate-400 absolute left-3 top-1/2 -translate-y-1/2" />
            <input
              type="text"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
              placeholder="Cari no. invoice atau nama pelanggan..."
              className="w-full pl-9 pr-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-xs text-white focus:outline-none focus:border-indigo-500"
            />
          </div>
          <div className="flex items-center gap-1 p-1 rounded-xl bg-slate-950 border border-slate-800">
            {["ALL", "COMPLETED", "VOIDED"].map((st) => (
              <button
                key={st}
                type="button"
                onClick={() => setStatusFilter(st)}
                className={`px-3 py-1.5 rounded-lg text-xs font-semibold cursor-pointer ${
                  statusFilter === st
                    ? "bg-indigo-600 text-white"
                    : "text-slate-400 hover:text-white"
                }`}
              >
                {st === "ALL" ? "Semua" : st}
              </button>
            ))}
          </div>
        </div>

        {/* Body Split */}
        <div className="flex-1 grid grid-cols-1 lg:grid-cols-12 overflow-hidden">
          {/* List */}
          <div className="lg:col-span-7 overflow-y-auto border-r border-slate-800 divide-y divide-slate-800/70">
            {isLoading ? (
              <div className="p-8 text-center text-xs text-slate-400">
                Memuat riwayat penjualan...
              </div>
            ) : sales.length === 0 ? (
              <div className="p-8 text-center text-xs text-slate-500">
                Tidak ada transaksi ditemukan.
              </div>
            ) : (
              sales.map((s) => {
                const active = s.id === selectedSaleId;
                return (
                  <div
                    key={s.id}
                    onClick={() => {
                      setSelectedSaleId(s.id);
                      setShowVoidBox(false);
                      setVoidError(null);
                    }}
                    className={`p-4 cursor-pointer transition flex items-center justify-between gap-3 ${
                      active
                        ? "bg-indigo-950/40 border-l-2 border-l-indigo-500"
                        : "hover:bg-slate-800/40"
                    }`}
                  >
                    <div>
                      <div className="flex items-center gap-2">
                        <span className="font-mono font-bold text-xs text-white">
                          {s.invoice_number}
                        </span>
                        <span
                          className={`px-2 py-0.5 rounded-full text-[10px] font-bold ${
                            s.status === "VOIDED"
                              ? "bg-rose-500/20 text-rose-300 border border-rose-500/30"
                              : "bg-emerald-500/20 text-emerald-300 border border-emerald-500/30"
                          }`}
                        >
                          {s.status}
                        </span>
                        <span
                          className={`px-2 py-0.5 rounded-full text-[10px] font-semibold ${
                            s.payment_status === "PAID"
                              ? "bg-slate-800 text-slate-300"
                              : "bg-amber-500/20 text-amber-300 border border-amber-500/30"
                          }`}
                        >
                          {s.payment_status}
                        </span>
                      </div>
                      <div className="text-[11px] text-slate-400 mt-1">
                        {new Date(s.sale_date).toLocaleString("id-ID")} • Kasir:{" "}
                        {s.cashier_username}
                        {s.customer_name ? ` • ${s.customer_name}` : ""}
                      </div>
                    </div>
                    <div className="text-right">
                      <div className="font-bold text-sm text-white font-mono">
                        {fmtMoney(Number(s.grand_total))}
                      </div>
                      <div className="text-[11px] text-slate-500">
                        {s.item_count} item
                      </div>
                    </div>
                  </div>
                );
              })
            )}
          </div>

          {/* Detail Pane */}
          <div className="lg:col-span-5 overflow-y-auto p-5 bg-slate-950/40">
            {!saleDetail ? (
              <div className="h-full flex items-center justify-center text-xs text-slate-500">
                Pilih transaksi di sebelah kiri untuk melihat detail &amp; aksi void.
              </div>
            ) : (
              <div className="space-y-4">
                <div className="flex items-start justify-between gap-2">
                  <div>
                    <div className="font-mono font-bold text-sm text-white">
                      {saleDetail.sale.invoice_number}
                    </div>
                    <div className="text-xs text-slate-400 mt-0.5">
                      {saleDetail.location_name} • Kasir:{" "}
                      {saleDetail.cashier_full_name}
                    </div>
                    {saleDetail.sale.customer_name && (
                      <div className="text-xs text-indigo-300 mt-0.5">
                        Pelanggan: {saleDetail.sale.customer_name}
                        {saleDetail.sale.customer_phone
                          ? ` (${saleDetail.sale.customer_phone})`
                          : ""}
                      </div>
                    )}
                  </div>
                  <button
                    type="button"
                    onClick={() =>
                      handlePrint(
                        saleDetail.sale.id,
                        saleDetail.sale.invoice_number
                      )
                    }
                    className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-white cursor-pointer"
                  >
                    <Printer className="w-3.5 h-3.5 text-indigo-400" />
                    Cetak Struk
                  </button>
                </div>

                {saleDetail.sale.status === "VOIDED" && (
                  <div className="p-3 rounded-xl bg-rose-500/15 border border-rose-500/30 text-xs text-rose-300 space-y-1">
                    <div className="font-bold">Transaksi Telah Di-VOID</div>
                    <div>Alasan: {saleDetail.sale.void_reason}</div>
                  </div>
                )}

                <div className="rounded-xl border border-slate-800 bg-slate-900 overflow-hidden">
                  <div className="px-3 py-2 bg-slate-950 border-b border-slate-800 text-[11px] font-semibold text-slate-400">
                    Item Penjualan
                  </div>
                  <div className="divide-y divide-slate-800/70">
                    {saleDetail.items.map((it) => (
                      <div
                        key={it.id}
                        className="p-3 flex items-center justify-between text-xs"
                      >
                        <div>
                          <div className="font-semibold text-white">
                            {it.product_name}
                          </div>
                          <div className="text-[11px] text-slate-400">
                            {Number(it.qty_input)} {it.unit_symbol} ×{" "}
                            {fmtMoney(Number(it.unit_price))}
                            {Number(it.discount_amount) > 0
                              ? ` (Disc -${fmtMoney(Number(it.discount_amount))})`
                              : ""}
                          </div>
                        </div>
                        <div className="text-right font-mono font-semibold text-slate-200">
                          {fmtMoney(Number(it.subtotal))}
                        </div>
                      </div>
                    ))}
                  </div>
                </div>

                <div className="p-3 rounded-xl border border-slate-800 bg-slate-900 space-y-1.5 text-xs">
                  <div className="flex justify-between text-slate-400">
                    <span>Subtotal</span>
                    <span>{fmtMoney(Number(saleDetail.sale.subtotal))}</span>
                  </div>
                  {Number(saleDetail.sale.discount_amount) > 0 && (
                    <div className="flex justify-between text-amber-400">
                      <span>Diskon Faktur</span>
                      <span>
                        -{fmtMoney(Number(saleDetail.sale.discount_amount))}
                      </span>
                    </div>
                  )}
                  <div className="flex justify-between text-slate-400">
                    <span>PPN</span>
                    <span>{fmtMoney(Number(saleDetail.sale.tax_amount))}</span>
                  </div>
                  <div className="flex justify-between font-bold text-white text-sm pt-1 border-t border-slate-800">
                    <span>Grand Total</span>
                    <span>{fmtMoney(Number(saleDetail.sale.grand_total))}</span>
                  </div>
                  <div className="flex justify-between text-emerald-400">
                    <span>Dibayar ({saleDetail.sale.payment_status})</span>
                    <span>{fmtMoney(Number(saleDetail.sale.paid_amount))}</span>
                  </div>
                  {Number(saleDetail.sale.change_amount) > 0 && (
                    <div className="flex justify-between text-slate-400">
                      <span>Kembalian</span>
                      <span>{fmtMoney(Number(saleDetail.sale.change_amount))}</span>
                    </div>
                  )}
                </div>

                {saleDetail.sale.status === "COMPLETED" && canVoid && (
                  <div className="pt-2">
                    {!showVoidBox ? (
                      <button
                        type="button"
                        onClick={() => {
                          setShowVoidBox(true);
                          setVoidError(null);
                        }}
                        className="w-full py-2.5 rounded-xl bg-rose-600/20 hover:bg-rose-600/30 border border-rose-500/40 text-rose-300 text-xs font-bold flex items-center justify-center gap-2 cursor-pointer"
                      >
                        <Ban className="w-4 h-4" />
                        Void Transaksi &amp; Kembalikan Stok FIFO
                      </button>
                    ) : (
                      <div className="p-4 rounded-xl bg-rose-950/30 border border-rose-500/40 space-y-3">
                        <div className="flex items-center gap-2 text-xs font-bold text-rose-300">
                          <AlertTriangle className="w-4 h-4" />
                          Konfirmasi Void Transaksi
                        </div>
                        <input
                          type="text"
                          value={voidReason}
                          onChange={(e) => setVoidReason(e.target.value)}
                          placeholder="Alasan void wajib diisi..."
                          className="w-full px-3 py-2 rounded-lg bg-slate-950 border border-rose-500/40 text-xs text-white focus:outline-none"
                        />
                        {voidError && (
                          <div className="text-[11px] text-rose-300 bg-rose-500/10 p-2 rounded-lg">
                            {voidError}
                          </div>
                        )}
                        <div className="flex items-center justify-end gap-2">
                          <button
                            type="button"
                            onClick={() => setShowVoidBox(false)}
                            className="px-3 py-1.5 rounded-lg bg-slate-800 text-xs text-slate-300 cursor-pointer"
                          >
                            Batal
                          </button>
                          <button
                            type="button"
                            disabled={voidMutation.isPending}
                            onClick={() => {
                              if (!voidReason.trim()) {
                                setVoidError("Alasan void wajib diisi.");
                                return;
                              }
                              voidMutation.mutate({
                                id: saleDetail.sale.id,
                                reason: voidReason,
                              });
                            }}
                            className="px-4 py-1.5 rounded-lg bg-rose-600 hover:bg-rose-500 text-xs font-bold text-white cursor-pointer"
                          >
                            {voidMutation.isPending
                              ? "Memproses..."
                              : "Konfirmasi Void"}
                          </button>
                        </div>
                      </div>
                    )}
                  </div>
                )}
              </div>
            )}
          </div>
        </div>
      </div>
    </div>
  );
};
