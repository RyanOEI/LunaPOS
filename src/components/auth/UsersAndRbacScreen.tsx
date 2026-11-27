import React, { useMemo, useState } from "react";
import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import {
  Check,
  Edit3,
  KeyRound,
  Lock,
  Plus,
  Search,
  Shield,
  ShieldAlert,
  ShieldCheck,
  Trash2,
  UserCheck,
  UserPlus,
  Users,
  UserX,
  X,
} from "lucide-react";
import { api } from "../../lib/tauri";
import { useAuthStore } from "../../stores/authStore";
import type {
  PermissionRecord,
  RoleWithPermissions,
  UserListItem,
} from "../../types/auth";

type SubTab = "users" | "roles";

export const UsersAndRbacScreen: React.FC = () => {
  const queryClient = useQueryClient();
  const { session, hasPermission } = useAuthStore();

  const canViewUsers =
    hasPermission("users.view") || hasPermission("users.manage");
  const canManageUsers = hasPermission("users.manage");
  const canViewRbac =
    hasPermission("rbac.view") || hasPermission("rbac.manage");
  const canManageRbac = hasPermission("rbac.manage");

  const defaultTab: SubTab = canViewUsers ? "users" : "roles";
  const [activeTab, setActiveTab] = useState<SubTab>(defaultTab);
  const [feedback, setFeedback] = useState<{
    type: "ok" | "err";
    text: string;
  } | null>(null);

  // Filters for Users tab
  const [userSearch, setUserSearch] = useState("");
  const [userRoleFilter, setUserRoleFilter] = useState("ALL");
  const [userStatusFilter, setUserStatusFilter] = useState<
    "ALL" | "ACTIVE" | "INACTIVE"
  >("ALL");

  // User Create / Edit / Reset Password modal states
  const [userModalOpen, setUserModalOpen] = useState(false);
  const [editingUser, setEditingUser] = useState<UserListItem | null>(null);
  const [uUsername, setUUsername] = useState("");
  const [uFullName, setUFullName] = useState("");
  const [uEmail, setUEmail] = useState("");
  const [uPhone, setUPhone] = useState("");
  const [uPassword, setUPassword] = useState("");
  const [uRoleId, setURoleId] = useState("");
  const [uIsActive, setUIsActive] = useState(true);
  const [uMustChangePwd, setUMustChangePwd] = useState(true);
  const [userFormError, setUserFormError] = useState<string | null>(null);

  const [resetTarget, setResetTarget] = useState<UserListItem | null>(null);
  const [resetPassword, setResetPassword] = useState("");
  const [resetConfirm, setResetConfirm] = useState("");
  const [resetError, setResetError] = useState<string | null>(null);

  // Role Create / Edit modal states
  const [roleModalOpen, setRoleModalOpen] = useState(false);
  const [editingRole, setEditingRole] = useState<RoleWithPermissions | null>(
    null
  );
  const [rName, setRName] = useState("");
  const [rDesc, setRDesc] = useState("");
  const [rPermIds, setRPermIds] = useState<string[]>([]);
  const [roleFormError, setRoleFormError] = useState<string | null>(null);

  const showFeedback = (type: "ok" | "err", text: string) => {
    setFeedback({ type, text });
    window.setTimeout(() => {
      setFeedback((curr) => (curr?.text === text ? null : curr));
    }, 4500);
  };

  // Queries
  const usersQuery = useQuery<UserListItem[]>({
    queryKey: ["rbac-users"],
    queryFn: () => api.userList(),
    enabled: canViewUsers,
  });

  const rolesQuery = useQuery<RoleWithPermissions[]>({
    queryKey: ["rbac-roles"],
    queryFn: () => api.roleList(),
    enabled: canViewUsers || canViewRbac,
  });

  const permissionsQuery = useQuery<PermissionRecord[]>({
    queryKey: ["rbac-permissions"],
    queryFn: () => api.permissionList(),
    enabled: canViewRbac,
  });

  const roles = rolesQuery.data ?? [];
  const permissions = permissionsQuery.data ?? [];

  const permissionsByModule = useMemo(() => {
    const groups: Record<string, PermissionRecord[]> = {};
    for (const p of permissions) {
      if (!groups[p.module]) groups[p.module] = [];
      groups[p.module].push(p);
    }
    return Object.entries(groups).sort(([a], [b]) => a.localeCompare(b));
  }, [permissions]);

  const filteredUsers = useMemo(() => {
    const q = userSearch.trim().toLowerCase();
    return (usersQuery.data ?? []).filter((u) => {
      if (userRoleFilter !== "ALL" && u.role_id !== userRoleFilter) return false;
      if (userStatusFilter === "ACTIVE" && !u.is_active) return false;
      if (userStatusFilter === "INACTIVE" && u.is_active) return false;
      if (!q) return true;
      return (
        u.username.toLowerCase().includes(q) ||
        u.full_name.toLowerCase().includes(q) ||
        (u.email ?? "").toLowerCase().includes(q) ||
        (u.phone ?? "").toLowerCase().includes(q) ||
        u.role_name.toLowerCase().includes(q)
      );
    });
  }, [usersQuery.data, userSearch, userRoleFilter, userStatusFilter]);

  // Mutations
  const createUserMutation = useMutation({
    mutationFn: () =>
      api.userCreate({
        username: uUsername.trim(),
        full_name: uFullName.trim(),
        email: uEmail.trim() || null,
        phone: uPhone.trim() || null,
        password: uPassword,
        role_id: uRoleId,
        is_active: uIsActive,
        must_change_password: uMustChangePwd,
      }),
    onSuccess: (created) => {
      queryClient.invalidateQueries({ queryKey: ["rbac-users"] });
      queryClient.invalidateQueries({ queryKey: ["rbac-roles"] });
      setUserModalOpen(false);
      showFeedback("ok", `Pengguna "${created.username}" berhasil dibuat.`);
    },
    onError: (err) => setUserFormError(String(err)),
  });

  const updateUserMutation = useMutation({
    mutationFn: ({
      id,
      data,
    }: {
      id: string;
      data: {
        full_name: string;
        email: string | null;
        phone: string | null;
        role_id: string;
        is_active: boolean;
      };
    }) => api.userUpdate(id, data),
    onSuccess: (updated) => {
      queryClient.invalidateQueries({ queryKey: ["rbac-users"] });
      queryClient.invalidateQueries({ queryKey: ["rbac-roles"] });
      setUserModalOpen(false);
      showFeedback(
        "ok",
        `Data pengguna "${updated.username}" berhasil diperbarui.`
      );
    },
    onError: (err) => setUserFormError(String(err)),
  });

  const toggleActiveMutation = useMutation({
    mutationFn: (u: UserListItem) =>
      api.userUpdate(u.id, {
        full_name: u.full_name,
        email: u.email ?? null,
        phone: u.phone ?? null,
        role_id: u.role_id,
        is_active: !u.is_active,
      }),
    onSuccess: (updated) => {
      queryClient.invalidateQueries({ queryKey: ["rbac-users"] });
      showFeedback(
        "ok",
        `Akun "${updated.username}" sekarang ${
          updated.is_active ? "Aktif" : "Nonaktif"
        }.`
      );
    },
    onError: (err) => showFeedback("err", String(err)),
  });

  const resetPwdMutation = useMutation({
    mutationFn: () => {
      if (!resetTarget) throw new Error("Target pengguna tidak dipilih");
      return api.userResetPassword(resetTarget.id, {
        new_password: resetPassword,
      });
    },
    onSuccess: (updated) => {
      queryClient.invalidateQueries({ queryKey: ["rbac-users"] });
      setResetTarget(null);
      setResetPassword("");
      setResetConfirm("");
      showFeedback(
        "ok",
        `Password "${updated.username}" direset (wajib ganti saat login berikutnya).`
      );
    },
    onError: (err) => setResetError(String(err)),
  });

  const createRoleMutation = useMutation({
    mutationFn: () =>
      api.roleCreate({
        name: rName.trim(),
        description: rDesc.trim() || null,
        permission_ids: rPermIds,
      }),
    onSuccess: (created) => {
      queryClient.invalidateQueries({ queryKey: ["rbac-roles"] });
      setRoleModalOpen(false);
      showFeedback("ok", `Role "${created.name}" berhasil dibuat.`);
    },
    onError: (err) => setRoleFormError(String(err)),
  });

  const updateRoleMutation = useMutation({
    mutationFn: () => {
      if (!editingRole) throw new Error("Role tidak dipilih");
      return api.roleUpdate(editingRole.id, {
        name: rName.trim(),
        description: rDesc.trim() || null,
        permission_ids: rPermIds,
      });
    },
    onSuccess: (updated) => {
      queryClient.invalidateQueries({ queryKey: ["rbac-roles"] });
      queryClient.invalidateQueries({ queryKey: ["rbac-users"] });
      setRoleModalOpen(false);
      showFeedback("ok", `Role "${updated.name}" berhasil diperbarui.`);
    },
    onError: (err) => setRoleFormError(String(err)),
  });

  const deleteRoleMutation = useMutation({
    mutationFn: (role: RoleWithPermissions) => api.roleDelete(role.id),
    onSuccess: (_res, role) => {
      queryClient.invalidateQueries({ queryKey: ["rbac-roles"] });
      showFeedback("ok", `Role "${role.name}" berhasil dihapus.`);
    },
    onError: (err) => showFeedback("err", String(err)),
  });

  // Modal openers
  const openCreateUser = () => {
    setEditingUser(null);
    setUUsername("");
    setUFullName("");
    setUEmail("");
    setUPhone("");
    setUPassword("");
    setURoleId(roles[0]?.id ?? "");
    setUIsActive(true);
    setUMustChangePwd(true);
    setUserFormError(null);
    setUserModalOpen(true);
  };

  const openEditUser = (u: UserListItem) => {
    setEditingUser(u);
    setUUsername(u.username);
    setUFullName(u.full_name);
    setUEmail(u.email ?? "");
    setUPhone(u.phone ?? "");
    setUPassword("");
    setURoleId(u.role_id);
    setUIsActive(u.is_active);
    setUMustChangePwd(u.must_change_password);
    setUserFormError(null);
    setUserModalOpen(true);
  };

  const openCreateRole = () => {
    setEditingRole(null);
    setRName("");
    setRDesc("");
    setRPermIds([]);
    setRoleFormError(null);
    setRoleModalOpen(true);
  };

  const openEditRole = (role: RoleWithPermissions) => {
    setEditingRole(role);
    setRName(role.name);
    setRDesc(role.description ?? "");
    setRPermIds([...role.permission_ids]);
    setRoleFormError(null);
    setRoleModalOpen(true);
  };

  const togglePermId = (id: string) => {
    if (editingRole?.is_system) return;
    setRPermIds((prev) =>
      prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]
    );
  };

  const toggleModulePerms = (modulePerms: PermissionRecord[]) => {
    if (editingRole?.is_system) return;
    const ids = modulePerms.map((p) => p.id);
    const allSelected = ids.every((id) => rPermIds.includes(id));
    if (allSelected) {
      setRPermIds((prev) => prev.filter((id) => !ids.includes(id)));
    } else {
      setRPermIds((prev) => Array.from(new Set([...prev, ...ids])));
    }
  };

  if (!canViewUsers && !canViewRbac) {
    return (
      <div className="max-w-md mx-auto p-12 text-center text-slate-400 space-y-4">
        <div className="inline-flex p-4 rounded-2xl bg-rose-500/10 border border-rose-500/20 text-rose-400">
          <Lock className="w-8 h-8" />
        </div>
        <h2 className="text-lg font-bold text-white">Akses Ditolak</h2>
        <p className="text-xs text-slate-500">
          Akun Anda tidak memiliki izin Pengguna &amp; RBAC (`users.view` atau `rbac.view`).
        </p>
      </div>
    );
  }

  return (
    <div className="max-w-7xl mx-auto space-y-6">
      {/* Header */}
      <div className="flex flex-col md:flex-row md:items-center justify-between gap-4 pb-3 border-b border-slate-800/80">
        <div className="flex items-center gap-3">
          <div className="p-2.5 rounded-2xl bg-gradient-to-br from-indigo-600/30 to-slate-900 border border-indigo-500/30 text-indigo-400">
            <ShieldCheck className="w-6 h-6" />
          </div>
          <div>
            <h1 className="text-xl font-bold text-white tracking-tight">
              Manajemen Pengguna &amp; Matriks RBAC
            </h1>
            <p className="text-xs text-slate-400 mt-0.5">
              Kelola akun pengguna, reset password Argon2, serta matriks izin 22 hak akses per role
            </p>
          </div>
        </div>

        {/* Sub-tab Switcher */}
        <div className="flex items-center p-1 rounded-2xl bg-slate-900 border border-slate-800 self-start md:self-auto">
          {canViewUsers && (
            <button
              type="button"
              onClick={() => setActiveTab("users")}
              className={`flex items-center gap-2 px-4 py-2 rounded-xl text-xs font-semibold transition cursor-pointer ${
                activeTab === "users"
                  ? "bg-indigo-600 text-white shadow-md shadow-indigo-600/20"
                  : "text-slate-400 hover:text-white"
              }`}
            >
              <Users className="w-4 h-4" />
              Daftar Pengguna ({usersQuery.data?.length ?? 0})
            </button>
          )}
          {canViewRbac && (
            <button
              type="button"
              onClick={() => setActiveTab("roles")}
              className={`flex items-center gap-2 px-4 py-2 rounded-xl text-xs font-semibold transition cursor-pointer ${
                activeTab === "roles"
                  ? "bg-indigo-600 text-white shadow-md shadow-indigo-600/20"
                  : "text-slate-400 hover:text-white"
              }`}
            >
              <Shield className="w-4 h-4" />
              Role &amp; Matriks Izin ({roles.length})
            </button>
          )}
        </div>
      </div>

      {feedback && (
        <div
          className={`px-4 py-3 rounded-xl border text-xs font-semibold ${
            feedback.type === "ok"
              ? "bg-emerald-950/50 border-emerald-700/60 text-emerald-300"
              : "bg-rose-950/50 border-rose-700/60 text-rose-300"
          }`}
        >
          {feedback.text}
        </div>
      )}

      {/* TAB 1: USERS MANAGEMENT */}
      {activeTab === "users" && canViewUsers && (
        <div className="space-y-4">
          {/* Toolbar */}
          <div className="p-4 rounded-2xl bg-slate-900 border border-slate-800 flex flex-col lg:flex-row lg:items-center justify-between gap-3">
            <div className="flex flex-wrap items-center gap-3 flex-1">
              <div className="relative flex-1 min-w-[220px]">
                <Search className="w-4 h-4 text-slate-400 absolute left-3.5 top-1/2 -translate-y-1/2" />
                <input
                  type="text"
                  value={userSearch}
                  onChange={(e) => setUserSearch(e.target.value)}
                  placeholder="Cari username, nama lengkap, email, atau role..."
                  className="w-full pl-10 pr-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-xs text-white focus:outline-none focus:border-indigo-500"
                />
              </div>

              <select
                value={userRoleFilter}
                onChange={(e) => setUserRoleFilter(e.target.value)}
                className="px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              >
                <option value="ALL">Semua Role</option>
                {roles.map((r) => (
                  <option key={r.id} value={r.id}>
                    {r.name}
                  </option>
                ))}
              </select>

              <select
                value={userStatusFilter}
                onChange={(e) =>
                  setUserStatusFilter(
                    e.target.value as "ALL" | "ACTIVE" | "INACTIVE"
                  )
                }
                className="px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-xs text-slate-200 focus:outline-none focus:border-indigo-500"
              >
                <option value="ALL">Semua Status</option>
                <option value="ACTIVE">Aktif</option>
                <option value="INACTIVE">Nonaktif</option>
              </select>
            </div>

            {canManageUsers && (
              <button
                type="button"
                onClick={openCreateUser}
                className="flex items-center gap-2 px-4 py-2.5 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-xs font-bold text-white shadow-lg shadow-indigo-600/20 cursor-pointer self-start lg:self-auto"
              >
                <UserPlus className="w-4 h-4" />
                Tambah Pengguna
              </button>
            )}
          </div>

          {/* Users Table */}
          <div className="overflow-x-auto rounded-2xl border border-slate-800 bg-slate-900">
            <table className="w-full text-left border-collapse">
              <thead>
                <tr className="border-b border-slate-800 text-[11px] uppercase tracking-wider text-slate-400 bg-slate-950/60">
                  <th className="py-3 px-4">Pengguna</th>
                  <th className="py-3 px-4">Kontak</th>
                  <th className="py-3 px-4">Role</th>
                  <th className="py-3 px-4 text-center">Status</th>
                  <th className="py-3 px-4">Login Terakhir</th>
                  {canManageUsers && (
                    <th className="py-3 px-4 text-right">Aksi</th>
                  )}
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-800/80 text-xs">
                {usersQuery.isLoading ? (
                  <tr>
                    <td
                      colSpan={canManageUsers ? 6 : 5}
                      className="py-10 text-center text-slate-400"
                    >
                      Memuat daftar pengguna...
                    </td>
                  </tr>
                ) : filteredUsers.length === 0 ? (
                  <tr>
                    <td
                      colSpan={canManageUsers ? 6 : 5}
                      className="py-10 text-center text-slate-500"
                    >
                      Tidak ada pengguna yang sesuai filter.
                    </td>
                  </tr>
                ) : (
                  filteredUsers.map((u) => {
                    const isSelf = session?.user_id === u.id;
                    return (
                      <tr key={u.id} className="hover:bg-slate-800/40 transition">
                        <td className="py-3.5 px-4">
                          <div className="flex items-center gap-2">
                            <span className="font-bold text-white">
                              {u.full_name}
                            </span>
                            {isSelf && (
                              <span className="px-1.5 py-0.5 rounded bg-indigo-500/20 border border-indigo-500/30 text-[10px] font-bold text-indigo-300">
                                Anda
                              </span>
                            )}
                          </div>
                          <div className="text-[11px] font-mono text-slate-400 mt-0.5">
                            @{u.username}
                          </div>
                        </td>
                        <td className="py-3.5 px-4 text-slate-300">
                          <div>{u.email || "-"}</div>
                          <div className="text-[11px] text-slate-500">
                            {u.phone || "-"}
                          </div>
                        </td>
                        <td className="py-3.5 px-4">
                          <span
                            className={`inline-flex items-center gap-1 px-2.5 py-1 rounded-lg text-[11px] font-semibold border ${
                              u.role_is_system
                                ? "bg-amber-500/15 border-amber-500/30 text-amber-300"
                                : "bg-slate-800 border-slate-700 text-slate-200"
                            }`}
                          >
                            {u.role_is_system && (
                              <ShieldCheck className="w-3 h-3" />
                            )}
                            {u.role_name}
                          </span>
                        </td>
                        <td className="py-3.5 px-4 text-center">
                          <div className="flex flex-col items-center gap-1">
                            <span
                              className={`px-2.5 py-0.5 rounded-full text-[10px] font-bold border ${
                                u.is_active
                                  ? "bg-emerald-500/15 border-emerald-500/30 text-emerald-300"
                                  : "bg-rose-500/15 border-rose-500/30 text-rose-300"
                              }`}
                            >
                              {u.is_active ? "AKTIF" : "NONAKTIF"}
                            </span>
                            {u.must_change_password && (
                              <span className="px-2 py-0.5 rounded bg-amber-500/15 border border-amber-500/30 text-[9px] font-semibold text-amber-300">
                                Wajib Ganti Password
                              </span>
                            )}
                          </div>
                        </td>
                        <td className="py-3.5 px-4 text-slate-400 text-[11px]">
                          {u.last_login_at
                            ? new Date(u.last_login_at).toLocaleString("id-ID")
                            : "Belum pernah login"}
                        </td>
                        {canManageUsers && (
                          <td className="py-3.5 px-4 text-right">
                            <div className="flex items-center justify-end gap-1.5">
                              <button
                                type="button"
                                onClick={() => openEditUser(u)}
                                className="p-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-200 cursor-pointer"
                                title="Edit Pengguna"
                              >
                                <Edit3 className="w-3.5 h-3.5 text-indigo-400" />
                              </button>
                              <button
                                type="button"
                                onClick={() => {
                                  setResetTarget(u);
                                  setResetPassword("");
                                  setResetConfirm("");
                                  setResetError(null);
                                }}
                                className="p-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-200 cursor-pointer"
                                title="Reset Password"
                              >
                                <KeyRound className="w-3.5 h-3.5 text-amber-400" />
                              </button>
                              <button
                                type="button"
                                disabled={
                                  (isSelf && u.is_active) ||
                                  toggleActiveMutation.isPending
                                }
                                onClick={() => toggleActiveMutation.mutate(u)}
                                className={`p-1.5 rounded-lg border cursor-pointer disabled:opacity-40 ${
                                  u.is_active
                                    ? "bg-rose-500/10 hover:bg-rose-500/20 border-rose-500/30 text-rose-300"
                                    : "bg-emerald-500/10 hover:bg-emerald-500/20 border-emerald-500/30 text-emerald-300"
                                }`}
                                title={
                                  isSelf && u.is_active
                                    ? "Tidak dapat menonaktifkan akun sendiri"
                                    : u.is_active
                                    ? "Nonaktifkan Pengguna"
                                    : "Aktifkan Pengguna"
                                }
                              >
                                {u.is_active ? (
                                  <UserX className="w-3.5 h-3.5" />
                                ) : (
                                  <UserCheck className="w-3.5 h-3.5" />
                                )}
                              </button>
                            </div>
                          </td>
                        )}
                      </tr>
                    );
                  })
                )}
              </tbody>
            </table>
          </div>
        </div>
      )}

      {/* TAB 2: ROLES & PERMISSION MATRIX */}
      {activeTab === "roles" && canViewRbac && (
        <div className="space-y-4">
          <div className="flex items-center justify-between p-4 rounded-2xl bg-slate-900 border border-slate-800">
            <div>
              <h2 className="text-sm font-bold text-white">
                Daftar Role &amp; Hak Akses Granular
              </h2>
              <p className="text-xs text-slate-400 mt-0.5">
                Total {permissions.length} izin granular tersedia. Role sistem{" "}
                <span className="text-amber-300 font-semibold">Super Admin</span>{" "}
                dilindungi dari penghapusan.
              </p>
            </div>

            {canManageRbac && (
              <button
                type="button"
                onClick={openCreateRole}
                className="flex items-center gap-2 px-4 py-2.5 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-xs font-bold text-white shadow-lg shadow-indigo-600/20 cursor-pointer"
              >
                <Plus className="w-4 h-4" />
                Buat Role Baru
              </button>
            )}
          </div>

          {rolesQuery.isLoading ? (
            <div className="p-10 text-center text-xs text-slate-400 rounded-2xl border border-slate-800 bg-slate-900">
              Memuat daftar role &amp; matriks izin...
            </div>
          ) : (
            <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
              {roles.map((role) => {
                const canDelete =
                  canManageRbac && !role.is_system && role.user_count === 0;
                return (
                  <div
                    key={role.id}
                    className="p-5 rounded-2xl bg-slate-900 border border-slate-800 flex flex-col justify-between gap-4"
                  >
                    <div className="space-y-3">
                      <div className="flex items-start justify-between gap-3">
                        <div>
                          <div className="flex items-center gap-2">
                            <h3 className="text-base font-bold text-white">
                              {role.name}
                            </h3>
                            {role.is_system && (
                              <span className="inline-flex items-center gap-1 px-2 py-0.5 rounded-full bg-amber-500/15 border border-amber-500/30 text-[10px] font-bold text-amber-300">
                                <ShieldAlert className="w-3 h-3" />
                                SYSTEM PROTECTED
                              </span>
                            )}
                          </div>
                          <p className="text-xs text-slate-400 mt-1">
                            {role.description || "Tidak ada deskripsi"}
                          </p>
                        </div>

                        <div className="text-right shrink-0">
                          <div className="text-xs font-bold text-indigo-300">
                            {role.permission_codes.length} /{" "}
                            {permissions.length || 22} Izin
                          </div>
                          <div className="text-[11px] text-slate-500">
                            {role.user_count} Pengguna
                          </div>
                        </div>
                      </div>

                      <div className="flex flex-wrap gap-1.5">
                        {role.permission_codes.length === 0 ? (
                          <span className="text-[11px] text-slate-500 italic">
                            Belum ada izin ditetapkan
                          </span>
                        ) : (
                          role.permission_codes.map((code) => (
                            <span
                              key={code}
                              className="px-2 py-0.5 rounded-md bg-slate-950 border border-slate-800 font-mono text-[10px] text-slate-300"
                            >
                              {code}
                            </span>
                          ))
                        )}
                      </div>
                    </div>

                    {canManageRbac && (
                      <div className="flex items-center justify-end gap-2 pt-3 border-t border-slate-800/80">
                        <button
                          type="button"
                          onClick={() => openEditRole(role)}
                          className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-slate-800 hover:bg-slate-700 text-xs font-semibold text-white cursor-pointer"
                        >
                          <Edit3 className="w-3.5 h-3.5 text-indigo-400" />
                          {role.is_system ? "Lihat / Edit Deskripsi" : "Edit Matriks Izin"}
                        </button>
                        <button
                          type="button"
                          disabled={!canDelete || deleteRoleMutation.isPending}
                          onClick={() => deleteRoleMutation.mutate(role)}
                          title={
                            role.is_system
                              ? "Role sistem tidak dapat dihapus"
                              : role.user_count > 0
                              ? `Role masih digunakan oleh ${role.user_count} pengguna`
                              : "Hapus Role"
                          }
                          className="flex items-center gap-1.5 px-3 py-1.5 rounded-lg bg-rose-500/10 hover:bg-rose-500/20 disabled:opacity-40 border border-rose-500/30 text-xs font-semibold text-rose-300 cursor-pointer disabled:cursor-not-allowed"
                        >
                          <Trash2 className="w-3.5 h-3.5" />
                          Hapus
                        </button>
                      </div>
                    )}
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {/* MODAL: CREATE / EDIT USER */}
      {userModalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
          <div className="w-full max-w-lg rounded-2xl bg-slate-900 border border-slate-800 shadow-2xl overflow-hidden">
            <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-950/60">
              <h3 className="text-sm font-bold text-white">
                {editingUser
                  ? `Edit Pengguna: @${editingUser.username}`
                  : "Tambah Pengguna Baru"}
              </h3>
              <button
                type="button"
                onClick={() => setUserModalOpen(false)}
                className="p-1.5 rounded-lg text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form
              onSubmit={(e) => {
                e.preventDefault();
                setUserFormError(null);
                if (editingUser) {
                  updateUserMutation.mutate({
                    id: editingUser.id,
                    data: {
                      full_name: uFullName.trim(),
                      email: uEmail.trim() || null,
                      phone: uPhone.trim() || null,
                      role_id: uRoleId,
                      is_active: uIsActive,
                    },
                  });
                } else {
                  createUserMutation.mutate();
                }
              }}
              className="p-6 space-y-4 text-xs"
            >
              {!editingUser && (
                <div>
                  <label className="block font-medium text-slate-300 mb-1">
                    Username *
                  </label>
                  <input
                    type="text"
                    required
                    value={uUsername}
                    onChange={(e) => setUUsername(e.target.value)}
                    placeholder="mis. kasir_siti"
                    className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white font-mono focus:outline-none focus:border-indigo-500"
                  />
                </div>
              )}

              <div>
                <label className="block font-medium text-slate-300 mb-1">
                  Nama Lengkap *
                </label>
                <input
                  type="text"
                  required
                  value={uFullName}
                  onChange={(e) => setUFullName(e.target.value)}
                  placeholder="Nama lengkap pengguna..."
                  className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white focus:outline-none focus:border-indigo-500"
                />
              </div>

              <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
                <div>
                  <label className="block font-medium text-slate-300 mb-1">
                    Email
                  </label>
                  <input
                    type="email"
                    value={uEmail}
                    onChange={(e) => setUEmail(e.target.value)}
                    placeholder="user@toko.local"
                    className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white focus:outline-none focus:border-indigo-500"
                  />
                </div>
                <div>
                  <label className="block font-medium text-slate-300 mb-1">
                    No. Telepon
                  </label>
                  <input
                    type="text"
                    value={uPhone}
                    onChange={(e) => setUPhone(e.target.value)}
                    placeholder="0812..."
                    className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white focus:outline-none focus:border-indigo-500"
                  />
                </div>
              </div>

              <div>
                <label className="block font-medium text-slate-300 mb-1">
                  Role *
                </label>
                <select
                  required
                  value={uRoleId}
                  onChange={(e) => setURoleId(e.target.value)}
                  className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white focus:outline-none focus:border-indigo-500"
                >
                  {roles.map((r) => (
                    <option key={r.id} value={r.id}>
                      {r.name}
                    </option>
                  ))}
                </select>
              </div>

              {!editingUser && (
                <div>
                  <label className="block font-medium text-slate-300 mb-1">
                    Password Awal (min. 6 karakter) *
                  </label>
                  <input
                    type="password"
                    required
                    minLength={6}
                    value={uPassword}
                    onChange={(e) => setUPassword(e.target.value)}
                    placeholder="Minimal 6 karakter..."
                    className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white focus:outline-none focus:border-indigo-500"
                  />
                </div>
              )}

              <div className="flex flex-wrap items-center gap-4 pt-1">
                <label className="flex items-center gap-2 text-slate-300 cursor-pointer">
                  <input
                    type="checkbox"
                    checked={uIsActive}
                    disabled={editingUser?.id === session?.user_id}
                    onChange={(e) => setUIsActive(e.target.checked)}
                    className="rounded border-slate-700 bg-slate-950 text-indigo-600"
                  />
                  Akun Aktif
                </label>

                {!editingUser && (
                  <label className="flex items-center gap-2 text-slate-300 cursor-pointer">
                    <input
                      type="checkbox"
                      checked={uMustChangePwd}
                      onChange={(e) => setUMustChangePwd(e.target.checked)}
                      className="rounded border-slate-700 bg-slate-950 text-indigo-600"
                    />
                    Wajib ganti password saat login pertama
                  </label>
                )}
              </div>

              {userFormError && (
                <div className="p-3 rounded-xl bg-rose-500/15 border border-rose-500/30 text-rose-300">
                  {userFormError}
                </div>
              )}

              <div className="flex justify-end gap-2 pt-2">
                <button
                  type="button"
                  onClick={() => setUserModalOpen(false)}
                  className="px-4 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-300 font-semibold cursor-pointer"
                >
                  Batal
                </button>
                <button
                  type="submit"
                  disabled={
                    createUserMutation.isPending || updateUserMutation.isPending
                  }
                  className="px-5 py-2 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-white font-bold cursor-pointer"
                >
                  {createUserMutation.isPending || updateUserMutation.isPending
                    ? "Menyimpan..."
                    : editingUser
                    ? "Simpan Perubahan"
                    : "Buat Pengguna"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* MODAL: RESET PASSWORD */}
      {resetTarget && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
          <div className="w-full max-w-md rounded-2xl bg-slate-900 border border-slate-800 shadow-2xl overflow-hidden">
            <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-950/60">
              <h3 className="text-sm font-bold text-white flex items-center gap-2">
                <KeyRound className="w-4 h-4 text-amber-400" />
                Reset Password: @{resetTarget.username}
              </h3>
              <button
                type="button"
                onClick={() => setResetTarget(null)}
                className="p-1.5 rounded-lg text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form
              onSubmit={(e) => {
                e.preventDefault();
                setResetError(null);
                if (resetPassword.length < 6) {
                  setResetError("Password baru minimal 6 karakter.");
                  return;
                }
                if (resetPassword !== resetConfirm) {
                  setResetError("Konfirmasi password tidak cocok.");
                  return;
                }
                resetPwdMutation.mutate();
              }}
              className="p-6 space-y-4 text-xs"
            >
              <p className="text-slate-400">
                Password akan di-hash ulang menggunakan Argon2id dan pengguna akan
                diwajibkan mengganti password saat login berikutnya (
                <code className="text-amber-300">must_change_password = TRUE</code>).
              </p>

              <div>
                <label className="block font-medium text-slate-300 mb-1">
                  Password Baru *
                </label>
                <input
                  type="password"
                  required
                  minLength={6}
                  value={resetPassword}
                  onChange={(e) => setResetPassword(e.target.value)}
                  className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white focus:outline-none focus:border-indigo-500"
                />
              </div>

              <div>
                <label className="block font-medium text-slate-300 mb-1">
                  Ulangi Password Baru *
                </label>
                <input
                  type="password"
                  required
                  minLength={6}
                  value={resetConfirm}
                  onChange={(e) => setResetConfirm(e.target.value)}
                  className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white focus:outline-none focus:border-indigo-500"
                />
              </div>

              {resetError && (
                <div className="p-3 rounded-xl bg-rose-500/15 border border-rose-500/30 text-rose-300">
                  {resetError}
                </div>
              )}

              <div className="flex justify-end gap-2 pt-2">
                <button
                  type="button"
                  onClick={() => setResetTarget(null)}
                  className="px-4 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-300 font-semibold cursor-pointer"
                >
                  Batal
                </button>
                <button
                  type="submit"
                  disabled={resetPwdMutation.isPending}
                  className="px-5 py-2 rounded-xl bg-amber-600 hover:bg-amber-500 text-white font-bold cursor-pointer"
                >
                  {resetPwdMutation.isPending ? "Mereset..." : "Reset Password"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}

      {/* MODAL: CREATE / EDIT ROLE & PERMISSION MATRIX */}
      {roleModalOpen && (
        <div className="fixed inset-0 z-50 flex items-center justify-center bg-black/75 backdrop-blur-sm p-4">
          <div className="w-full max-w-4xl max-h-[90vh] rounded-2xl bg-slate-900 border border-slate-800 shadow-2xl overflow-hidden flex flex-col">
            <div className="flex items-center justify-between px-6 py-4 border-b border-slate-800 bg-slate-950/60">
              <div className="flex items-center gap-2">
                <Shield className="w-5 h-5 text-indigo-400" />
                <h3 className="text-sm font-bold text-white">
                  {editingRole
                    ? `Edit Role & Matriks Izin: ${editingRole.name}`
                    : "Buat Role Baru & Atur Matriks Izin"}
                </h3>
              </div>
              <button
                type="button"
                onClick={() => setRoleModalOpen(false)}
                className="p-1.5 rounded-lg text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer"
              >
                <X className="w-4 h-4" />
              </button>
            </div>

            <form
              onSubmit={(e) => {
                e.preventDefault();
                setRoleFormError(null);
                if (editingRole) {
                  updateRoleMutation.mutate();
                } else {
                  createRoleMutation.mutate();
                }
              }}
              className="flex-1 overflow-y-auto p-6 space-y-5 text-xs"
            >
              {editingRole?.is_system && (
                <div className="p-3 rounded-xl bg-amber-500/10 border border-amber-500/30 text-amber-200 flex items-center gap-2">
                  <ShieldAlert className="w-4 h-4 text-amber-400 shrink-0" />
                  <span>
                    Role sistem <strong>{editingRole.name}</strong> dilindungi: nama
                    dan seluruh 22 izinnya tidak dapat diubah atau dikurangi.
                  </span>
                </div>
              )}

              <div className="grid grid-cols-1 md:grid-cols-2 gap-4">
                <div>
                  <label className="block font-medium text-slate-300 mb-1">
                    Nama Role *
                  </label>
                  <input
                    type="text"
                    required
                    disabled={Boolean(editingRole?.is_system)}
                    value={rName}
                    onChange={(e) => setRName(e.target.value)}
                    placeholder="mis. Kasir Shift, Kepala Gudang..."
                    className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white disabled:opacity-60 focus:outline-none focus:border-indigo-500"
                  />
                </div>
                <div>
                  <label className="block font-medium text-slate-300 mb-1">
                    Deskripsi
                  </label>
                  <input
                    type="text"
                    value={rDesc}
                    onChange={(e) => setRDesc(e.target.value)}
                    placeholder="Keterangan tanggung jawab role..."
                    className="w-full px-3 py-2 rounded-xl bg-slate-950 border border-slate-700 text-white focus:outline-none focus:border-indigo-500"
                  />
                </div>
              </div>

              {/* Permission Matrix Grouped by Module */}
              <div className="space-y-3">
                <div className="flex items-center justify-between">
                  <h4 className="font-bold text-white">
                    Matriks Izin Granular ({rPermIds.length} / {permissions.length}{" "}
                    dipilih)
                  </h4>
                  {!editingRole?.is_system && (
                    <div className="flex items-center gap-2">
                      <button
                        type="button"
                        onClick={() =>
                          setRPermIds(permissions.map((p) => p.id))
                        }
                        className="px-2.5 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 text-indigo-300 font-semibold cursor-pointer"
                      >
                        Pilih Semua
                      </button>
                      <button
                        type="button"
                        onClick={() => setRPermIds([])}
                        className="px-2.5 py-1 rounded-lg bg-slate-800 hover:bg-slate-700 text-slate-300 font-semibold cursor-pointer"
                      >
                        Kosongkan
                      </button>
                    </div>
                  )}
                </div>

                <div className="grid grid-cols-1 md:grid-cols-2 gap-3">
                  {permissionsByModule.map(([moduleName, modPerms]) => {
                    const allChecked = modPerms.every((p) =>
                      rPermIds.includes(p.id)
                    );
                    return (
                      <div
                        key={moduleName}
                        className="p-3.5 rounded-xl bg-slate-950/70 border border-slate-800 space-y-2.5"
                      >
                        <div className="flex items-center justify-between pb-2 border-b border-slate-800/80">
                          <span className="font-bold text-indigo-300 tracking-wide">
                            {moduleName}
                          </span>
                          {!editingRole?.is_system && (
                            <button
                              type="button"
                              onClick={() => toggleModulePerms(modPerms)}
                              className="text-[11px] text-slate-400 hover:text-white flex items-center gap-1 cursor-pointer"
                            >
                              <Check className="w-3 h-3" />
                              {allChecked ? "Batal Modul" : "Pilih Modul"}
                            </button>
                          )}
                        </div>
                        <div className="space-y-1.5">
                          {modPerms.map((perm) => {
                            const checked = rPermIds.includes(perm.id);
                            return (
                              <label
                                key={perm.id}
                                className={`flex items-start gap-2.5 p-1.5 rounded-lg transition ${
                                  editingRole?.is_system
                                    ? "cursor-default"
                                    : "hover:bg-slate-900 cursor-pointer"
                                }`}
                              >
                                <input
                                  type="checkbox"
                                  checked={checked}
                                  disabled={Boolean(editingRole?.is_system)}
                                  onChange={() => togglePermId(perm.id)}
                                  className="mt-0.5 rounded border-slate-700 bg-slate-950 text-indigo-600"
                                />
                                <div>
                                  <div className="font-mono font-semibold text-slate-200">
                                    {perm.code}
                                  </div>
                                  {perm.description && (
                                    <div className="text-[11px] text-slate-500">
                                      {perm.description}
                                    </div>
                                  )}
                                </div>
                              </label>
                            );
                          })}
                        </div>
                      </div>
                    );
                  })}
                </div>
              </div>

              {roleFormError && (
                <div className="p-3 rounded-xl bg-rose-500/15 border border-rose-500/30 text-rose-300">
                  {roleFormError}
                </div>
              )}

              <div className="flex justify-end gap-2 pt-2 border-t border-slate-800">
                <button
                  type="button"
                  onClick={() => setRoleModalOpen(false)}
                  className="px-4 py-2 rounded-xl bg-slate-800 hover:bg-slate-700 text-slate-300 font-semibold cursor-pointer"
                >
                  Batal
                </button>
                <button
                  type="submit"
                  disabled={
                    createRoleMutation.isPending || updateRoleMutation.isPending
                  }
                  className="px-5 py-2 rounded-xl bg-indigo-600 hover:bg-indigo-500 text-white font-bold cursor-pointer"
                >
                  {createRoleMutation.isPending || updateRoleMutation.isPending
                    ? "Menyimpan..."
                    : editingRole
                    ? "Simpan Perubahan Role"
                    : "Simpan Role Baru"}
                </button>
              </div>
            </form>
          </div>
        </div>
      )}
    </div>
  );
};
