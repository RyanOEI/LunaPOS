import React, { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { listen } from "@tauri-apps/api/event";
import {
  Barcode,
  DoorOpen,
  History,
  Lock,
  MapPin,
  Printer,
  Search,
  ShoppingCart,
  Sparkles,
  User,
} from "lucide-react";
import {
  invalidatePosCheckout,
} from "../../lib/queryInvalidation";
import { api } from "../../lib/tauri";
import { useAuthStore } from "../../stores/authStore";
import type { StoreSettings } from "../../types/auth";
import type { StorageLocation } from "../../types/master";
import type {
  PosCheckoutResult,
  PosPaymentInput,
  PosProductItem,
  ProductUnitScanResult,
} from "../../types/pos";
import type { SerialScannerStatus } from "../../types/reports";
import { CartTable, type CartItem } from "./CartTable";
import { recomputeLineDiscount } from "./cartLogic";
import { resolvePosShortcut } from "./posShortcuts";
import { PaymentModal } from "./PaymentModal";
import { ReceiptModal } from "./ReceiptModal";
import { SalesHistoryModal } from "./SalesHistoryModal";
import {
  addMoney,
  calcLineGross,
  calcPercentAmount,
  formatCurrency,
  roundMoney,
  roundQty,
  subMoney,
} from "./money";

export const PosTerminal: React.FC = () => {
  const { session, hasPermission } = useAuthStore();
  const canAccessPos = hasPermission("pos.access");
  const canDiscount = hasPermission("pos.discount");
  const canVoid = hasPermission("pos.void");
  const canOpenDrawer = hasPermission("hardware.manage");
  const queryClient = useQueryClient();

  const [selectedLocationId, setSelectedLocationId] = useState<string>("");
  const [searchTerm, setSearchTerm] = useState("");
  const [cart, setCart] = useState<CartItem[]>([]);
  const [selectedLineId, setSelectedLineId] = useState<string | null>(null);

  const [invoiceDiscountMode, setInvoiceDiscountMode] = useState<"RP" | "PCT">(
    "RP"
  );
  const [invoiceDiscountRaw, setInvoiceDiscountRaw] = useState<number>(0);
  const [customerName, setCustomerName] = useState("");
  const [customerPhone, setCustomerPhone] = useState("");
  const [notes, setNotes] = useState("");

  const [toast, setToast] = useState<{
    type: "ok" | "err";
    text: string;
  } | null>(null);

  const [paymentModalOpen, setPaymentModalOpen] = useState(false);
  const [checkoutError, setCheckoutError] = useState<string | null>(null);
  const [historyOpen, setHistoryOpen] = useState(false);
  const [receiptState, setReceiptState] = useState<{
    open: boolean;
    saleId: string | null;
    invoiceNumber: string;
    receiptText: string;
    drawerKicked?: boolean;
    receiptPrinted?: boolean;
    changeAmount?: number;
    grandTotal?: number;
    paymentStatus?: string;
  }>({
    open: false,
    saleId: null,
    invoiceNumber: "",
    receiptText: "",
  });

  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const qtyInputRefs = useRef<Record<string, HTMLInputElement | null>>({});
  const unitSelectRefs = useRef<Record<string, HTMLSelectElement | null>>({});
  const scanBufferRef = useRef<{ chars: string; lastTime: number }>({
    chars: "",
    lastTime: 0,
  });

  const showToast = useCallback((type: "ok" | "err", text: string) => {
    setToast({ type, text });
    window.setTimeout(() => {
      setToast((curr) => (curr?.text === text ? null : curr));
    }, 3500);
  }, []);

  const { data: defaultLoc } = useQuery<StorageLocation>({
    queryKey: ["pos-default-location"],
    queryFn: () => api.posGetDefaultLocation(),
    enabled: canAccessPos,
  });

  const { data: locations = [] } = useQuery<StorageLocation[]>({
    queryKey: ["pos-locations"],
    queryFn: () => api.posListLocations(),
    enabled: canAccessPos,
  });

  const { data: storeConfig } = useQuery<StoreSettings>({
    queryKey: ["pos-store-config"],
    queryFn: () => api.posGetStoreConfig(),
    enabled: canAccessPos,
  });

  const currencyCode = storeConfig?.currency_code || "IDR";
  const fmtMoney = useCallback(
    (val: number) => formatCurrency(val, currencyCode),
    [currencyCode]
  );

  const printerCfg = (storeConfig?.default_printer_config ?? null) as Record<
    string,
    unknown
  > | null;
  const scannerMode =
    typeof printerCfg?.scanner_mode === "string"
      ? printerCfg.scanner_mode.toUpperCase()
      : "HID";
  const scannerPort =
    typeof printerCfg?.scanner_port === "string"
      ? printerCfg.scanner_port
      : "";
  const configuredPaperWidth: 58 | 80 =
    printerCfg?.paper_width === 58 ? 58 : 80;
  const [serialStatus, setSerialStatus] = useState<SerialScannerStatus | null>(
    null
  );
  const handleBarcodeSubmitRef = useRef<(rawCode: string) => Promise<void>>(
    async () => {}
  );

  useEffect(() => {
    if (defaultLoc && !selectedLocationId) {
      setSelectedLocationId(defaultLoc.id);
    }
  }, [defaultLoc, selectedLocationId]);

  const activeLocationId = selectedLocationId || defaultLoc?.id || "";

  const { data: catalogProducts = [], dataUpdatedAt: catalogUpdatedAt } = useQuery<PosProductItem[]>({
    queryKey: ["pos-products", searchTerm, activeLocationId],
    queryFn: () =>
      api.posSearchProducts(
        searchTerm.trim() || null,
        activeLocationId || null
      ),
    enabled: canAccessPos && !!activeLocationId,
  });

  const cartRef = useRef<CartItem[]>(cart);
  cartRef.current = cart;

  const syncMissingCartStock = useCallback(
    async (
      catalog: PosProductItem[],
      locationId: string,
      isCancelled?: () => boolean
    ) => {
      if (!locationId || cartRef.current.length === 0) return;

      const stockByProduct = new Map<string, number>(
        catalog.map((p) => [p.product_id, Number(p.available_qty_base)])
      );

      const missingLines = cartRef.current.filter(
        (line) => !stockByProduct.has(line.product_id)
      );

      if (missingLines.length > 0) {
        const missingIds = Array.from(
          new Set(missingLines.map((c) => c.product_id))
        );
        const exactProducts = await api
          .posGetProductsByIds(missingIds, locationId)
          .catch(() => [] as PosProductItem[]);
        if (isCancelled?.()) return;
        for (const item of exactProducts) {
          stockByProduct.set(item.product_id, Number(item.available_qty_base));
        }
      }

      if (isCancelled?.()) return;
      setCart((prev) => {
        if (prev.length === 0) return prev;
        let changed = false;
        const next = prev.map((line) => {
          const updatedStock = stockByProduct.get(line.product_id);
          if (
            updatedStock !== undefined &&
            updatedStock !== line.available_qty_base
          ) {
            changed = true;
            return { ...line, available_qty_base: updatedStock };
          }
          return line;
        });
        return changed ? next : prev;
      });
    },
    []
  );

  // Sync cart lines' available_qty_base (both in-catalog and filtered/out-of-window items)
  // whenever catalogProducts updates or activeLocationId / canAccessPos changes.
  useEffect(() => {
    if (!canAccessPos || !activeLocationId || cart.length === 0) return;
    let cancelled = false;
    void syncMissingCartStock(
      catalogProducts,
      activeLocationId,
      () => cancelled
    );
    return () => {
      cancelled = true;
    };
  }, [
    catalogProducts,
    catalogUpdatedAt,
    activeLocationId,
    canAccessPos,
    cart.length,
    syncMissingCartStock,
  ]);

  const addScannedUnitToCart = useCallback(
    (scan: ProductUnitScanResult) => {
      setCart((prev) => {
        const existingIdx = prev.findIndex(
          (line) =>
            line.product_id === scan.product_id &&
            line.product_unit_id === scan.product_unit_id
        );
        if (existingIdx >= 0) {
          const updated = [...prev];
          const target = updated[existingIdx];
          const nextQty = roundQty(target.qty_input + 1);
          const freshUnitPrice = Number(scan.selling_price);
          const gross = calcLineGross(nextQty, freshUnitPrice);
          const {
            discount_raw: nextDiscountRaw,
            discount_amount: nextDiscount,
          } = recomputeLineDiscount(
            gross,
            target.discount_mode,
            target.discount_raw
          );
          updated[existingIdx] = {
            ...target,
            base_unit_symbol: scan.base_unit_symbol,
            available_qty_base: Number(scan.available_qty_base),
            units: scan.units,
            unit_symbol: scan.unit_symbol,
            factor_to_base: Number(scan.factor_to_base),
            unit_price: freshUnitPrice,
            qty_input: nextQty,
            discount_raw: nextDiscountRaw,
            discount_amount: nextDiscount,
          };
          setSelectedLineId(target.lineId);
          return updated;
        }

        const newLine: CartItem = {
          lineId: `${scan.product_id}-${Date.now()}-${Math.random()}`,
          product_id: scan.product_id,
          sku: scan.sku,
          product_name: scan.product_name,
          base_unit_symbol: scan.base_unit_symbol,
          available_qty_base: Number(scan.available_qty_base),
          units: scan.units,
          product_unit_id: scan.product_unit_id,
          unit_id: scan.unit_id,
          unit_symbol: scan.unit_symbol,
          factor_to_base: Number(scan.factor_to_base),
          qty_input: 1,
          unit_price: Number(scan.selling_price),
          discount_mode: "RP",
          discount_raw: 0,
          discount_amount: 0,
        };
        setSelectedLineId(newLine.lineId);
        return [...prev, newLine];
      });
    },
    []
  );

  const addCatalogProductToCart = useCallback((prod: PosProductItem) => {
    const activeUnits = prod.units.filter((u) => u.is_active);
    const chosen =
      activeUnits.find((u) => u.is_base_unit) || activeUnits[0];
    if (!chosen) return;

    addScannedUnitToCart({
      product_id: prod.product_id,
      sku: prod.sku,
      product_name: prod.name,
      category_name: prod.category_name,
      base_unit_symbol: prod.base_unit_symbol,
      product_unit_id: chosen.id,
      unit_id: chosen.from_unit_id,
      unit_name: chosen.from_unit_name,
      unit_symbol: chosen.from_unit_symbol,
      factor_to_base: Number(chosen.factor_to_base),
      barcode: chosen.barcode,
      selling_price: Number(chosen.selling_price),
      available_qty_base: Number(prod.available_qty_base),
      units: activeUnits,
    });
  }, [addScannedUnitToCart]);

  const handleBarcodeSubmit = useCallback(
    async (rawCode: string) => {
      const code = rawCode.trim();
      if (!code) return;
      try {
        const res = await api.posScanBarcode(code, activeLocationId || null);
        addScannedUnitToCart(res);
        setSearchTerm("");
        showToast(
          "ok",
          `Ditambahkan: ${res.product_name} (${res.unit_symbol})`
        );
      } catch {
        // Fallback: check exact SKU match in catalog
        const exactSku = catalogProducts.find(
          (p) => p.sku.toLowerCase() === code.toLowerCase()
        );
        if (exactSku) {
          addCatalogProductToCart(exactSku);
          setSearchTerm("");
          showToast("ok", `Ditambahkan via SKU: ${exactSku.name}`);
        } else if (
          searchTerm.trim().length > 0 &&
          catalogProducts.length === 1
        ) {
          addCatalogProductToCart(catalogProducts[0]);
          setSearchTerm("");
          showToast("ok", `Ditambahkan: ${catalogProducts[0].name}`);
        } else {
          showToast("err", `Barcode/SKU "${code}" tidak ditemukan`);
        }
      }
    },
    [
      activeLocationId,
      addCatalogProductToCart,
      addScannedUnitToCart,
      catalogProducts,
      searchTerm,
      showToast,
    ]
  );

  // Totals calculations (aligned with Rust MidpointAwayFromZero)
  const subtotal = useMemo(() => {
    return cart.reduce((acc, item) => {
      const lineGross = calcLineGross(item.qty_input, item.unit_price);
      const lineSub = Math.max(0, subMoney(lineGross, item.discount_amount));
      return addMoney(acc, lineSub);
    }, 0);
  }, [cart]);

  const invoiceDiscountAmount = useMemo(() => {
    const raw = Math.max(0, invoiceDiscountRaw || 0);
    const val =
      invoiceDiscountMode === "PCT"
        ? calcPercentAmount(subtotal, Math.min(100, raw))
        : roundMoney(raw);
    return Math.min(subtotal, val);
  }, [invoiceDiscountMode, invoiceDiscountRaw, subtotal]);

  const taxRatePercent = Number(storeConfig?.tax_rate_percent ?? 11);
  const netSubtotal = Math.max(0, subMoney(subtotal, invoiceDiscountAmount));
  const taxAmount = calcPercentAmount(netSubtotal, taxRatePercent);
  const grandTotal = addMoney(netSubtotal, taxAmount);

  const checkoutMutation = useMutation({
    mutationFn: (payload: {
      customerName: string;
      customerPhone: string;
      dueDate: string | null;
      notes: string;
      payments: PosPaymentInput[];
    }) =>
      api.posCheckout({
        location_id: activeLocationId,
        customer_name: payload.customerName.trim() || null,
        customer_phone: payload.customerPhone.trim() || null,
        invoice_discount: invoiceDiscountAmount,
        due_date: payload.dueDate,
        notes: payload.notes.trim() || null,
        items: cart.map((c) => ({
          product_id: c.product_id,
          product_unit_id: c.product_unit_id,
          unit_id: c.unit_id,
          qty_input: roundQty(c.qty_input),
          unit_price: c.unit_price,
          discount_amount: c.discount_amount,
        })),
        payments: payload.payments,
      }),
    onSuccess: async (res: PosCheckoutResult) => {
      setPaymentModalOpen(false);
      setCheckoutError(null);
      setCart([]);
      setSelectedLineId(null);
      setInvoiceDiscountRaw(0);
      setCustomerName("");
      setCustomerPhone("");
      setNotes("");

      setReceiptState({
        open: true,
        saleId: res.sale_id,
        invoiceNumber: res.invoice_number,
        receiptText: res.receipt_text,
        drawerKicked: res.drawer_kicked,
        receiptPrinted: res.receipt_printed,
        changeAmount: Number(res.change_amount),
        grandTotal: Number(res.grand_total),
        paymentStatus: res.payment_status,
      });

      await invalidatePosCheckout(queryClient);
    },
    onError: (err) => {
      setCheckoutError(String(err));
      void queryClient.invalidateQueries({ queryKey: ["pos-products"] });
      if (activeLocationId) {
        void syncMissingCartStock([], activeLocationId);
      }
    },
  });

  const handleOpenDrawer = useCallback(async () => {
    if (!canOpenDrawer) {
      showToast(
        "err",
        "Akses ditolak: membuka laci kasir memerlukan izin hardware.manage"
      );
      return;
    }
    try {
      const res = await api.posOpenDrawer("Shortcut F9 / Manual");
      showToast("ok", res.message);
    } catch (e) {
      showToast("err", String(e));
    }
  }, [canOpenDrawer, showToast]);

  const handleReprintLast = useCallback(async () => {
    try {
      const last = await api.posGetLastSale();
      const printed = await api.posPrintReceipt(last.sale.id, null);
      setReceiptState({
        open: true,
        saleId: last.sale.id,
        invoiceNumber: last.sale.invoice_number,
        receiptText: printed.receipt_text,
        receiptPrinted: printed.success,
        changeAmount: Number(last.sale.change_amount),
        grandTotal: Number(last.sale.grand_total),
        paymentStatus: last.sale.payment_status,
      });
    } catch (e) {
      showToast("err", String(e));
    }
  }, [showToast]);

  // Keep ref updated for serial event listener
  useEffect(() => {
    handleBarcodeSubmitRef.current = handleBarcodeSubmit;
  }, [handleBarcodeSubmit]);

  // Serial Barcode Scanner Runtime Listener (when scanner_mode === "SERIAL")
  useEffect(() => {
    if (!canAccessPos || scannerMode !== "SERIAL") {
      setSerialStatus(null);
      return;
    }

    let cancelled = false;
    let unlistenFn: (() => void) | null = null;

    const initSerial = async () => {
      try {
        const unlisten = await listen<string>(
          "serial-barcode-scanned",
          (event) => {
            if (event.payload) {
              void handleBarcodeSubmitRef.current(event.payload);
            }
          }
        );
        if (cancelled) {
          unlisten();
          return;
        }
        unlistenFn = unlisten;
        const status = await api.hardwareStartSerialScanner();
        if (cancelled) {
          void api.hardwareStopSerialScanner().catch(() => {});
          return;
        }
        setSerialStatus(status);
      } catch (err) {
        if (!cancelled) {
          setSerialStatus({
            active: false,
            simulated: false,
            port: scannerPort || null,
            baud_rate: 9600,
            message: String(err),
          });
        }
      }
    };

    void initSerial();

    return () => {
      cancelled = true;
      if (unlistenFn) unlistenFn();
      void api.hardwareStopSerialScanner().catch(() => {});
    };
  }, [canAccessPos, scannerMode, scannerPort]);
  useEffect(() => {
    if (!canAccessPos) return;

    const handleKeyDown = (e: KeyboardEvent) => {
      const resolution = resolvePosShortcut(e.key, {
        canAccessPos,
        cartLength: cart.length,
        paymentModalOpen,
        historyOpen,
        receiptOpen: receiptState.open,
      });

      if (resolution.action !== "NONE") {
        e.preventDefault();
        switch (resolution.action) {
          case "BLOCKED_BY_MODAL":
            return;
          case "FOCUS_SEARCH":
            searchInputRef.current?.focus();
            searchInputRef.current?.select();
            return;
          case "FOCUS_QTY": {
            const targetId = selectedLineId || cart[cart.length - 1]?.lineId;
            if (targetId && qtyInputRefs.current[targetId]) {
              setSelectedLineId(targetId);
              qtyInputRefs.current[targetId]?.focus();
              qtyInputRefs.current[targetId]?.select();
            }
            return;
          }
          case "CYCLE_UNIT": {
            const targetId = selectedLineId || cart[cart.length - 1]?.lineId;
            if (targetId) {
              setSelectedLineId(targetId);
              const item = cart.find((c) => c.lineId === targetId);
              if (item) {
                const activeUnits = item.units.filter((u) => u.is_active);
                if (activeUnits.length > 1) {
                  const curIdx = activeUnits.findIndex(
                    (u) => u.id === item.product_unit_id
                  );
                  const nextUnit =
                    activeUnits[(curIdx + 1) % activeUnits.length];
                  setCart((prev) =>
                    prev.map((c) => {
                      if (c.lineId !== targetId) return c;
                      const nextPrice = Number(nextUnit.selling_price);
                      const gross = calcLineGross(c.qty_input, nextPrice);
                      const {
                        discount_raw: nextDiscRaw,
                        discount_amount: nextDisc,
                      } = recomputeLineDiscount(
                        gross,
                        c.discount_mode,
                        c.discount_raw
                      );
                      return {
                        ...c,
                        product_unit_id: nextUnit.id,
                        unit_id: nextUnit.from_unit_id,
                        unit_symbol: nextUnit.from_unit_symbol,
                        factor_to_base: Number(nextUnit.factor_to_base),
                        unit_price: nextPrice,
                        discount_raw: nextDiscRaw,
                        discount_amount: nextDisc,
                      };
                    })
                  );
                  showToast(
                    "ok",
                    `Satuan diubah ke ${nextUnit.from_unit_symbol} (${fmtMoney(
                      Number(nextUnit.selling_price)
                    )})`
                  );
                } else {
                  unitSelectRefs.current[targetId]?.focus();
                }
              }
            }
            return;
          }
          case "OPEN_PAYMENT":
            setCheckoutError(null);
            setPaymentModalOpen(true);
            return;
          case "EMPTY_CART_ERROR":
            showToast("err", "Keranjang masih kosong");
            return;
          case "OPEN_DRAWER":
            handleOpenDrawer();
            return;
          case "REPRINT_LAST":
            handleReprintLast();
            return;
        }
      }

      // USB HID barcode scanner wedge when not typing in an input/textarea/select
      const activeTag = (document.activeElement?.tagName || "").toUpperCase();
      if (
        paymentModalOpen ||
        historyOpen ||
        receiptState.open ||
        activeTag === "INPUT" ||
        activeTag === "TEXTAREA" ||
        activeTag === "SELECT"
      ) {
        return;
      }

      const now = Date.now();
      if (e.key === "Enter") {
        if (
          scanBufferRef.current.chars.length >= 3 &&
          now - scanBufferRef.current.lastTime < 150
        ) {
          e.preventDefault();
          const scanned = scanBufferRef.current.chars;
          scanBufferRef.current = { chars: "", lastTime: 0 };
          handleBarcodeSubmit(scanned);
        } else {
          scanBufferRef.current = { chars: "", lastTime: 0 };
        }
        return;
      }

      if (e.key.length === 1 && !e.ctrlKey && !e.altKey && !e.metaKey) {
        if (now - scanBufferRef.current.lastTime > 80) {
          scanBufferRef.current = { chars: e.key, lastTime: now };
        } else {
          scanBufferRef.current = {
            chars: scanBufferRef.current.chars + e.key,
            lastTime: now,
          };
        }
      }
    };

    window.addEventListener("keydown", handleKeyDown);
    return () => window.removeEventListener("keydown", handleKeyDown);
  }, [
    canAccessPos,
    cart,
    fmtMoney,
    handleBarcodeSubmit,
    handleOpenDrawer,
    handleReprintLast,
    historyOpen,
    paymentModalOpen,
    receiptState.open,
    selectedLineId,
    showToast,
  ]);

  if (!canAccessPos) {
    return (
      <div className="max-w-md mx-auto p-12 text-center text-slate-400 space-y-4">
        <div className="inline-flex p-4 rounded-2xl bg-rose-500/10 border border-rose-500/20 text-rose-400">
          <Lock className="w-8 h-8" />
        </div>
        <h2 className="text-lg font-bold text-white">Akses Ditolak</h2>
        <p className="text-xs text-slate-500">
          Akun Anda tidak memiliki izin POS (`pos.access`). Silakan hubungi administrator.
        </p>
      </div>
    );
  }

  return (
    <div className="max-w-[1440px] mx-auto space-y-4">
      {/* Top Bar */}
      <div className="flex flex-col xl:flex-row xl:items-center justify-between gap-3 p-4 rounded-2xl bg-slate-900 border border-slate-800">
        <div className="flex flex-wrap items-center gap-3">
          <div className="p-2.5 rounded-xl bg-indigo-600/20 border border-indigo-500/30 text-indigo-400">
            <ShoppingCart className="w-5 h-5" />
          </div>
          <div>
            <div className="flex items-center gap-2">
              <h1 className="text-lg font-bold text-white tracking-tight">
                Kasir POS (Shift-Free)
              </h1>
              <span className="px-2 py-0.5 rounded-full bg-emerald-500/15 border border-emerald-500/30 text-emerald-300 text-[10px] font-bold">
                SIAP TRANSAKSI
              </span>
            </div>
            <div className="flex flex-wrap items-center gap-3 text-xs text-slate-400 mt-0.5">
              <span className="flex items-center gap-1">
                <User className="w-3.5 h-3.5 text-indigo-400" />
                Kasir: <strong className="text-slate-200">{session?.full_name}</strong>
              </span>
              <span>•</span>
              <span className="flex items-center gap-1">
                <MapPin className="w-3.5 h-3.5 text-emerald-400" />
                Lokasi:
                <select
                  value={activeLocationId}
                  onChange={(e) => setSelectedLocationId(e.target.value)}
                  className="ml-1 px-2 py-0.5 rounded bg-slate-950 border border-slate-700 text-slate-200 text-xs"
                >
                  {locations.map((loc) => (
                    <option key={loc.id} value={loc.id}>
                      {loc.name}
                      {loc.is_default_pos ? " (Default)" : ""}
                    </option>
                  ))}
                </select>
              </span>
              <span>•</span>
              <span>PPN: {taxRatePercent}%</span>
              <span>•</span>
              <span
                className={`px-2 py-0.5 rounded-md border text-[10px] font-semibold ${
                  scannerMode === "SERIAL"
                    ? serialStatus?.simulated
                      ? "bg-amber-500/15 border-amber-500/30 text-amber-300"
                      : "bg-indigo-500/15 border-indigo-500/30 text-indigo-300"
                    : "bg-slate-800 border-slate-700 text-slate-300"
                }`}
                title={serialStatus?.message || "USB HID Keyboard Wedge"}
              >
                Scanner:{" "}
                {scannerMode === "SERIAL"
                  ? `SERIAL (${scannerPort || "Unconfigured"}${
                      serialStatus?.simulated ? " • Sim" : ""
                    })`
                  : "USB HID"}
              </span>
            </div>
          </div>
        </div>

        <div className="flex flex-wrap items-center gap-2">
          {canOpenDrawer && (
            <button
              type="button"
              onClick={handleOpenDrawer}
              className="flex items-center gap-1.5 px-3 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 border border-slate-700 text-xs font-semibold text-amber-300 cursor-pointer"
            >
              <DoorOpen className="w-4 h-4" />
              Laci (F9)
            </button>
          )}
          <button
            type="button"
            onClick={handleReprintLast}
            className="flex items-center gap-1.5 px-3 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 border border-slate-700 text-xs font-semibold text-indigo-300 cursor-pointer"
          >
            <Printer className="w-4 h-4" />
            Struk Terakhir (F10)
          </button>
          <button
            type="button"
            onClick={() => setHistoryOpen(true)}
            className="flex items-center gap-1.5 px-3.5 py-2 rounded-xl bg-indigo-600/20 hover:bg-indigo-600/30 border border-indigo-500/40 text-xs font-semibold text-indigo-300 cursor-pointer"
          >
            <History className="w-4 h-4" />
            Riwayat &amp; Void
          </button>
        </div>
      </div>

      {/* Shortcut Strip + Toast */}
      <div className="flex flex-wrap items-center justify-between gap-2 px-1">
        <div className="flex flex-wrap items-center gap-1.5 text-[11px] text-slate-400">
          {[
            ["F1", "Scan/Cari"],
            ["F2", "Ubah Qty"],
            ["F4", "Ganti Satuan"],
            ["F8", "Bayar"],
            ["F9", "Buka Laci"],
            ["F10", "Cetak Ulang"],
          ].map(([k, label]) => (
            <span
              key={k}
              className="px-2 py-0.5 rounded-md bg-slate-900 border border-slate-800 text-slate-300"
            >
              <strong className="text-indigo-400 font-mono">{k}</strong> {label}
            </span>
          ))}
        </div>

        {toast && (
          <div
            className={`px-3 py-1 rounded-lg text-xs font-semibold border ${
              toast.type === "ok"
                ? "bg-emerald-500/15 border-emerald-500/30 text-emerald-300"
                : "bg-rose-500/15 border-rose-500/30 text-rose-300"
            }`}
          >
            {toast.text}
          </div>
        )}
      </div>

      {/* Main 2-Column Workspace */}
      <div className="grid grid-cols-1 lg:grid-cols-12 gap-5 items-start">
        {/* Left Pane: Barcode/Search + Catalog + Cart */}
        <div className="lg:col-span-8 space-y-4">
          {/* Scan / Search Box */}
          <div className="p-4 rounded-2xl bg-slate-900 border border-slate-800 space-y-3">
            <form
              onSubmit={(e) => {
                e.preventDefault();
                handleBarcodeSubmit(searchTerm);
              }}
              className="flex gap-2"
            >
              <div className="relative flex-1">
                <Barcode className="w-4 h-4 text-indigo-400 absolute left-3.5 top-1/2 -translate-y-1/2" />
                <input
                  ref={searchInputRef}
                  type="text"
                  value={searchTerm}
                  onChange={(e) => setSearchTerm(e.target.value)}
                  placeholder="Scan barcode atau cari nama produk / SKU lalu tekan Enter (F1)..."
                  autoFocus
                  className="w-full pl-10 pr-4 py-2.5 rounded-xl bg-slate-950 border border-slate-700 text-sm text-white placeholder-slate-500 focus:outline-none focus:border-indigo-500"
                />
              </div>
              <button
                type="submit"
                className="px-4 py-2.5 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-xs font-bold text-white flex items-center gap-1.5 cursor-pointer"
              >
                <Search className="w-4 h-4" />
                Scan / Tambah
              </button>
            </form>

            {/* Quick Pick Products */}
            {catalogProducts.length > 0 && (
              <div className="grid grid-cols-2 sm:grid-cols-3 md:grid-cols-4 gap-2 max-h-44 overflow-y-auto pr-1">
                {catalogProducts.slice(0, 12).map((p) => {
                  const baseUnit =
                    p.units.find((u) => u.is_base_unit) || p.units[0];
                  const stock = Number(p.available_qty_base);
                  return (
                    <button
                      key={p.product_id}
                      type="button"
                      onClick={() => addCatalogProductToCart(p)}
                      className="p-2.5 rounded-xl bg-slate-950 hover:bg-slate-800/80 border border-slate-800 hover:border-indigo-500/40 text-left transition cursor-pointer"
                    >
                      <div className="text-xs font-semibold text-white truncate">
                        {p.name}
                      </div>
                      <div className="text-[10px] font-mono text-slate-500 truncate">
                        {p.sku}
                      </div>
                      <div className="flex items-center justify-between mt-1.5">
                        <span className="text-xs font-bold text-emerald-400">
                          {baseUnit ? fmtMoney(Number(baseUnit.selling_price)) : "-"}
                        </span>
                        <span
                          className={`text-[10px] px-1.5 py-0.5 rounded ${
                            stock <= 0
                              ? "bg-rose-500/20 text-rose-300"
                              : "bg-slate-800 text-slate-300"
                          }`}
                        >
                          {stock} {p.base_unit_symbol}
                        </span>
                      </div>
                    </button>
                  );
                })}
              </div>
            )}
          </div>

          {/* Cart Table */}
          <CartTable
            items={cart}
            selectedLineId={selectedLineId}
            onSelectLine={setSelectedLineId}
            onChangeQty={(lineId, newQty) => {
              setCart((prev) =>
                prev.map((c) => {
                  if (c.lineId !== lineId) return c;
                  const gross = calcLineGross(newQty, c.unit_price);
                  const {
                    discount_raw: nextDiscRaw,
                    discount_amount: nextDisc,
                  } = recomputeLineDiscount(
                    gross,
                    c.discount_mode,
                    c.discount_raw
                  );
                  return {
                    ...c,
                    qty_input: newQty,
                    discount_raw: nextDiscRaw,
                    discount_amount: nextDisc,
                  };
                })
              );
            }}
            onChangeUnit={(lineId, newProductUnitId) => {
              setCart((prev) =>
                prev.map((c) => {
                  if (c.lineId !== lineId) return c;
                  const nextUnit = c.units.find((u) => u.id === newProductUnitId);
                  if (!nextUnit) return c;
                  const nextPrice = Number(nextUnit.selling_price);
                  const gross = calcLineGross(c.qty_input, nextPrice);
                  const {
                    discount_raw: nextDiscRaw,
                    discount_amount: nextDisc,
                  } = recomputeLineDiscount(
                    gross,
                    c.discount_mode,
                    c.discount_raw
                  );
                  return {
                    ...c,
                    product_unit_id: nextUnit.id,
                    unit_id: nextUnit.from_unit_id,
                    unit_symbol: nextUnit.from_unit_symbol,
                    factor_to_base: Number(nextUnit.factor_to_base),
                    unit_price: nextPrice,
                    discount_raw: nextDiscRaw,
                    discount_amount: nextDisc,
                  };
                })
              );
            }}
            onChangeDiscount={(lineId, mode, rawValue) => {
              setCart((prev) =>
                prev.map((c) => {
                  if (c.lineId !== lineId) return c;
                  const gross = calcLineGross(c.qty_input, c.unit_price);
                  const { discount_mode, discount_raw, discount_amount } =
                    recomputeLineDiscount(gross, mode, rawValue);
                  return {
                    ...c,
                    discount_mode,
                    discount_raw,
                    discount_amount,
                  };
                })
              );
            }}
            onRemoveLine={(lineId) => {
              setCart((prev) => prev.filter((c) => c.lineId !== lineId));
              if (selectedLineId === lineId) setSelectedLineId(null);
            }}
            qtyInputRefs={qtyInputRefs}
            unitSelectRefs={unitSelectRefs}
            currencyCode={currencyCode}
            canDiscount={canDiscount}
          />
        </div>

        {/* Right Pane: Customer & Totals Summary */}
        <div className="lg:col-span-4 space-y-4">
          <div className="p-5 rounded-2xl bg-slate-900 border border-slate-800 space-y-4">
            <h2 className="text-sm font-bold text-white flex items-center gap-2">
              <Sparkles className="w-4 h-4 text-indigo-400" />
              Ringkasan &amp; Pelanggan
            </h2>

            <div className="space-y-2.5 text-xs">
              <div>
                <label className="block text-slate-400 mb-1">
                  Nama Pelanggan (Write-In)
                </label>
                <input
                  type="text"
                  value={customerName}
                  onChange={(e) => setCustomerName(e.target.value)}
                  placeholder="Umum / Nama Pelanggan..."
                  className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white focus:outline-none focus:border-indigo-500"
                />
              </div>
              <div>
                <label className="block text-slate-400 mb-1">
                  No. HP / Kontak
                </label>
                <input
                  type="text"
                  value={customerPhone}
                  onChange={(e) => setCustomerPhone(e.target.value)}
                  placeholder="Opsional..."
                  className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white focus:outline-none focus:border-indigo-500"
                />
              </div>
              <div>
                <label className="block text-slate-400 mb-1">
                  Diskon Faktur
                </label>
                <div className="flex items-center gap-1.5">
                  <button
                    type="button"
                    disabled={!canDiscount}
                    onClick={() => {
                      setInvoiceDiscountMode((m) =>
                        m === "RP" ? "PCT" : "RP"
                      );
                      setInvoiceDiscountRaw(0);
                    }}
                    className="px-2.5 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 disabled:opacity-40 border border-slate-700 text-indigo-300 font-bold cursor-pointer"
                  >
                    {invoiceDiscountMode === "RP" ? currencyCode : "%"}
                  </button>
                  <input
                    type="number"
                    min="0"
                    max={invoiceDiscountMode === "PCT" ? 100 : undefined}
                    step="any"
                    disabled={!canDiscount}
                    value={invoiceDiscountRaw}
                    onChange={(e) => {
                      const v = parseFloat(e.target.value);
                      const clean = Number.isNaN(v) || v < 0 ? 0 : v;
                      setInvoiceDiscountRaw(
                        invoiceDiscountMode === "PCT"
                          ? Math.min(100, clean)
                          : clean
                      );
                    }}
                    className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 disabled:opacity-40 text-right text-white font-semibold focus:outline-none focus:border-indigo-500"
                  />
                </div>
              </div>
            </div>

            <div className="p-4 rounded-xl bg-slate-950 border border-slate-800 space-y-2 text-xs">
              <div className="flex justify-between text-slate-400">
                <span>Subtotal ({cart.length} baris)</span>
                <span className="font-mono text-white">{fmtMoney(subtotal)}</span>
              </div>
              <div className="flex justify-between text-amber-400">
                <span>Diskon Faktur</span>
                <span className="font-mono">
                  -{fmtMoney(invoiceDiscountAmount)}
                </span>
              </div>
              <div className="flex justify-between text-slate-400">
                <span>DPP / Net Subtotal</span>
                <span className="font-mono text-slate-200">
                  {fmtMoney(netSubtotal)}
                </span>
              </div>
              <div className="flex justify-between text-slate-400">
                <span>Pajak PPN ({taxRatePercent}%)</span>
                <span className="font-mono text-slate-200">
                  {fmtMoney(taxAmount)}
                </span>
              </div>
              <div className="flex justify-between items-center pt-2 border-t border-slate-800">
                <span className="text-sm font-bold text-white">Grand Total</span>
                <span className="text-2xl font-extrabold font-mono text-emerald-400">
                  {fmtMoney(grandTotal)}
                </span>
              </div>
            </div>

            <button
              type="button"
              disabled={cart.length === 0 || !activeLocationId}
              onClick={() => {
                setCheckoutError(null);
                setPaymentModalOpen(true);
              }}
              className="w-full py-3.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 disabled:opacity-40 text-sm font-bold text-white shadow-lg shadow-emerald-600/20 transition cursor-pointer"
            >
              Bayar &amp; Checkout (F8)
            </button>

            {cart.length > 0 && (
              <button
                type="button"
                onClick={() => {
                  setCart([]);
                  setSelectedLineId(null);
                  setInvoiceDiscountRaw(0);
                }}
                className="w-full py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-slate-400 cursor-pointer"
              >
                Kosongkan Keranjang
              </button>
            )}
          </div>
        </div>
      </div>

      {/* Modals */}
      <PaymentModal
        isOpen={paymentModalOpen}
        onClose={() => setPaymentModalOpen(false)}
        subtotal={subtotal}
        invoiceDiscount={invoiceDiscountAmount}
        taxRatePercent={taxRatePercent}
        taxAmount={taxAmount}
        grandTotal={grandTotal}
        initialCustomerName={customerName}
        initialCustomerPhone={customerPhone}
        initialNotes={notes}
        isSubmitting={checkoutMutation.isPending}
        error={checkoutError}
        currencyCode={currencyCode}
        onConfirm={(payload) => checkoutMutation.mutate(payload)}
      />

      <ReceiptModal
        isOpen={receiptState.open}
        onClose={() => {
          setReceiptState((s) => ({ ...s, open: false }));
          window.setTimeout(() => searchInputRef.current?.focus(), 50);
        }}
        saleId={receiptState.saleId}
        invoiceNumber={receiptState.invoiceNumber}
        initialReceiptText={receiptState.receiptText}
        drawerKicked={receiptState.drawerKicked}
        receiptPrinted={receiptState.receiptPrinted}
        changeAmount={receiptState.changeAmount}
        grandTotal={receiptState.grandTotal}
        paymentStatus={receiptState.paymentStatus}
        currencyCode={currencyCode}
        canOpenDrawer={canOpenDrawer}
        defaultPaperWidth={configuredPaperWidth}
      />

      <SalesHistoryModal
        isOpen={historyOpen}
        onClose={() => setHistoryOpen(false)}
        currencyCode={currencyCode}
        canVoid={canVoid}
        onOpenReceipt={(saleId, invoiceNumber, text) => {
          setReceiptState({
            open: true,
            saleId,
            invoiceNumber,
            receiptText: text,
            receiptPrinted: true,
          });
        }}
      />
    </div>
  );
};
