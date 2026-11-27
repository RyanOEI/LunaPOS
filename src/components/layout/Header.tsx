import React from "react";
import { Database, LogOut, Shield, User } from "lucide-react";
import { useAuthStore } from "../../stores/authStore";

export const Header: React.FC = () => {
  const { currentProfile, session, logout, disconnectDb } = useAuthStore();

  return (
    <header className="h-16 bg-slate-900 border-b border-slate-800 px-6 flex items-center justify-between shrink-0">
      <div className="flex items-center gap-4">
        <div className="flex items-center gap-2">
          <div className="w-8 h-8 rounded-lg bg-indigo-600 flex items-center justify-center font-bold text-white shadow-md shadow-indigo-950">
            L
          </div>
          <span className="font-bold text-lg text-white tracking-tight">
            Luna<span className="text-indigo-400">POS</span>
          </span>
        </div>

        {currentProfile && (
          <div className="hidden md:flex items-center gap-2 px-3 py-1 rounded-lg bg-slate-800/80 border border-slate-700/80 text-xs text-slate-300">
            <Database className="w-3.5 h-3.5 text-emerald-400" />
            <span className="font-medium text-white">{currentProfile.profile_name}</span>
            <span className="text-slate-500">({currentProfile.database_name})</span>
          </div>
        )}
      </div>

      <div className="flex items-center gap-3">
        {session && (
          <div className="flex items-center gap-2.5 px-3 py-1.5 rounded-lg bg-slate-800 border border-slate-700">
            <div className="w-6 h-6 rounded-full bg-indigo-500/20 text-indigo-400 flex items-center justify-center">
              <User className="w-3.5 h-3.5" />
            </div>
            <div className="text-left">
              <div className="text-xs font-semibold text-white leading-tight">
                {session.full_name}
              </div>
              <div className="text-[10px] text-indigo-400 font-medium flex items-center gap-1">
                <Shield className="w-2.5 h-2.5" />
                {session.role_name}
              </div>
            </div>
          </div>
        )}

        <button
          onClick={disconnectDb}
          className="hidden sm:inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium text-slate-400 hover:text-white hover:bg-slate-800 border border-transparent hover:border-slate-700 transition"
          title="Tutup Database Aktif & Ganti Profil"
        >
          <Database className="w-3.5 h-3.5" />
          Ganti Profil
        </button>

        <button
          onClick={logout}
          className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium text-rose-400 hover:text-rose-300 hover:bg-rose-950/40 border border-rose-900/40 transition"
          title="Keluar dari sesi"
        >
          <LogOut className="w-3.5 h-3.5" />
          Keluar
        </button>
      </div>
    </header>
  );
};
