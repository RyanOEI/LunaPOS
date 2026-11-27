import React, { useEffect, useState } from "react";
import { useMutation, useQueryClient } from "@tanstack/react-query";
import {
  CheckCircle2,
  Cpu,
  HardDriveDownload,
  Printer,
  RefreshCw,
  Save,
  ScanBarcode,
  Usb,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { useAuthStore } from "../../stores/authStore";
import type { StoreSettings } from "../../types/auth";
import type { HardwareTestResult } from "../../types/pos";
import type { AvailableHardwareDevices, PrinterConfig } from "../../types/reports";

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
  };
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
  const [printFeedback, setPrintFeedback] = useState<HardwareTestResult | null>(null);
  const [drawerFeedback, setDrawerFeedback] = useState<HardwareTestResult | null>(null);
  const [saveMsg, setSaveMsg] = useState<{ type: "ok" | "err"; text: string } | null>(
    null
  );
  const [scannerTestValue, setScannerTestValue] = useState("");

  useEffect(() => {
    setCfg(parseInitialConfig(settings.default_printer_config));
  }, [settings.default_printer_config]);

  const scanDevicesMutation = useMutation({
    mutationFn: () => api.hardwareListDevices(),
    onSuccess: (res) => setDevices(res),
  });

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
        tax_rate_percent: settings.tax_rate_percent,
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
      void queryClient.invalidateQueries({ queryKey: ["store-settings"] });
      void queryClient.invalidateQueries({ queryKey: ["pos-store-config"] });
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
                Mendukung USB (VID:PID), Serial/COM, dan LAN TCP Port 9100
              </p>
            </div>
          </div>

          <div className="flex items-center gap-2">
            {hasPermission("hardware.manage") && (
              <button
                type="button"
                onClick={() => scanDevicesMutation.mutate()}
                disabled={scanDevicesMutation.isPending}
                className="px-3 py-1.5 rounded-xl bg-slate-800 hover:bg-slate-700 border border-slate-700 text-xs font-semibold text-slate-200 flex items-center gap-1.5 cursor-pointer"
              >
                <RefreshCw
                  className={`w-3.5 h-3.5 ${
                    scanDevicesMutation.isPending ? "animate-spin" : ""
                  }`}
                />
                Scan Port / USB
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

        {/* Interface selector */}
        <div className="grid grid-cols-1 md:grid-cols-3 gap-3">
          {(
            [
              { id: "LAN", title: "LAN (TCP 9100)", sub: "Printer jaringan Ethernet/WiFi" },
              { id: "USB", title: "USB (VID:PID)", sub: "Printer thermal USB langsung" },
              { id: "SERIAL", title: "Serial / COM", sub: "Port RS-232 / Virtual COM" },
            ] as const
          ).map((iface) => (
            <button
              key={iface.id}
              type="button"
              onClick={() =>
                setCfg((p) => ({
                  ...p,
                  interface_type: iface.id,
                  endpoint:
                    p.interface_type === iface.id
                      ? p.endpoint
                      : iface.id === "LAN"
                      ? "192.168.1.100:9100"
                      : iface.id === "USB"
                      ? "04b8:0202"
                      : "/dev/ttyUSB0",
                }))
              }
              className={`p-3.5 rounded-xl border text-left transition cursor-pointer ${
                cfg.interface_type === iface.id
                  ? "bg-indigo-600/15 border-indigo-500 text-white"
                  : "bg-slate-950 border-slate-800 text-slate-400 hover:border-slate-700"
              }`}
            >
              <div className="text-xs font-bold">{iface.title}</div>
              <div className="text-[11px] text-slate-400 mt-0.5">{iface.sub}</div>
            </button>
          ))}
        </div>

        <div className="grid grid-cols-1 md:grid-cols-3 gap-4">
          <div className="md:col-span-2">
            <label className="block text-xs font-semibold text-slate-300 mb-1.5">
              Endpoint / Alamat Perangkat
            </label>
            <input
              type="text"
              value={cfg.endpoint}
              onChange={(e) => setCfg((p) => ({ ...p, endpoint: e.target.value }))}
              placeholder={endpointPlaceholder}
              className="w-full px-3.5 py-2 rounded-xl bg-slate-950 border border-slate-800 text-sm font-mono text-white focus:outline-none focus:border-indigo-500"
            />
          </div>

          {cfg.interface_type === "SERIAL" ? (
            <div>
              <label className="block text-xs font-semibold text-slate-300 mb-1.5">
                Baud Rate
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
          ) : (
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
          )}
        </div>

        {cfg.interface_type === "SERIAL" && (
          <div className="flex items-center gap-2">
            <span className="text-xs font-semibold text-slate-300 mr-2">
              Lebar Kertas:
            </span>
            {([58, 80] as const).map((w) => (
              <button
                key={w}
                type="button"
                onClick={() => setCfg((p) => ({ ...p, paper_width: w }))}
                className={`px-3 py-1.5 rounded-lg border text-xs font-semibold cursor-pointer ${
                  cfg.paper_width === w
                    ? "bg-indigo-600 text-white border-indigo-500"
                    : "bg-slate-950 text-slate-400 border-slate-800"
                }`}
              >
                {w}mm
              </button>
            ))}
          </div>
        )}

        {devices && (
          <div className="p-3 rounded-xl bg-slate-950 border border-slate-800 space-y-2 text-xs">
            <div className="font-semibold text-slate-300 flex items-center gap-1.5">
              <Usb className="w-3.5 h-3.5 text-indigo-400" />
              Perangkat Terdeteksi (klik untuk mengisi endpoint):
            </div>
            <div className="flex flex-wrap gap-1.5">
              {devices.serial_ports.map((sp) => (
                <button
                  key={sp}
                  type="button"
                  onClick={() =>
                    setCfg((p) => ({
                      ...p,
                      interface_type: "SERIAL",
                      endpoint: sp,
                    }))
                  }
                  className="px-2 py-1 rounded bg-slate-900 hover:bg-slate-800 border border-slate-700 font-mono text-[11px] text-emerald-300 cursor-pointer"
                >
                  SERIAL: {sp}
                </button>
              ))}
              {devices.usb_devices.slice(0, 10).map((usb) => (
                <button
                  key={usb}
                  type="button"
                  onClick={() =>
                    setCfg((p) => ({
                      ...p,
                      interface_type: "USB",
                      endpoint: usb,
                    }))
                  }
                  className="px-2 py-1 rounded bg-slate-900 hover:bg-slate-800 border border-slate-700 font-mono text-[11px] text-indigo-300 cursor-pointer"
                >
                  USB: {usb}
                </button>
              ))}
              {devices.serial_ports.length === 0 &&
                devices.usb_devices.length === 0 && (
                  <span className="text-slate-500">
                    Tidak ada port serial/USB terdeteksi — mode simulasi aktif.
                  </span>
                )}
            </div>
          </div>
        )}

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
