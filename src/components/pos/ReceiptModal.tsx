import React, { useState } from "react";
import { CheckCircle2, DoorOpen, Printer, RefreshCw, X } from "lucide-react";
import { api } from "../../lib/tauri";
import { formatCurrency } from "./money";

interface ReceiptModalProps {
  isOpen: boolean;
  onClose: () => void;
  saleId: string | null;
  invoiceNumber: string;
  initialReceiptText: string;
  drawerKicked?: boolean;
  receiptPrinted?: boolean;
  changeAmount?: number;
  grandTotal?: number;
  paymentStatus?: string;
  currencyCode?: string;
  canOpenDrawer?: boolean;
  defaultPaperWidth?: 58 | 80;
}

export const ReceiptModal: React.FC<ReceiptModalProps> = ({
  isOpen,
  onClose,
  saleId,
  invoiceNumber,
  initialReceiptText,
  drawerKicked,
  receiptPrinted,
  changeAmount,
  grandTotal,
  paymentStatus,
  currencyCode = "IDR",
  canOpenDrawer = true,
  defaultPaperWidth = 80,
}) => {
  const fmtMoney = (val: number) => formatCurrency(val, currencyCode);
  const [paperWidth, setPaperWidth] = useState<58 | 80>(defaultPaperWidth);
  const [receiptText, setReceiptText] = useState(initialReceiptText);
  const [statusMsg, setStatusMsg] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);

  React.useEffect(() => {
    setReceiptText(initialReceiptText);
    setPaperWidth(defaultPaperWidth);
    setStatusMsg(null);
  }, [initialReceiptText, isOpen, defaultPaperWidth]);

  if (!isOpen || !saleId) return null;

  const handlePrint = async (width: 58 | 80) => {
    setBusy(true);
    setStatusMsg(null);
    try {
      const res = await api.posPrintReceipt(saleId, width);
      setReceiptText(res.receipt_text);
      setStatusMsg(res.message);
    } catch (e) {
      setStatusMsg(String(e));
    } finally {
      setBusy(false);
    }
  };

  const handleOpenDrawer = async () => {
    setBusy(true);
    try {
      const res = await api.posOpenDrawer("Manual open from receipt modal");
      setStatusMsg(res.message);
    } catch (e) {
      setStatusMsg(String(e));
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
      <div className="w-full max-w-lg rounded-2xl bg-slate-900 border border-slate-800 shadow-2xl overflow-hidden flex flex-col max-h-[92vh]">
        <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-950/60">
          <div className="flex items-center gap-2.5">
            <div className="p-2 rounded-xl bg-emerald-600/20 text-emerald-400">
              <CheckCircle2 className="w-5 h-5" />
            </div>
            <div>
              <h3 className="text-sm font-bold text-white">
                Struk Transaksi • {invoiceNumber}
              </h3>
              <div className="flex items-center gap-2 mt-0.5 text-[11px] text-slate-400">
                {receiptPrinted && (
                  <span className="text-emerald-400">✓ Struk Tercetak</span>
                )}
                {drawerKicked && (
                  <span className="text-indigo-400">• Laci Terbuka (RJ11)</span>
                )}
                {paymentStatus && <span>• Status: {paymentStatus}</span>}
              </div>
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

        <div className="p-6 overflow-y-auto space-y-4">
          {grandTotal !== undefined && changeAmount !== undefined && (
            <div className="grid grid-cols-2 gap-3 p-3 rounded-xl bg-slate-950 border border-slate-800 text-xs">
              <div>
                <span className="text-slate-400">Grand Total</span>
                <div className="text-sm font-bold text-white">
                  {fmtMoney(grandTotal)}
                </div>
              </div>
              <div className="text-right">
                <span className="text-slate-400">Kembalian</span>
                <div className="text-sm font-bold text-emerald-400">
                  {fmtMoney(changeAmount)}
                </div>
              </div>
            </div>
          )}

          <div className="flex items-center justify-between">
            <span className="text-xs font-semibold text-slate-300">
              Pratinjau Thermal ESC/POS
            </span>
            <div className="flex items-center gap-1 p-1 rounded-lg bg-slate-950 border border-slate-800">
              <button
                type="button"
                onClick={() => {
                  setPaperWidth(58);
                  handlePrint(58);
                }}
                className={`px-2.5 py-1 rounded text-[11px] font-semibold cursor-pointer ${
                  paperWidth === 58
                    ? "bg-indigo-600 text-white"
                    : "text-slate-400 hover:text-white"
                }`}
              >
                58mm
              </button>
              <button
                type="button"
                onClick={() => {
                  setPaperWidth(80);
                  handlePrint(80);
                }}
                className={`px-2.5 py-1 rounded text-[11px] font-semibold cursor-pointer ${
                  paperWidth === 80
                    ? "bg-indigo-600 text-white"
                    : "text-slate-400 hover:text-white"
                }`}
              >
                80mm
              </button>
            </div>
          </div>

          <pre className="p-4 rounded-xl bg-white text-slate-900 font-mono text-[11px] leading-relaxed overflow-x-auto shadow-inner border border-slate-300 whitespace-pre">
            {receiptText}
          </pre>

          {statusMsg && (
            <div className="p-2.5 rounded-xl bg-indigo-500/15 border border-indigo-500/30 text-[11px] text-indigo-300">
              {statusMsg}
            </div>
          )}
        </div>

        <div className="flex items-center justify-between px-6 py-4 border-t border-slate-800 bg-slate-950/60">
          <div className="flex items-center gap-2">
            <button
              type="button"
              disabled={busy}
              onClick={() => handlePrint(paperWidth)}
              className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-white cursor-pointer"
            >
              <Printer className="w-4 h-4 text-indigo-400" />
              Cetak Ulang
            </button>
            {canOpenDrawer && (
              <button
                type="button"
                disabled={busy}
                onClick={handleOpenDrawer}
                className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-white cursor-pointer"
              >
                <DoorOpen className="w-4 h-4 text-amber-400" />
                Buka Laci
              </button>
            )}
          </div>
          <button
            type="button"
            onClick={onClose}
            className="flex items-center gap-1.5 px-4 py-2 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-xs font-bold text-white cursor-pointer"
          >
            <RefreshCw className="w-3.5 h-3.5" />
            Transaksi Baru
          </button>
        </div>
      </div>
    </div>
  );
};
