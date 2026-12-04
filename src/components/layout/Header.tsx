import React, { useState } from "react";
import { Database, LogOut, Pencil, Shield, User } from "lucide-react";
import { useAuthStore } from "../../stores/authStore";
import { UserProfileModal } from "../auth/UserProfileModal";

export const Header: React.FC = () => {
  const { currentProfile, session, logout } = useAuthStore();
  const [profileModalOpen, setProfileModalOpen] = useState(false);

  return (
    <header className="h-16 bg-slate-900 border-b border-slate-800 px-6 flex items-center justify-between shrink-0">
      <div className="flex items-center gap-4">
        <div className="flex items-center gap-2">
          <div className="w-8 h-8 rounded-lg bg-indigo-600 flex items-center justify-center font-bold text-white">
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
          <button
            type="button"
            onClick={() => setProfileModalOpen(true)}
            title="Kelola Profil Saya"
            className="flex items-center gap-2.5 px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700/80 border border-slate-700 hover:border-indigo-500/50 transition cursor-pointer group"
          >
            <div className="w-6 h-6 rounded-full bg-indigo-500/20 text-indigo-400 flex items-center justify-center">
              <User className="w-3.5 h-3.5" />
            </div>
            <div className="text-left">
              <div className="text-xs font-semibold text-white leading-tight flex items-center gap-1.5">
                <span>{session.full_name}</span>
                <Pencil className="w-2.5 h-2.5 text-slate-500 group-hover:text-indigo-400 transition" />
              </div>
              <div className="text-[10px] text-indigo-400 font-medium flex items-center gap-1">
                <Shield className="w-2.5 h-2.5" />
                {session.role_name}
              </div>
            </div>
          </button>
        )}

        <button
          onClick={logout}
          className="inline-flex items-center gap-1.5 px-3 py-1.5 rounded-lg text-xs font-medium text-rose-400 hover:text-rose-300 hover:bg-rose-950/40 border border-rose-900/40 transition cursor-pointer"
          title="Keluar dari sesi"
        >
          <LogOut className="w-3.5 h-3.5" />
          Keluar
        </button>
      </div>

      <UserProfileModal
        isOpen={profileModalOpen}
        onClose={() => setProfileModalOpen(false)}
      />
    </header>
  );
};
