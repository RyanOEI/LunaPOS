import React, { useEffect, useState } from "react";
import { AlertCircle, CheckCircle2, Loader2, X, XCircle } from "lucide-react";
import { api } from "../../lib/tauri";
import type { DatabaseProfile } from "../../types/auth";

interface ProfileModalProps {
  isOpen: boolean;
  onClose: () => void;
  onSave: (profile: DatabaseProfile) => Promise<void>;
  initialProfile?: DatabaseProfile | null;
}

const createDefaultProfile = (): DatabaseProfile => ({
  id: crypto.randomUUID(),
  profile_name: "",
  host: "127.0.0.1",
  port: 5432,
  username: "LunaPOS",
  password: "",
  database_name: "lunapos_db",
});

export const ProfileModal: React.FC<ProfileModalProps> = ({
  isOpen,
  onClose,
  onSave,
  initialProfile,
}) => {
  const [profile, setProfile] = useState<DatabaseProfile>(() =>
    initialProfile ? { ...initialProfile } : createDefaultProfile()
  );

  const [testing, setTesting] = useState(false);
  const [testResult, setTestResult] = useState<{
    ok: boolean;
    message: string;
  } | null>(null);
  const [saving, setSaving] = useState(false);
  const [saveError, setSaveError] = useState<string | null>(null);

  useEffect(() => {
    if (!isOpen) return;
    setProfile(initialProfile ? { ...initialProfile } : createDefaultProfile());
    setTestResult(null);
    setSaveError(null);
  }, [initialProfile, isOpen]);

  if (!isOpen) return null;

  const handleTest = async () => {
    setTesting(true);
    setTestResult(null);
    setSaveError(null);
    try {
      const ok = await api.profileTestConnection(profile);
      if (ok) {
        setTestResult({
          ok: true,
          message: "Koneksi ke PostgreSQL server berhasil!",
        });
      } else {
        setTestResult({
          ok: false,
          message: "Gagal terhubung ke PostgreSQL server.",
        });
      }
    } catch (e: unknown) {
      setTestResult({
        ok: false,
        message: typeof e === "string" ? e : String(e || "Error koneksi"),
      });
    } finally {
      setTesting(false);
    }
  };

  const handleSubmit = async (e: React.FormEvent) => {
    e.preventDefault();
    setSaveError(null);

    const trimmedName = profile.profile_name.trim();
    const trimmedHost = profile.host.trim();
    const trimmedUsername = profile.username.trim();
    const trimmedDbName = profile.database_name.trim();

    if (!trimmedName) {
      setSaveError("Nama profil wajib diisi.");
      return;
    }
    if (!trimmedHost) {
      setSaveError("Host / IP server wajib diisi.");
      return;
    }
    if (!Number.isInteger(profile.port) || profile.port < 1 || profile.port > 65535) {
      setSaveError("Port harus berupa angka antara 1 dan 65535.");
      return;
    }
    if (!trimmedUsername) {
      setSaveError("Username database wajib diisi.");
      return;
    }
    if (!/^[A-Za-z0-9_]{1,63}$/.test(trimmedDbName)) {
      setSaveError(
        "Nama database wajib diisi (1-63 karakter, hanya huruf ASCII, angka, dan garis bawah _)."
      );
      return;
    }

    setSaving(true);
    try {
      await onSave({
        ...profile,
        profile_name: trimmedName,
        host: trimmedHost,
        username: trimmedUsername,
        database_name: trimmedDbName,
      });
      onClose();
    } catch (e: unknown) {
      setSaveError(
        typeof e === "string" ? e : e instanceof Error ? e.message : String(e)
      );
    } finally {
      setSaving(false);
    }
  };

  return (
    <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/60 backdrop-blur-xs p-4">
      <div className="w-full max-w-lg rounded-xl bg-slate-900 border border-slate-800 shadow-2xl p-6 text-slate-100">
        <div className="flex items-center justify-between pb-4 border-b border-slate-800">
          <h2 className="text-lg font-semibold">
            {initialProfile ? "Edit Profil Database" : "Tambah Profil Database"}
          </h2>
          <button
            onClick={onClose}
            className="p-1 rounded-md text-slate-400 hover:text-white hover:bg-slate-800 transition"
          >
            <X className="w-5 h-5" />
          </button>
        </div>

        <form onSubmit={handleSubmit} className="mt-4 space-y-4">
          <div>
            <label className="block text-xs font-medium text-slate-400 mb-1">
              Nama Profil
            </label>
            <input
              type="text"
              required
              value={profile.profile_name}
              onChange={(e) =>
                setProfile({ ...profile, profile_name: e.target.value })
              }
              placeholder="Contoh: Server Toko Utama"
              className="w-full rounded-lg bg-slate-800 border border-slate-700 px-3 py-2 text-sm text-white focus:outline-none focus:border-indigo-500"
            />
          </div>

          <div className="grid grid-cols-3 gap-3">
            <div className="col-span-2">
              <label className="block text-xs font-medium text-slate-400 mb-1">
                Host / IP Server
              </label>
              <input
                type="text"
                required
                value={profile.host}
                onChange={(e) =>
                  setProfile({ ...profile, host: e.target.value })
                }
                placeholder="127.0.0.1"
                className="w-full rounded-lg bg-slate-800 border border-slate-700 px-3 py-2 text-sm text-white focus:outline-none focus:border-indigo-500"
              />
            </div>
            <div>
              <label className="block text-xs font-medium text-slate-400 mb-1">
                Port
              </label>
              <input
                type="number"
                required
                value={profile.port}
                onChange={(e) =>
                  setProfile({ ...profile, port: parseInt(e.target.value) || 5432 })
                }
                className="w-full rounded-lg bg-slate-800 border border-slate-700 px-3 py-2 text-sm text-white focus:outline-none focus:border-indigo-500"
              />
            </div>
          </div>

          <div className="grid grid-cols-2 gap-3">
            <div>
              <label className="block text-xs font-medium text-slate-400 mb-1">
                Username Database
              </label>
              <input
                type="text"
                required
                value={profile.username}
                onChange={(e) =>
                  setProfile({ ...profile, username: e.target.value })
                }
                className="w-full rounded-lg bg-slate-800 border border-slate-700 px-3 py-2 text-sm text-white focus:outline-none focus:border-indigo-500"
              />
            </div>
            <div>
              <label className="block text-xs font-medium text-slate-400 mb-1">
                Password
              </label>
              <input
                type="password"
                value={profile.password}
                onChange={(e) =>
                  setProfile({ ...profile, password: e.target.value })
                }
                placeholder="Password DB"
                className="w-full rounded-lg bg-slate-800 border border-slate-700 px-3 py-2 text-sm text-white focus:outline-none focus:border-indigo-500"
              />
            </div>
          </div>

          <div>
            <label className="block text-xs font-medium text-slate-400 mb-1">
              Nama Database (Otomatis dibuat jika belum ada)
            </label>
            <input
              type="text"
              required
              value={profile.database_name}
              onChange={(e) =>
                setProfile({ ...profile, database_name: e.target.value })
              }
              placeholder="lunapos_db"
              className="w-full rounded-lg bg-slate-800 border border-slate-700 px-3 py-2 text-sm text-white focus:outline-none focus:border-indigo-500"
            />
          </div>

          {saveError && (
            <div className="p-3 rounded-lg text-xs flex items-center gap-2 bg-rose-950/60 text-rose-300 border border-rose-800">
              <AlertCircle className="w-4 h-4 shrink-0" />
              <span>{saveError}</span>
            </div>
          )}

          {testResult && (
            <div
              className={`p-3 rounded-lg text-xs flex items-center gap-2 ${
                testResult.ok
                  ? "bg-emerald-950/60 text-emerald-300 border border-emerald-800"
                  : "bg-rose-950/60 text-rose-300 border border-rose-800"
              }`}
            >
              {testResult.ok ? (
                <CheckCircle2 className="w-4 h-4 shrink-0" />
              ) : (
                <XCircle className="w-4 h-4 shrink-0" />
              )}
              <span>{testResult.message}</span>
            </div>
          )}

          <div className="flex items-center justify-between pt-3 border-t border-slate-800">
            <button
              type="button"
              onClick={handleTest}
              disabled={testing}
              className="px-3 py-2 text-xs font-medium rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-200 border border-slate-700 transition flex items-center gap-1.5"
            >
              {testing && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
              Uji Koneksi
            </button>

            <div className="flex gap-2">
              <button
                type="button"
                onClick={onClose}
                className="px-4 py-2 text-xs font-medium rounded-lg bg-transparent hover:bg-slate-800 text-slate-400 hover:text-white transition"
              >
                Batal
              </button>
              <button
                type="submit"
                disabled={saving}
                className="px-4 py-2 text-xs font-medium rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white font-semibold transition flex items-center gap-1.5"
              >
                {saving && <Loader2 className="w-3.5 h-3.5 animate-spin" />}
                Simpan
              </button>
            </div>
          </div>
        </form>
      </div>
    </div>
  );
};
