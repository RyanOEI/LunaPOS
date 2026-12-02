import { create } from "zustand";
import { queryClient } from "../lib/queryClient";
import { api } from "../lib/tauri";
import type { AppInitStatus, AuthSession, DatabaseProfile } from "../types/auth";

export type ScreenState = "profiles" | "login" | "app";

interface AuthState {
  currentProfile: DatabaseProfile | null;
  session: AuthSession | null;
  initStatus: AppInitStatus | null;
  screen: ScreenState;
  activeTab: string;

  setProfile: (profile: DatabaseProfile | null) => void;
  setSession: (session: AuthSession | null) => void;
  setInitStatus: (status: AppInitStatus | null) => void;
  setScreen: (screen: ScreenState) => void;
  setActiveTab: (tab: string) => void;

  hasPermission: (code: string) => boolean;
  logout: () => Promise<void>;
  disconnectDb: () => Promise<void>;
}

export const useAuthStore = create<AuthState>((set, get) => ({
  currentProfile: null,
  session: null,
  initStatus: null,
  screen: "profiles",
  activeTab: "dashboard",

  setProfile: (profile) => {
    if (profile?.id !== get().currentProfile?.id) {
      queryClient.clear();
    }
    set({ currentProfile: profile, activeTab: "dashboard" });
  },
  setSession: (session) => {
    if (session?.user_id !== get().session?.user_id) {
      queryClient.clear();
    }
    set({ session });
  },
  setInitStatus: (initStatus) => set({ initStatus }),
  setScreen: (screen) => set({ screen }),
  setActiveTab: (activeTab) => set({ activeTab }),

  hasPermission: (code: string) => {
    const session = get().session;
    if (!session) return false;
    if (session.role_name === "Super Admin") return true;
    return session.permissions.some(
      (p) => p.toLowerCase() === code.toLowerCase()
    );
  },

  logout: async () => {
    try {
      await api.authLogout();
    } catch (e) {
      console.error("Logout error", e);
    }
    queryClient.clear();
    set({ session: null, screen: "login", activeTab: "dashboard" });
  },

  disconnectDb: async () => {
    try {
      await api.dbDisconnect();
    } catch (e) {
      console.error("Disconnect error", e);
    }
    queryClient.clear();
    set({
      currentProfile: null,
      session: null,
      initStatus: null,
      screen: "profiles",
      activeTab: "dashboard",
    });
  },
}));
