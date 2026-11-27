import React, { useState } from "react";
import { ArrowLeft, Database, KeyRound, Loader2, Lock, User } from "lucide-react";
import { api } from "../../lib/tauri";
import { useAuthStore } from "../../stores/authStore";
import { ChangePasswordModal } from "./ChangePasswordModal";

export const LoginScreen: React.FC = () => {
  const { currentProfile, initStatus, setSession, setScreen, disconnectDb } =
    useAuthStore();

  const [username, setUsername] = useState("admin");
  const [password, setPassword] = useState("admin123");
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [showPasswordModal, setShowPasswordModal] = useState(false);

  const handleLogin = async (e: React.FormEvent) => {
    e.preventDefault();
    setLoading(true);
    setError(null);

    try {
      const session = await api.authLogin({ username, password });
      setSession(session);

      if (session.must_change_password) {
        setShowPasswordModal(true);
      } else {
        setScreen("app");
      }
    } catch (e: any) {
      setError(String(e || "Login gagal"));
    } finally {
      setLoading(false);
    }
  };

  const handlePasswordChanged = () => {
    setShowPasswordModal(false);
    setScreen("app");
  };

  return (
    <div className="min-h-screen bg-slate-950 text-slate-100 flex flex-col items-center justify-center p-6">
      <div className="w-full max-w-md">
        {/* Active Profile Banner */}
        {currentProfile && (
          <div className="mb-6 p-3.5 rounded-xl bg-slate-900 border border-slate-800 flex items-center justify-between shadow-md">
            <div className="flex items-center gap-2.5 overflow-hidden">
              <div className="p-2 rounded-lg bg-emerald-950/80 text-emerald-400 border border-emerald-800 shrink-0">
                <Database className="w-4 h-4" />
              </div>
              <div className="truncate">
                <div className="text-xs font-semibold text-white truncate">
                  {currentProfile.profile_name}
                </div>
                <div className="text-[11px] text-slate-400 truncate">
                  {currentProfile.host}:{currentProfile.port} / {currentProfile.database_name}
                </div>
              </div>
            </div>

            <button
              onClick={disconnectDb}
              className="text-xs font-medium px-2.5 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-300 hover:text-white transition shrink-0 flex items-center gap-1 border border-slate-700"
            >
              <ArrowLeft className="w-3 h-3" />
              Ganti DB
            </button>
          </div>
        )}

        {/* Database Auto-init Banner Notice (if DB was newly created/seeded) */}
        {initStatus && initStatus.database_created && (
          <div className="mb-4 p-3 rounded-lg bg-emerald-950/60 border border-emerald-800 text-emerald-300 text-xs">
            ✨ Database <strong>{currentProfile?.database_name}</strong> baru saja dibuat otomatis dan diinisialisasi dengan 30 tabel & data Super Admin.
          </div>
        )}

        {/* Login Card */}
        <div className="bg-slate-900 border border-slate-800 rounded-2xl shadow-2xl p-8">
          <div className="text-center mb-6">
            <div className="inline-flex items-center justify-center w-14 h-14 rounded-2xl bg-indigo-600/20 text-indigo-400 border border-indigo-500/30 mb-3 shadow-lg shadow-indigo-950/50">
              <Lock className="w-7 h-7" />
            </div>
            <h1 className="text-2xl font-bold text-white tracking-tight">
              Masuk ke LunaPOS
            </h1>
            <p className="text-xs text-slate-400 mt-1">
              Gunakan akun Anda untuk mengakses sistem kasir & inventory
            </p>
          </div>

          {error && (
            <div className="mb-4 p-3 rounded-lg bg-rose-950/60 border border-rose-800 text-rose-300 text-xs">
              {error}
            </div>
          )}

          <form onSubmit={handleLogin} className="space-y-4">
            <div>
              <label className="block text-xs font-medium text-slate-300 mb-1">
                Username
              </label>
              <div className="relative">
                <div className="absolute inset-y-0 left-0 pl-3 flex items-center pointer-events-none text-slate-500">
                  <User className="w-4 h-4" />
                </div>
                <input
                  type="text"
                  required
                  value={username}
                  onChange={(e) => setUsername(e.target.value)}
                  placeholder="admin"
                  className="w-full rounded-xl bg-slate-800 border border-slate-700 pl-9 pr-3 py-2.5 text-sm text-white focus:outline-none focus:border-indigo-500"
                />
              </div>
            </div>

            <div>
              <label className="block text-xs font-medium text-slate-300 mb-1">
                Password
              </label>
              <div className="relative">
                <div className="absolute inset-y-0 left-0 pl-3 flex items-center pointer-events-none text-slate-500">
                  <KeyRound className="w-4 h-4" />
                </div>
                <input
                  type="password"
                  required
                  value={password}
                  onChange={(e) => setPassword(e.target.value)}
                  placeholder="••••••••"
                  className="w-full rounded-xl bg-slate-800 border border-slate-700 pl-9 pr-3 py-2.5 text-sm text-white focus:outline-none focus:border-indigo-500"
                />
              </div>
            </div>

            <button
              type="submit"
              disabled={loading}
              className="w-full py-3 px-4 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-white font-semibold text-sm transition flex items-center justify-center gap-2 shadow-lg shadow-indigo-950/40 mt-6 cursor-pointer"
            >
              {loading && <Loader2 className="w-4 h-4 animate-spin" />}
              Masuk Sistem
            </button>
          </form>

          <div className="mt-6 pt-4 border-t border-slate-800/80 text-center">
            <span className="text-[11px] text-slate-500">
              Default Super Admin: <strong>admin</strong> / <strong>admin123</strong>
            </span>
          </div>
        </div>
      </div>

      <ChangePasswordModal
        isOpen={showPasswordModal}
        onSuccess={handlePasswordChanged}
      />
    </div>
  );
};
