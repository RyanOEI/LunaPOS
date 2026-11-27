import React, { useEffect, useState } from "react";
import {
  Database,
  Edit2,
  HardDrive,
  Loader2,
  Plus,
  Server,
  Trash2,
  Zap,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { useAuthStore } from "../../stores/authStore";
import type { DatabaseProfile } from "../../types/auth";
import { ProfileModal } from "./ProfileModal";

export const ProfileSelector: React.FC = () => {
  const [profiles, setProfiles] = useState<DatabaseProfile[]>([]);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);

  const [modalOpen, setModalOpen] = useState(false);
  const [editingProfile, setEditingProfile] = useState<DatabaseProfile | null>(
    null
  );

  const [connectingId, setConnectingId] = useState<string | null>(null);
  const [testResults, setTestResults] = useState<Record<string, string>>({});
  const [testingId, setTestingId] = useState<string | null>(null);

  const { setProfile, setInitStatus, setScreen } = useAuthStore();

  const loadProfiles = async () => {
    setLoading(true);
    setError(null);
    try {
      const data = await api.profileList();
      setProfiles(data);
    } catch (e: any) {
      setError(String(e || "Gagal memuat profil"));
    } finally {
      setLoading(false);
    }
  };

  useEffect(() => {
    loadProfiles();
  }, []);

  const handleSaveProfile = async (profile: DatabaseProfile) => {
    await api.profileSave(profile);
    await loadProfiles();
  };

  const handleDeleteProfile = async (id: string, name: string) => {
    if (!confirm(`Hapus profil koneksi "${name}"?`)) return;
    try {
      await api.profileDelete(id);
      await loadProfiles();
    } catch (e: any) {
      alert(`Gagal menghapus profil: ${e}`);
    }
  };

  const handleTestConnection = async (profile: DatabaseProfile) => {
    setTestingId(profile.id);
    try {
      const ok = await api.profileTestConnection(profile);
      setTestResults((prev) => ({
        ...prev,
        [profile.id]: ok ? "OK" : "FAILED",
      }));
    } catch (e) {
      setTestResults((prev) => ({
        ...prev,
        [profile.id]: "FAILED",
      }));
    } finally {
      setTestingId(null);
    }
  };

  const handleConnect = async (profile: DatabaseProfile) => {
    setConnectingId(profile.id);
    setError(null);
    try {
      const status = await api.dbConnect(profile.id);
      setProfile(profile);
      setInitStatus(status);
      setScreen("login");
    } catch (e: any) {
      setError(`Gagal menghubungkan database: ${e}`);
    } finally {
      setConnectingId(null);
    }
  };

  return (
    <div className="min-h-screen bg-slate-950 text-slate-100 flex flex-col items-center justify-center p-6">
      <div className="w-full max-w-3xl">
        {/* Header */}
        <div className="text-center mb-8">
          <div className="inline-flex items-center justify-center w-16 h-16 rounded-2xl bg-indigo-600/20 text-indigo-400 border border-indigo-500/30 mb-4 shadow-lg shadow-indigo-950/50">
            <Database className="w-8 h-8" />
          </div>
          <h1 className="text-3xl font-bold tracking-tight text-white">
            LunaPOS Database Manager
          </h1>
          <p className="mt-2 text-sm text-slate-400">
            Pilih atau konfigurasi profil koneksi PostgreSQL untuk memulai
          </p>
        </div>

        {error && (
          <div className="mb-6 p-4 rounded-xl bg-rose-950/60 border border-rose-800 text-rose-300 text-sm">
            {error}
          </div>
        )}

        {/* Profile List Card */}
        <div className="bg-slate-900 border border-slate-800 rounded-2xl shadow-xl overflow-hidden">
          <div className="p-5 border-b border-slate-800 flex items-center justify-between">
            <div className="flex items-center gap-2">
              <Server className="w-5 h-5 text-indigo-400" />
              <h2 className="font-semibold text-white">Profil Tersimpan</h2>
              <span className="text-xs px-2 py-0.5 rounded-full bg-slate-800 text-slate-400">
                {profiles.length}
              </span>
            </div>
            <button
              onClick={() => {
                setEditingProfile(null);
                setModalOpen(true);
              }}
              className="inline-flex items-center gap-1.5 px-3 py-1.5 text-xs font-semibold rounded-lg bg-indigo-600 hover:bg-indigo-500 text-white transition shadow-sm"
            >
              <Plus className="w-4 h-4" />
              Tambah Profil
            </button>
          </div>

          <div className="divide-y divide-slate-800/60">
            {loading ? (
              <div className="p-12 text-center text-slate-500 flex flex-col items-center gap-3">
                <Loader2 className="w-6 h-6 animate-spin text-indigo-400" />
                <span>Memuat profil database...</span>
              </div>
            ) : profiles.length === 0 ? (
              <div className="p-12 text-center text-slate-500">
                Belum ada profil koneksi. Klik "Tambah Profil" untuk membuat baru.
              </div>
            ) : (
              profiles.map((p) => {
                const isConnecting = connectingId === p.id;
                const isTesting = testingId === p.id;
                const testStatus = testResults[p.id];

                return (
                  <div
                    key={p.id}
                    className="p-5 hover:bg-slate-800/40 transition flex flex-col md:flex-row md:items-center justify-between gap-4"
                  >
                    <div className="space-y-1">
                      <div className="flex items-center gap-2">
                        <span className="font-semibold text-white">
                          {p.profile_name}
                        </span>
                        {testStatus === "OK" && (
                          <span className="text-[10px] uppercase font-bold px-2 py-0.5 rounded-full bg-emerald-950 text-emerald-400 border border-emerald-800">
                            Terkoneksi
                          </span>
                        )}
                        {testStatus === "FAILED" && (
                          <span className="text-[10px] uppercase font-bold px-2 py-0.5 rounded-full bg-rose-950 text-rose-400 border border-rose-800">
                            Gagal
                          </span>
                        )}
                      </div>
                      <div className="text-xs text-slate-400 flex flex-wrap items-center gap-x-4 gap-y-1">
                        <span className="flex items-center gap-1">
                          <HardDrive className="w-3.5 h-3.5 text-slate-500" />
                          {p.host}:{p.port}
                        </span>
                        <span className="text-slate-600">•</span>
                        <span>DB: <strong className="text-slate-300">{p.database_name}</strong></span>
                        <span className="text-slate-600">•</span>
                        <span>User: <strong className="text-slate-300">{p.username}</strong></span>
                      </div>
                    </div>

                    <div className="flex items-center gap-2 shrink-0">
                      <button
                        onClick={() => handleTestConnection(p)}
                        disabled={isTesting || isConnecting}
                        className="px-3 py-1.5 text-xs font-medium rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-300 border border-slate-700 transition flex items-center gap-1.5"
                      >
                        {isTesting ? (
                          <Loader2 className="w-3.5 h-3.5 animate-spin" />
                        ) : (
                          <Zap className="w-3.5 h-3.5 text-amber-400" />
                        )}
                        Uji
                      </button>

                      <button
                        onClick={() => {
                          setEditingProfile(p);
                          setModalOpen(true);
                        }}
                        disabled={isConnecting}
                        className="p-2 rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-300 border border-slate-700 transition"
                        title="Edit Profil"
                      >
                        <Edit2 className="w-3.5 h-3.5" />
                      </button>

                      <button
                        onClick={() => handleDeleteProfile(p.id, p.profile_name)}
                        disabled={isConnecting}
                        className="p-2 rounded-lg bg-slate-800 hover:bg-rose-950/60 text-slate-300 hover:text-rose-400 border border-slate-700 hover:border-rose-800 transition"
                        title="Hapus Profil"
                      >
                        <Trash2 className="w-3.5 h-3.5" />
                      </button>

                      <button
                        onClick={() => handleConnect(p)}
                        disabled={isConnecting}
                        className="px-4 py-1.5 text-xs font-semibold rounded-lg bg-emerald-600 hover:bg-emerald-500 text-white transition flex items-center gap-1.5 shadow-sm"
                      >
                        {isConnecting && (
                          <Loader2 className="w-3.5 h-3.5 animate-spin" />
                        )}
                        Hubungkan
                      </button>
                    </div>
                  </div>
                );
              })
            )}
          </div>
        </div>

        {/* Footer info */}
        <div className="mt-6 text-center text-xs text-slate-500">
          Profil disimpan lokal dengan enkripsi AES-256-GCM di direktori konfigurasi aplikasi.
        </div>
      </div>

      <ProfileModal
        isOpen={modalOpen}
        onClose={() => {
          setModalOpen(false);
          setEditingProfile(null);
        }}
        onSave={handleSaveProfile}
        initialProfile={editingProfile}
      />
    </div>
  );
};
