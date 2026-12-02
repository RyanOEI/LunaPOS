import React from "react";
import { QueryClientProvider } from "@tanstack/react-query";
import { queryClient } from "./lib/queryClient";
import { useAuthStore } from "./stores/authStore";
import { ProfileSelector } from "./components/profiles/ProfileSelector";
import { LoginScreen } from "./components/auth/LoginScreen";
import { MainLayout } from "./components/layout/MainLayout";
import "./App.css";

export const AppContent: React.FC = () => {
  const { screen } = useAuthStore();

  switch (screen) {
    case "profiles":
      return <ProfileSelector />;
    case "login":
      return <LoginScreen />;
    case "app":
      return <MainLayout />;
    default:
      return <ProfileSelector />;
  }
};

export default function App() {
  return (
    <QueryClientProvider client={queryClient}>
      <AppContent />
    </QueryClientProvider>
  );
}
