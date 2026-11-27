import { create } from "zustand";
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

  setProfile: (profile) => set({ currentProfile: profile }),
  setSession: (session) => set({ session }),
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
    set({ session: null, screen: "login" });
  },

  disconnectDb: async () => {
    try {
      await api.dbDisconnect();
    } catch (e) {
      console.error("Disconnect error", e);
    }
    set({
      currentProfile: null,
      session: null,
      initStatus: null,
      screen: "profiles",
    });
  },
}));
