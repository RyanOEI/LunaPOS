import React, { useEffect, useMemo, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
  AlertTriangle,
  CheckCircle2,
  ChevronDown,
  ChevronRight,
  Cpu,
  HardDriveDownload,
  Loader2,
  Monitor,
  Printer,
  RefreshCw,
  Save,
  ScanBarcode,
  Usb,
  Wifi,
} from "lucide-react";
import { invalidateStoreSettings } from "../../lib/queryInvalidation";
import { api } from "../../lib/tauri";
import { useAuthStore } from "../../stores/authStore";
import type { StoreSettings } from "../../types/auth";
import type { HardwareTestResult } from "../../types/pos";
import type {
  AvailableHardwareDevices,
  DetectedPrinter,
  PrinterConfig,
} from "../../types/reports";

const DEFAULT_PRINTER_CONFIG: PrinterConfig = {
  interface_type: "LAN",
  endpoint: "192.168.1.100:9100",
  paper_width: 80,
  auto_cut: true,
  open_drawer: true,
  auto_print: true,
  baud_rate: 9600,
  drawer_pin: 0,
  drawer_mode: "PRINTER_RJ11",
  scanner_mode: "HID",
  scanner_port: "",
  scanner_baud_rate: 9600,
  printer_name: null,
  usb_serial: null,
};

function parseInitialConfig(raw: StoreSettings["default_printer_config"]): PrinterConfig {
  if (!raw || typeof raw !== "object") return { ...DEFAULT_PRINTER_CONFIG };
  const obj = raw as Record<string, unknown>;
  if (Object.keys(obj).length === 0) return { ...DEFAULT_PRINTER_CONFIG };
  return {
    interface_type:
      typeof obj.interface_type === "string" ? obj.interface_type : "LAN",
    endpoint:
      typeof obj.endpoint === "string" ? obj.endpoint : "192.168.1.100:9100",
    paper_width: obj.paper_width === 58 ? 58 : 80,
    auto_cut: typeof obj.auto_cut === "boolean" ? obj.auto_cut : true,
    open_drawer: typeof obj.open_drawer === "boolean" ? obj.open_drawer : true,
    auto_print: typeof obj.auto_print === "boolean" ? obj.auto_print : true,
    baud_rate: typeof obj.baud_rate === "number" ? obj.baud_rate : 9600,
    drawer_pin: obj.drawer_pin === 1 ? 1 : 0,
    drawer_mode:
      typeof obj.drawer_mode === "string" ? obj.drawer_mode : "PRINTER_RJ11",
    scanner_mode:
      typeof obj.scanner_mode === "string" ? obj.scanner_mode : "HID",
    scanner_port: typeof obj.scanner_port === "string" ? obj.scanner_port : "",
    scanner_baud_rate:
      typeof obj.scanner_baud_rate === "number" ? obj.scanner_baud_rate : 9600,
    printer_name: typeof obj.printer_name === "string" ? obj.printer_name : null,
    usb_serial: typeof obj.usb_serial === "string" ? obj.usb_serial : null,
  };
}

function interfaceBadgeLabel(iface: string): string {
  switch (iface.toUpperCase()) {
    case "OS":
      return "Printer OS";
    case "USB":
      return "USB";
    case "SERIAL":
      return "Serial / COM";
    case "LAN":
      return "LAN (9100)";
    default:
      return iface;
  }
}

function interfaceBadgeClass(iface: string): string {
  switch (iface.toUpperCase()) {
    case "OS":
      return "bg-sky-500/15 text-sky-300 border-sky-500/30";
    case "USB":
      return "bg-indigo-500/15 text-indigo-300 border-indigo-500/30";
    case "SERIAL":
      return "bg-emerald-500/15 text-emerald-300 border-emerald-500/30";
    case "LAN":
      return "bg-violet-500/15 text-violet-300 border-violet-500/30";
    default:
      return "bg-slate-800 text-slate-300 border-slate-700";
  }
}

function StatusBadge({ result }: { result: HardwareTestResult }) {
  return (
    <div
      className={`px-3 py-2 rounded-xl border text-xs flex items-center justify-between gap-2 ${
        result.simulated
          ? "bg-amber-950/40 border-amber-700/60 text-amber-200"
          : "bg-emerald-950/40 border-emerald-700/60 text-emerald-200"
      }`}
    >
      <span>{result.message}</span>
      <span
        className={`px-2 py-0.5 rounded-full text-[10px] font-bold uppercase shrink-0 border ${
          result.simulated
            ? "bg-amber-500/20 text-amber-300 border-amber-500/40"
            : "bg-emerald-500/20 text-emerald-300 border-emerald-500/40"
        }`}
      >
        {result.simulated ? "Simulated Hardware" : "Hardware Connected"}
      </span>
    </div>
  );
}

export const HardwareConfigForm: React.FC<{
  settings: StoreSettings;
}> = ({ settings }) => {
  const queryClient = useQueryClient();
  const { hasPermission } = useAuthStore();

  const [cfg, setCfg] = useState<PrinterConfig>(() =>
    parseInitialConfig(settings.default_printer_config)
  );
  const [devices, setDevices] = useState<AvailableHardwareDevices | null>(null);
  const [lanPrinters, setLanPrinters] = useState<DetectedPrinter[]>([]);
  const [lanSubnetPrefix, setLanSubnetPrefix] = useState("");
  const [lanScanError, setLanScanError] = useState<string | null>(null);
  const [showAllUsb, setShowAllUsb] = useState(false);
  const [showManualConfig, setShowManualConfig] = useState(false);
  const [printFeedback, setPrintFeedback] = useState<HardwareTestResult | null>(null);
  const [drawerFeedback, setDrawerFeedback] = useState<HardwareTestResult | null>(null);
  const [saveMsg, setSaveMsg] = useState<{ type: "ok" | "err"; text: string } | null>(
    null
  );
  const [scannerTestValue, setScannerTestValue] = useState("");

  const canManageHardware = hasPermission("hardware.manage");

  useEffect(() => {
    setCfg(parseInitialConfig(settings.default_printer_config));
  }, [settings.default_printer_config]);

  const scanDevicesMutation = useMutation({
    mutationFn: () => api.hardwareListDevices(),
    onSuccess: (res) => setDevices(res),
  });

  const scanLanMutation = useMutation({
    mutationFn: () => api.hardwareScanLanPrinters(lanSubnetPrefix.trim() || null),
    onMutate: () => setLanScanError(null),
    onSuccess: (res) => setLanPrinters(res),
    onError: (err) => setLanScanError(String(err)),
  });

  // Auto-scan USB, Serial/COM, and OS-installed printers when opening the Hardware tab
  useEffect(() => {
    if (canManageHardware) {
      scanDevicesMutation.mutate();
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [canManageHardware]);

  const detectedPrinters = useMemo<DetectedPrinter[]>(() => {
    const merged: DetectedPrinter[] = [];
    const seenIds = new Set<string>();

    const localPrinters = devices?.printers ?? [];
    for (const p of localPrinters) {
      if (p.interface_type === "USB" && !p.is_likely_printer && !showAllUsb) {
        continue;
      }
      if (!seenIds.has(p.id)) {
        seenIds.add(p.id);
        merged.push(p);
      }
    }

    // Legacy fallback if older backend payload lacks `printers`
    if (localPrinters.length === 0 && devices) {
      for (const sp of devices.serial_ports) {
        const id = `SERIAL:${sp}`;
        if (!seenIds.has(id)) {
          seenIds.add(id);
          merged.push({
            id,
            interface_type: "SERIAL",
            endpoint: sp,
            display_name: sp,
            is_likely_printer: true,
            accessible: true,
            is_default: false,
            detail: `Port Serial ${sp}`,
          });
        }
      }
      for (const usb of devices.usb_devices) {
        const id = `USB:${usb}`;
        if (!seenIds.has(id)) {
          seenIds.add(id);
          merged.push({
            id,
            interface_type: "USB",
            endpoint: usb,
            display_name: `Perangkat USB (${usb})`,
            is_likely_printer: true,
            accessible: true,
            is_default: false,
            detail: `VID:PID ${usb}`,
          });
        }
      }
    }

    for (const lp of lanPrinters) {
      if (!seenIds.has(lp.id)) {
        seenIds.add(lp.id);
        merged.push(lp);
      }
    }

    return merged;
  }, [devices, lanPrinters, showAllUsb]);

  const hiddenUsbCount = useMemo(() => {
    if (!devices?.printers) return 0;
    return devices.printers.filter(
      (p) => p.interface_type === "USB" && !p.is_likely_printer
    ).length;
  }, [devices]);

  const isPrinterSelected = (p: DetectedPrinter): boolean => {
    if (cfg.interface_type.toUpperCase() !== p.interface_type.toUpperCase()) {
      return false;
    }
    if (cfg.endpoint.trim() !== p.endpoint.trim()) {
      return false;
    }
    if (p.interface_type === "USB" && p.usb_serial && cfg.usb_serial) {
      return cfg.usb_serial === p.usb_serial;
    }
    return true;
  };

  const selectDetectedPrinter = (p: DetectedPrinter) => {
    setCfg((prev) => ({
      ...prev,
      interface_type: p.interface_type,
      endpoint: p.endpoint,
      printer_name: p.display_name,
      usb_serial: p.usb_serial ?? null,
    }));
  };

  const testPrintMutation = useMutation({
    mutationFn: () => api.hardwareTestPrint(cfg),
    onSuccess: (res) => setPrintFeedback(res),
    onError: (err) =>
      setPrintFeedback({
        success: false,
        simulated: false,
        message: String(err),
      }),
  });

  const testDrawerMutation = useMutation({
    mutationFn: () => api.hardwareTestDrawerKick(cfg),
    onSuccess: (res) => setDrawerFeedback(res),
    onError: (err) =>
      setDrawerFeedback({
        success: false,
        simulated: false,
        message: String(err),
      }),
  });

  const saveConfigMutation = useMutation({
    mutationFn: async () => {
      if (hasPermission("hardware.manage")) {
        return api.hardwareSaveConfig(cfg);
      }
      return api.settingsUpdate({
        store_name: settings.store_name,
        store_address: settings.store_address ?? null,
        store_phone: settings.store_phone ?? null,
        currency_code: settings.currency_code,
        receipt_header: settings.receipt_header ?? null,
        receipt_footer: settings.receipt_footer ?? null,
        default_printer_config: cfg,
      });
    },
    onSuccess: () => {
      setSaveMsg({
        type: "ok",
        text: "Konfigurasi hardware POS berhasil disimpan.",
      });
      void invalidateStoreSettings(queryClient);
    },
    onError: (err) => {
      setSaveMsg({
        type: "err",
        text: String(err),
      });
    },
  });

  const endpointPlaceholder =
    cfg.interface_type === "LAN"
      ? "192.168.1.100:9100"
      : cfg.interface_type === "USB"
      ? "04b8:0202"
      : cfg.interface_type === "OS"
      ? "Nama antrean printer (mis. EPSON_TM_T82)"
      : "/dev/ttyUSB0 atau COM3";

  return (
    <div className="space-y-6">
      {/* Card 1: Thermal Printer */}
      <div className="p-6 rounded-2xl bg-slate-900 border border-slate-800 space-y-5">
        <div className="flex flex-wrap items-center justify-between gap-3 pb-3 border-b border-slate-800">
          <div className="flex items-center gap-2.5">
            <Printer className="w-5 h-5 text-indigo-400" />
            <div>
              <h2 className="text-base font-bold text-white">
                Printer Thermal ESC/POS
              </h2>
              <p className="text-xs text-slate-400">
                Pilih langsung printer terpasang (USB, Printer OS, Serial/COM, atau LAN 9100)
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            {canManageHardware && (
              <button
                type="button"
                onClick={() => scanDevicesMutation.mutate()}
                disabled={scanDevicesMutation.isPending}
                className="px-3 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-700 disabled:opacity-60 border border-slate-700 text-xs font-semibold text-slate-200 flex items-center gap-1.5 cursor-pointer"
              >
                {scanDevicesMutation.isPending ? (
                  <Loader2 className="w-3.5 h-3.5 animate-spin text-indigo-400" />
                ) : (
                  <RefreshCw className="w-3.5 h-3.5" />
                )}
                {scanDevicesMutation.isPending ? "Memindai..." : "Scan Ulang"}
              </button>
            )}
            <button
              type="button"
              onClick={() => testPrintMutation.mutate()}
              disabled={testPrintMutation.isPending}
              className="px-3.5 py-1.5 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
            >
              <Printer className="w-3.5 h-3.5" />
              {testPrintMutation.isPending ? "Mencetak..." : "Test Print Struk"}
            </button>
          </div>
        </div>

        {/* Selected Printer Summary */}
        <div className="p-3.5 rounded-xl bg-slate-950 border border-slate-800 flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-3 min-w-0">
            <div className="p-2 rounded-lg bg-indigo-500/15 border border-indigo-500/30 text-indigo-300 shrink-0">
              {cfg.interface_type === "OS" ? (
                <Monitor className="w-4 h-4" />
              ) : cfg.interface_type === "LAN" ? (
                <Wifi className="w-4 h-4" />
              ) : (
                <Usb className="w-4 h-4" />
              )}
            </div>
            <div className="min-w-0">
              <div className="text-[11px] uppercase tracking-wider text-slate-400 font-semibold">
                Printer Dipilih Saat Ini
              </div>
              <div className="text-sm font-bold text-white truncate">
                {cfg.printer_name || cfg.endpoint || "Belum dipilih"}
              </div>
              <div className="text-xs text-slate-400 font-mono truncate">
                {cfg.interface_type} • {cfg.endpoint}
                {cfg.usb_serial ? ` • SN: ${cfg.usb_serial}` : ""}
              </div>
            </div>
          </div>
          <span
            className={`px-2.5 py-1 rounded-full text-[11px] font-bold border ${interfaceBadgeClass(
              cfg.interface_type
            )}`}
          >
            {interfaceBadgeLabel(cfg.interface_type)}
          </span>
        </div>

        {/* Unified Detected Printers Picker */}
        <div className="space-y-3">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="text-xs font-semibold text-slate-300 flex items-center gap-1.5">
              <Usb className="w-3.5 h-3.5 text-indigo-400" />
              Printer Terdeteksi ({detectedPrinters.length})
            </div>

            <div className="flex flex-wrap items-center gap-2">
              {canManageHardware && (
                <div className="flex items-center gap-1.5">
                  <input
                    type="text"
                    value={lanSubnetPrefix}
                    onChange={(e) => setLanSubnetPrefix(e.target.value)}
                    placeholder="Subnet (otomatis, mis. 192.168.1)"
                    className="w-48 px-2.5 py-1 rounded-lg bg-slate-950 border border-slate-800 text-[11px] font-mono text-white focus:outline-none focus:border-indigo-500"
                  />
                  <button
                    type="button"
                    onClick={() => scanLanMutation.mutate()}
                    disabled={scanLanMutation.isPending}
                    className="px-2.5 py-1 rounded-lg bg-violet-600/20 hover:bg-violet-600/30 disabled:opacity-60 border border-violet-500/40 text-violet-200 text-[11px] font-semibold flex items-center gap-1.5 cursor-pointer"
                  >
                    {scanLanMutation.isPending ? (
                      <Loader2 className="w-3 h-3 animate-spin" />
                    ) : (
                      <Wifi className="w-3 h-3" />
                    )}
                    {scanLanMutation.isPending ? "Memindai LAN..." : "Scan LAN (9100)"}
                  </button>
                </div>
              )}
            </div>
          </div>

          {(scanDevicesMutation.isPending || scanLanMutation.isPending) && (
            <div className="px-3.5 py-2.5 rounded-xl bg-indigo-950/50 border border-indigo-500/40 text-xs text-indigo-200 flex items-center gap-2.5">
              <Loader2 className="w-4 h-4 animate-spin text-indigo-400 shrink-0" />
              <span>
                {scanDevicesMutation.isPending && scanLanMutation.isPending
                  ? "Sedang memindai printer USB, Serial/COM, Printer OS, dan LAN (9100)..."
                  : scanLanMutation.isPending
                  ? "Sedang memindai printer jaringan (LAN port 9100)..."
                  : "Sedang memindai printer USB, Serial/COM, dan Printer OS..."}
              </span>
            </div>
          )}

          {lanScanError && (
            <div className="px-3 py-2 rounded-xl bg-rose-950/40 border border-rose-700/60 text-xs text-rose-200">
              {lanScanError}
            </div>
          )}

          {scanDevicesMutation.isError && (
            <div className="px-3 py-2 rounded-xl bg-rose-950/40 border border-rose-700/60 text-xs text-rose-200">
              Gagal memindai perangkat lokal: {String(scanDevicesMutation.error)}
            </div>
          )}

          {detectedPrinters.length > 0 ? (
            <div className="grid grid-cols-1 md:grid-cols-2 gap-2.5 max-h-72 overflow-y-auto pr-1">
              {detectedPrinters.map((p) => {
                const selected = isPrinterSelected(p);
                return (
                  <button
                    key={p.id}
                    type="button"
                    onClick={() => selectDetectedPrinter(p)}
                    className={`p-3 rounded-xl border text-left transition cursor-pointer flex items-start justify-between gap-2.5 ${
                      selected
                        ? "bg-indigo-600/15 border-indigo-500 ring-1 ring-indigo-500/40"
                        : "bg-slate-950 border-slate-800 hover:border-slate-700"
                    }`}
                  >
                    <div className="min-w-0 space-y-1">
                      <div className="flex flex-wrap items-center gap-1.5">
                        <span className="text-xs font-bold text-white truncate">
                          {p.display_name}
                        </span>
                        {p.is_default && (
                          <span className="px-1.5 py-0.5 rounded bg-emerald-500/15 border border-emerald-500/30 text-[10px] font-semibold text-emerald-300">
                            Default OS
                          </span>
                        )}
                      </div>
                      {p.detail && (
                        <div className="text-[11px] font-mono text-slate-400 break-all">
                          {p.detail}
                        </div>
                      )}
                      {!p.accessible && (
                        <div className="flex items-center gap-1 text-[11px] text-amber-300">
                          <AlertTriangle className="w-3 h-3 shrink-0" />
                          <span>Izin akses USB langsung terbatas — gunakan Printer OS jika ada</span>
                        </div>
                      )}
                    </div>

                    <div className="flex flex-col items-end gap-1.5 shrink-0">
                      <span
                        className={`px-2 py-0.5 rounded-full text-[10px] font-bold border ${interfaceBadgeClass(
                          p.interface_type
                        )}`}
                      >
                        {interfaceBadgeLabel(p.interface_type)}
                      </span>
                      {selected && (
                        <CheckCircle2 className="w-4 h-4 text-indigo-400" />
                      )}
                    </div>
                  </button>
                );
              })}
            </div>
          ) : (
            <div className="p-4 rounded-xl bg-slate-950 border border-slate-800 text-xs text-slate-400 text-center flex flex-col items-center justify-center gap-2">
              {scanDevicesMutation.isPending || scanLanMutation.isPending ? (
                <>
                  <Loader2 className="w-5 h-5 animate-spin text-indigo-400" />
                  <span>
                    {scanLanMutation.isPending
                      ? "Sedang memindai printer jaringan (LAN port 9100)..."
                      : "Sedang memindai printer USB, Serial/COM, dan Printer OS..."}
                  </span>
                </>
              ) : (
                <span>
                  Belum ada printer terpasang yang terdeteksi — Anda dapat klik &quot;Scan LAN (9100)&quot;, menggunakan Pengaturan Manual di bawah, atau memakai mode simulasi.
                </span>
              )}
            </div>
          )}

          {hiddenUsbCount > 0 || showAllUsb ? (
            <label className="inline-flex items-center gap-2 text-xs text-slate-400 cursor-pointer">
              <input
                type="checkbox"
                checked={showAllUsb}
                onChange={(e) => setShowAllUsb(e.target.checked)}
                className="rounded border-slate-700 bg-slate-950 text-indigo-600"
              />
              Tampilkan semua perangkat USB non-printer ({hiddenUsbCount} perangkat lain tersembunyi)
            </label>
          ) : null}
        </div>

        {/* Always-visible Paper Width & Baud Rate */}
        <div className="grid grid-cols-1 md:grid-cols-2 gap-4 pt-1">
          <div>
            <label className="block text-xs font-semibold text-slate-300 mb-1.5">
              Lebar Kertas
            </label>
            <div className="grid grid-cols-2 gap-2">
              {([58, 80] as const).map((w) => (
                <button
                  key={w}
                  type="button"
                  onClick={() => setCfg((p) => ({ ...p, paper_width: w }))}
                  className={`py-2 rounded-xl border text-xs font-semibold cursor-pointer transition ${
                    cfg.paper_width === w
                      ? "bg-indigo-600 text-white border-indigo-500"
                      : "bg-slate-950 text-slate-400 border-slate-800"
                  }`}
                >
                  {w}mm ({w === 58 ? "32 kol" : "48 kol"})
                </button>
              ))}
            </div>
          </div>

          {cfg.interface_type === "SERIAL" && (
            <div>
              <label className="block text-xs font-semibold text-slate-300 mb-1.5">
                Baud Rate Serial Printer
              </label>
              <select
                value={cfg.baud_rate ?? 9600}
                onChange={(e) =>
                  setCfg((p) => ({ ...p, baud_rate: Number(e.target.value) }))
                }
                className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-sm font-mono text-white focus:outline-none focus:border-indigo-500"
              >
                <option value={9600}>9600</option>
                <option value={19200}>19200</option>
                <option value={38400}>38400</option>
                <option value={115200}>115200</option>
              </select>
            </div>
          )}
        </div>

        {/* Collapsible Manual / Advanced Connection Override */}
        <div className="rounded-xl border border-slate-800 bg-slate-950/60">
          <button
            type="button"
            onClick={() => setShowManualConfig((v) => !v)}
            className="w-full px-3.5 py-2.5 flex items-center justify-between text-xs font-semibold text-slate-300 hover:text-white cursor-pointer"
          >
            <span>Pengaturan Koneksi Manual / Lanjutan (IP LAN, VID:PID, Port, atau Antrean OS)</span>
            {showManualConfig ? (
              <ChevronDown className="w-4 h-4 text-slate-400" />
            ) : (
              <ChevronRight className="w-4 h-4 text-slate-400" />
            )}
          </button>

          {showManualConfig && (
            <div className="px-3.5 pb-3.5 pt-2 border-t border-slate-800 space-y-3">
              <div className="grid grid-cols-2 md:grid-cols-4 gap-2.5">
                {(
                  [
                    { id: "LAN", title: "LAN (TCP 9100)", sub: "IP:Port jaringan" },
                    { id: "OS", title: "Printer OS", sub: "CUPS / Windows Spooler" },
                    { id: "USB", title: "USB (VID:PID)", sub: "USB Direct ESC/POS" },
                    { id: "SERIAL", title: "Serial / COM", sub: "Port RS-232 / VCOM" },
                  ] as const
                ).map((iface) => (
                  <button
                    key={iface.id}
                    type="button"
                    onClick={() =>
                      setCfg((p) => ({
                        ...p,
                        interface_type: iface.id,
                        printer_name: null,
                        usb_serial: null,
                        endpoint:
                          p.interface_type === iface.id
                            ? p.endpoint
                            : iface.id === "LAN"
                            ? "192.168.1.100:9100"
                            : iface.id === "USB"
                            ? "04b8:0202"
                            : iface.id === "OS"
                            ? ""
                            : "/dev/ttyUSB0",
                      }))
                    }
                    className={`p-2.5 rounded-xl border text-left transition cursor-pointer ${
                      cfg.interface_type === iface.id
                        ? "bg-indigo-600/15 border-indigo-500 text-white"
                        : "bg-slate-950 border-slate-800 text-slate-400 hover:border-slate-700"
                    }`}
                  >
                    <div className="text-xs font-bold">{iface.title}</div>
                    <div className="text-[10px] text-slate-400 mt-0.5">{iface.sub}</div>
                  </button>
                ))}
              </div>

              <div>
                <label className="block text-xs font-semibold text-slate-300 mb-1.5">
                  Endpoint / Alamat Perangkat Manual
                </label>
                <input
                  type="text"
                  value={cfg.endpoint}
                  onChange={(e) =>
                    setCfg((p) => ({
                      ...p,
                      endpoint: e.target.value,
                      printer_name: null,
                      usb_serial: null,
                    }))
                  }
                  placeholder={endpointPlaceholder}
                  className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-sm font-mono text-white focus:outline-none focus:border-indigo-500"
                />
              </div>
            </div>
          )}
        </div>

        <div className="flex flex-wrap gap-6 pt-1">
          <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
            <input
              type="checkbox"
              checked={cfg.auto_print}
              onChange={(e) =>
                setCfg((p) => ({ ...p, auto_print: e.target.checked }))
              }
              className="rounded border-slate-700 bg-slate-950 text-indigo-600"
            />
            Auto-Print Struk Setelah Checkout POS
          </label>
          <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
            <input
              type="checkbox"
              checked={cfg.auto_cut}
              onChange={(e) =>
                setCfg((p) => ({ ...p, auto_cut: e.target.checked }))
              }
              className="rounded border-slate-700 bg-slate-950 text-indigo-600"
            />
            Auto-Cut Kertas (ESC/POS GS V 0)
          </label>
        </div>

        {printFeedback && <StatusBadge result={printFeedback} />}
      </div>

      {/* Card 2: Cash Drawer RJ11 */}
      <div className="p-6 rounded-2xl bg-slate-900 border border-slate-800 space-y-4">
        <div className="flex flex-wrap items-center justify-between gap-3 pb-3 border-b border-slate-800">
          <div className="flex items-center gap-2.5">
            <HardDriveDownload className="w-5 h-5 text-emerald-400" />
            <div>
              <h2 className="text-base font-bold text-white">
                Laci Kasir (Cash Drawer RJ11)
              </h2>
              <p className="text-xs text-slate-400">
                Kick pulse otomatis saat pembayaran tunai atau manual via F9
              </p>
            </div>
          </div>

          <button
            type="button"
            onClick={() => testDrawerMutation.mutate()}
            disabled={testDrawerMutation.isPending}
            className="px-3.5 py-1.5 rounded-xl bg-emerald-600 hover:bg-emerald-500 text-white text-xs font-semibold flex items-center gap-1.5 cursor-pointer"
          >
            <Cpu className="w-3.5 h-3.5" />
            {testDrawerMutation.isPending ? "Mengirim Pulse..." : "Test Drawer Kick"}
          </button>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
          <div>
            <label className="block text-xs font-semibold text-slate-300 mb-1.5">
              Mode Koneksi Laci
            </label>
            <select
              value={cfg.drawer_mode ?? "PRINTER_RJ11"}
              onChange={(e) =>
                setCfg((p) => ({ ...p, drawer_mode: e.target.value }))
              }
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-xs text-white focus:outline-none focus:border-indigo-500"
            >
              <option value="PRINTER_RJ11">Via Printer Thermal (RJ11 Kick Pulse)</option>
              <option value="DIRECT">Koneksi Langsung</option>
            </select>
          </div>
          <div>
            <label className="block text-xs font-semibold text-slate-300 mb-1.5">
              Pin Kick Pulse ESC/POS
            </label>
            <select
              value={cfg.drawer_pin ?? 0}
              onChange={(e) =>
                setCfg((p) => ({ ...p, drawer_pin: Number(e.target.value) }))
              }
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-xs font-mono text-white focus:outline-none focus:border-indigo-500"
            >
              <option value={0}>Pin 2 (ESC p 0 25 250 — Default)</option>
              <option value={1}>Pin 5 (ESC p 1 25 250)</option>
            </select>
          </div>
        </div>

        <label className="flex items-center gap-2 text-xs text-slate-300 cursor-pointer">
          <input
            type="checkbox"
            checked={cfg.open_drawer}
            onChange={(e) =>
              setCfg((p) => ({ ...p, open_drawer: e.target.checked }))
            }
            className="rounded border-slate-700 bg-slate-950 text-indigo-600"
          />
          Buka Laci Otomatis pada Pembayaran Tunai (Cash Checkout)
        </label>

        {drawerFeedback && <StatusBadge result={drawerFeedback} />}
      </div>

      {/* Card 3: Barcode Scanner */}
      <div className="p-6 rounded-2xl bg-slate-900 border border-slate-800 space-y-4">
        <div className="flex items-center gap-2.5 pb-3 border-b border-slate-800">
          <ScanBarcode className="w-5 h-5 text-amber-400" />
          <div>
            <h2 className="text-base font-bold text-white">Barcode Scanner</h2>
            <p className="text-xs text-slate-400">
              USB HID Keyboard Wedge aktif secara global di layar Kasir POS
            </p>
          </div>
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
          <div>
            <label className="block text-xs font-semibold text-slate-300 mb-1.5">
              Mode Scanner
            </label>
            <select
              value={cfg.scanner_mode ?? "HID"}
              onChange={(e) =>
                setCfg((p) => ({ ...p, scanner_mode: e.target.value }))
              }
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-xs text-white focus:outline-none focus:border-indigo-500"
            >
              <option value="HID">USB HID (Keyboard Wedge)</option>
              <option value="SERIAL">Serial / COM Port</option>
            </select>
          </div>

          {cfg.scanner_mode === "SERIAL" ? (
            <>
              <div>
                <label className="block text-xs font-semibold text-slate-300 mb-1.5">
                  Port Serial Scanner
                </label>
                <input
                  type="text"
                  value={cfg.scanner_port ?? ""}
                  onChange={(e) =>
                    setCfg((p) => ({ ...p, scanner_port: e.target.value }))
                  }
                  placeholder="/dev/ttyACM0 atau COM4"
                  className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-xs font-mono text-white focus:outline-none focus:border-indigo-500"
                />
                {devices?.serial_port_details && devices.serial_port_details.length > 0 && (
                  <div className="flex flex-wrap gap-1 mt-1.5">
                    {devices.serial_port_details.map((sp) => (
                      <button
                        key={sp.port_name}
                        type="button"
                        onClick={() =>
                          setCfg((p) => ({ ...p, scanner_port: sp.port_name }))
                        }
                        className="px-2 py-0.5 rounded bg-slate-950 hover:bg-slate-800 border border-slate-700 text-[10px] font-mono text-amber-300 cursor-pointer"
                      >
                        {sp.display_name}
                      </button>
                    ))}
                  </div>
                )}
              </div>
              <div>
                <label className="block text-xs font-semibold text-slate-300 mb-1.5">
                  Baud Rate Scanner
                </label>
                <select
                  value={cfg.scanner_baud_rate ?? 9600}
                  onChange={(e) =>
                    setCfg((p) => ({
                      ...p,
                      scanner_baud_rate: Number(e.target.value),
                    }))
                  }
                  className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-xs font-mono text-white focus:outline-none focus:border-indigo-500"
                >
                  <option value={9600}>9600</option>
                  <option value={115200}>115200</option>
                </select>
              </div>
            </>
          ) : (
            <div className="md:col-span-2">
              <label className="block text-xs font-semibold text-slate-300 mb-1.5">
                Kotak Uji Scan Barcode (USB HID)
              </label>
              <input
                type="text"
                value={scannerTestValue}
                onChange={(e) => setScannerTestValue(e.target.value)}
                placeholder="Fokuskan kursor di sini lalu tembak barcode..."
                className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-xs font-mono text-emerald-300 focus:outline-none focus:border-indigo-500"
              />
            </div>
          )}
        </div>
      </div>

      {saveMsg && (
        <div
          className={`px-4 py-2.5 rounded-xl border text-xs font-medium flex items-center gap-2 ${
            saveMsg.type === "ok"
              ? "bg-emerald-950/50 border-emerald-700/60 text-emerald-300"
              : "bg-rose-950/50 border-rose-700/60 text-rose-300"
          }`}
        >
          {saveMsg.type === "ok" && <CheckCircle2 className="w-4 h-4" />}
          {saveMsg.text}
        </div>
      )}

      <div className="flex justify-end">
        <button
          type="button"
          onClick={() => {
            setSaveMsg(null);
            saveConfigMutation.mutate();
          }}
          disabled={saveConfigMutation.isPending}
          className="px-5 py-2.5 rounded-xl bg-indigo-600 hover:bg-indigo-500 disabled:opacity-50 text-white text-xs font-semibold flex items-center gap-2 transition cursor-pointer shadow-lg shadow-indigo-950/60"
        >
          <Save className="w-4 h-4" />
          {saveConfigMutation.isPending
            ? "Menyimpan..."
            : "Simpan Konfigurasi Hardware"}
        </button>
      </div>
    </div>
  );
};
