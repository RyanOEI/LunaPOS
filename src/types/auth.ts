import type { PrinterConfig } from "./reports";

export interface DatabaseProfile {
  id: string;
  profile_name: string;
  host: string;
  port: number;
  username: string;
  password: string;
  database_name: string;
}

export interface AppInitStatus {
  database_created: boolean;
  tables_migrated: number;
  views_migrated: number;
  seeded: boolean;
  connected_at: string;
}

export interface LoginRequest {
  username: string;
  password: string;
}

export interface ChangePasswordRequest {
  current_password: string;
  new_password: string;
}

export interface AuthSession {
  user_id: string;
  username: string;
  full_name: string;
  role_id: string;
  role_name: string;
  permissions: string[];
  must_change_password: boolean;
}

export interface UserProfile {
  user_id: string;
  username: string;
  full_name: string;
  phone?: string | null;
  email?: string | null;
  role_name: string;
  last_login_at?: string | null;
}

export interface UpdateOwnProfileRequest {
  username: string;
  full_name: string;
  phone?: string | null;
  email?: string | null;
  current_password?: string | null;
}

export interface UpdateOwnProfileResult {
  profile: UserProfile;
  session: AuthSession;
}

export interface StoreSettings {
  id: string;
  store_name: string;
  store_address?: string | null;
  store_phone?: string | null;
  currency_code: string;
  receipt_header?: string | null;
  receipt_footer?: string | null;
  default_printer_config?: PrinterConfig | Record<string, unknown> | null;
  updated_at?: string;
}

export interface StoreSettingsInput {
  store_name: string;
  store_address?: string | null;
  store_phone?: string | null;
  currency_code: string;
  receipt_header?: string | null;
  receipt_footer?: string | null;
  default_printer_config?: PrinterConfig | Record<string, unknown> | null;
}

export interface PermissionRecord {
  id: string;
  code: string;
  module: string;
  description?: string | null;
  created_at: string;
}

export interface RoleWithPermissions {
  id: string;
  name: string;
  description?: string | null;
  is_system: boolean;
  permission_ids: string[];
  permission_codes: string[];
  user_count: number;
  created_at: string;
  updated_at: string;
}

export interface RoleCreateInput {
  name: string;
  description?: string | null;
  permission_ids: string[];
}

export interface RoleUpdateInput {
  name: string;
  description?: string | null;
  permission_ids: string[];
}

export interface UserListItem {
  id: string;
  username: string;
  full_name: string;
  phone?: string | null;
  email?: string | null;
  role_id: string;
  role_name: string;
  role_is_system: boolean;
  is_active: boolean;
  must_change_password: boolean;
  last_login_at?: string | null;
  created_at: string;
  updated_at: string;
}

export interface UserCreateInput {
  username: string;
  full_name: string;
  phone?: string | null;
  email?: string | null;
  password: string;
  role_id: string;
  is_active?: boolean;
  must_change_password?: boolean;
}

export interface UserUpdateInput {
  full_name: string;
  phone?: string | null;
  email?: string | null;
  role_id: string;
  is_active: boolean;
}

export interface UserResetPasswordInput {
  new_password: string;
}
