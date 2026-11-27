import React from "react";
import { QueryClient, QueryClientProvider } from "@tanstack/react-query";
import { useAuthStore } from "./stores/authStore";
import { ProfileSelector } from "./components/profiles/ProfileSelector";
import { LoginScreen } from "./components/auth/LoginScreen";
import { MainLayout } from "./components/layout/MainLayout";
import "./App.css";

const queryClient = new QueryClient();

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
