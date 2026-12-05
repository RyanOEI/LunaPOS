import { invoke } from "@tauri-apps/api/core";
import type {
  AppInitStatus,
  AuthSession,
  ChangePasswordRequest,
  DatabaseProfile,
  LoginRequest,
  PermissionRecord,
  RoleCreateInput,
  RoleUpdateInput,
  RoleWithPermissions,
  StoreSettings,
  StoreSettingsInput,
  UpdateOwnProfileRequest,
  UpdateOwnProfileResult,
  UserCreateInput,
  UserListItem,
  UserProfile,
  UserResetPasswordInput,
  UserUpdateInput,
} from "../types/auth";
import type {
  AgingArApData,
  AgingFilter,
  AuditTrailData,
  AuditTrailFilter,
  AvailableHardwareDevices,
  DetectedPrinter,
  GrossProfitReportData,
  InventoryValuationData,
  LowStockExpiryData,
  LowStockExpiryFilter,
  PrinterConfig,
  ReportFilter,
  ReportFilterOptions,
  SalesReportData,
  SerialScannerStatus,
  StockCardFilter,
  StockCardReportData,
} from "../types/reports";
import type {
  Category,
  CategoryInput,
  ProductCreateInput,
  ProductUpdateInput,
  ProductWithUnits,
  ResolvedUnitOutput,
  StorageLocation,
  StorageLocationInput,
  Unit,
  UnitConversionInput,
  UnitInput,
} from "../types/master";
import type {
  BatchUnitRow,
  LowStockAlertRow,
  ProductStockSummary,
  StockAdjustmentInput,
  StockAdjustmentResult,
  StockIssueInput,
  StockIssueResult,
  StockReceiptInput,
  StockReceiptResult,
  StockTransferInput,
  StockTransferResult,
} from "../types/inventory";
import type {
  HardwareTestResult,
  PosCheckoutInput,
  PosCheckoutResult,
  PosProductItem,
  PosReceiptPrintResult,
  PosSaleFilter,
  PosVoidResult,
  ProductUnitScanResult,
  SaleDetail,
  SaleSummary,
} from "../types/pos";
import type {
  ArApKpiSummary,
  ArApManualInput,
  ArApPaymentInput,
  ArApPaymentResult,
  DebtReceivableLedger,
  DebtReceivableLedgerDetail,
} from "../types/ar_ap";

export const api = {
  // Profile commands
  profileList: () => invoke<DatabaseProfile[]>("profile_list"),
  profileTestConnection: (profile: DatabaseProfile) =>
    invoke<boolean>("profile_test_connection", { profile }),
  profileSave: (profile: DatabaseProfile) =>
    invoke<DatabaseProfile>("profile_save", { profile }),
  profileDelete: (id: string) => invoke<void>("profile_delete", { id }),
  dbConnect: (profileId: string) =>
    invoke<AppInitStatus>("db_connect", { profileId }),
  dbDisconnect: () => invoke<void>("db_disconnect"),

  // Auth commands
  authLogin: (req: LoginRequest) => invoke<AuthSession>("auth_login", { req }),
  authChangePassword: (req: ChangePasswordRequest) =>
    invoke<void>("auth_change_password", { req }),
  authGetSession: () => invoke<AuthSession | null>("auth_get_session"),
  authLogout: () => invoke<void>("auth_logout"),
  authGetOwnProfile: () => invoke<UserProfile>("auth_get_own_profile"),
  authUpdateOwnProfile: (req: UpdateOwnProfileRequest) =>
    invoke<UpdateOwnProfileResult>("auth_update_own_profile", { req }),

  // RBAC & User Management
  permissionList: () => invoke<PermissionRecord[]>("permission_list"),
  roleList: () => invoke<RoleWithPermissions[]>("role_list"),
  roleCreate: (data: RoleCreateInput) =>
    invoke<RoleWithPermissions>("role_create", { data }),
  roleUpdate: (id: string, data: RoleUpdateInput) =>
    invoke<RoleWithPermissions>("role_update", { id, data }),
  roleDelete: (id: string) => invoke<void>("role_delete", { id }),
  userList: () => invoke<UserListItem[]>("user_list"),
  userCreate: (data: UserCreateInput) =>
    invoke<UserListItem>("user_create", { data }),
  userUpdate: (id: string, data: UserUpdateInput) =>
    invoke<UserListItem>("user_update", { id, data }),
  userResetPassword: (id: string, data: UserResetPasswordInput) =>
    invoke<UserListItem>("user_reset_password", { id, data }),

  // Settings & Hardware
  settingsGet: () => invoke<StoreSettings>("settings_get"),
  settingsUpdate: (data: StoreSettingsInput) =>
    invoke<StoreSettings>("settings_update", { data }),
  hardwareTestPrint: (config?: PrinterConfig | null) =>
    invoke<HardwareTestResult>("hardware_test_print", {
      config: config || null,
    }),
  hardwareTestDrawerKick: (config?: PrinterConfig | null) =>
    invoke<HardwareTestResult>("hardware_test_drawer_kick", {
      config: config || null,
    }),
  hardwareListDevices: () =>
    invoke<AvailableHardwareDevices>("hardware_list_devices"),
  hardwareScanLanPrinters: (subnetPrefix?: string | null) =>
    invoke<DetectedPrinter[]>("hardware_scan_lan_printers", {
      subnetPrefix: subnetPrefix ?? null,
    }),
  hardwareSaveConfig: (config: PrinterConfig) =>
    invoke<StoreSettings>("hardware_save_config", { config }),
  hardwareStartSerialScanner: (config?: PrinterConfig | null) =>
    invoke<SerialScannerStatus>("hardware_start_serial_scanner", {
      config: config || null,
    }),
  hardwareStopSerialScanner: () => invoke<void>("hardware_stop_serial_scanner"),
  hardwareSimulateBarcodeScan: (barcode: string) =>
    invoke<HardwareTestResult>("hardware_simulate_barcode_scan", { barcode }),

  // Master Data - Categories
  categoryList: () => invoke<Category[]>("category_list"),
  categoryCreate: (data: CategoryInput) =>
    invoke<Category>("category_create", { data }),
  categoryUpdate: (id: string, data: CategoryInput) =>
    invoke<Category>("category_update", { id, data }),
  categoryDelete: (id: string) => invoke<void>("category_delete", { id }),

  // Master Data - Units
  unitList: () => invoke<Unit[]>("unit_list"),
  unitCreate: (data: UnitInput) => invoke<Unit>("unit_create", { data }),
  unitUpdate: (id: string, data: UnitInput) =>
    invoke<Unit>("unit_update", { id, data }),
  unitDelete: (id: string) => invoke<void>("unit_delete", { id }),

  // Master Data - Storage Locations
  locationList: () => invoke<StorageLocation[]>("location_list"),
  locationCreate: (data: StorageLocationInput) =>
    invoke<StorageLocation>("location_create", { data }),
  locationUpdate: (id: string, data: StorageLocationInput) =>
    invoke<StorageLocation>("location_update", { id, data }),
  locationDelete: (id: string) => invoke<void>("location_delete", { id }),
  locationSetDefaultPos: (id: string) =>
    invoke<void>("location_set_default_pos", { id }),

  // Master Data - Products
  productList: () => invoke<ProductWithUnits[]>("product_list"),
  productCreate: (data: ProductCreateInput) =>
    invoke<ProductWithUnits>("product_create", { data }),
  productUpdate: (id: string, data: ProductUpdateInput) =>
    invoke<ProductWithUnits>("product_update", { id, data }),
  productDelete: (id: string) => invoke<void>("product_delete", { id }),

  // Unit Resolver Validation
  unitResolverValidate: (baseUnitId: string, units: UnitConversionInput[]) =>
    invoke<ResolvedUnitOutput[]>("unit_resolver_validate", {
      baseUnitId,
      units,
    }),

  // Inventory & Warehouse Commands
  inventoryStockSummary: () =>
    invoke<ProductStockSummary[]>("inventory_stock_summary"),
  inventoryBatchUnits: (productId?: string) =>
    invoke<BatchUnitRow[]>("inventory_batch_units", {
      productId: productId || null,
    }),
  inventoryLowStockAlerts: () =>
    invoke<LowStockAlertRow[]>("inventory_low_stock_alerts"),
  stockReceiptCreate: (data: StockReceiptInput) =>
    invoke<StockReceiptResult>("stock_receipt_create", { data }),
  stockIssueCreate: (data: StockIssueInput) =>
    invoke<StockIssueResult>("stock_issue_create", { data }),
  stockAdjustmentCreate: (data: StockAdjustmentInput) =>
    invoke<StockAdjustmentResult>("stock_adjustment_create", { data }),
  stockTransferCreate: (data: StockTransferInput) =>
    invoke<StockTransferResult>("stock_transfer_create", { data }),

  // POS Commands
  posGetDefaultLocation: () =>
    invoke<StorageLocation>("pos_get_default_location"),
  posListLocations: () => invoke<StorageLocation[]>("pos_list_locations"),
  posGetStoreConfig: () => invoke<StoreSettings>("pos_get_store_config"),
  posScanBarcode: (barcode: string, locationId?: string | null) =>
    invoke<ProductUnitScanResult>("pos_scan_barcode", {
      barcode,
      locationId: locationId || null,
    }),
  posSearchProducts: (query?: string | null, locationId?: string | null) =>
    invoke<PosProductItem[]>("pos_search_products", {
      query: query || null,
      locationId: locationId || null,
    }),
  posGetProductsByIds: (productIds: string[], locationId?: string | null) =>
    invoke<PosProductItem[]>("pos_get_products_by_ids", {
      productIds,
      locationId: locationId || null,
    }),
  posCheckout: (data: PosCheckoutInput) =>
    invoke<PosCheckoutResult>("pos_checkout", { data }),
  posVoidSale: (saleId: string, reason: string) =>
    invoke<PosVoidResult>("pos_void_sale", { saleId, reason }),
  posSaleList: (filter?: PosSaleFilter | null) =>
    invoke<SaleSummary[]>("pos_sale_list", { filter: filter || null }),
  posSaleGet: (saleId: string) =>
    invoke<SaleDetail>("pos_sale_get", { saleId }),
  posGetLastSale: () => invoke<SaleDetail>("pos_get_last_sale"),
  posPrintReceipt: (saleId: string, paperWidth?: number | null) =>
    invoke<PosReceiptPrintResult>("pos_print_receipt", {
      saleId,
      paperWidth: paperWidth || null,
    }),
  posOpenDrawer: (reason?: string | null) =>
    invoke<HardwareTestResult>("pos_open_drawer", {
      reason: reason || null,
    }),

  // AR/AP Commands
  arApList: (params?: {
    ledgerType?: string | null;
    status?: string | null;
    search?: string | null;
    startDate?: string | null;
    endDate?: string | null;
  }) =>
    invoke<DebtReceivableLedger[]>("ar_ap_list", {
      ledgerType: params?.ledgerType || null,
      status: params?.status || null,
      search: params?.search || null,
      startDate: params?.startDate || null,
      endDate: params?.endDate || null,
    }),
  arApGet: (id: string) =>
    invoke<DebtReceivableLedgerDetail>("ar_ap_get", { id }),
  arApSummaryKpis: () => invoke<ArApKpiSummary>("ar_ap_summary_kpis"),
  arApPay: (
    data: ArApPaymentInput,
    options?: { printReceipt?: boolean; openDrawer?: boolean }
  ) =>
    invoke<ArApPaymentResult>("ar_ap_pay", {
      data,
      printReceipt: options?.printReceipt ?? false,
      openDrawer: options?.openDrawer ?? false,
    }),
  arApCreateManual: (data: ArApManualInput) =>
    invoke<DebtReceivableLedger>("ar_ap_create_manual", { data }),
  arApPrintReceipt: (paymentId: string, paperWidth?: number | null) =>
    invoke<PosReceiptPrintResult>("ar_ap_print_receipt", {
      paymentId,
      paperWidth: paperWidth || null,
    }),
  arApOpenDrawer: () => invoke<HardwareTestResult>("ar_ap_open_drawer"),

  // Reports & Excel Export
  reportFilterOptions: () =>
    invoke<ReportFilterOptions>("report_filter_options"),
  reportSales: (filter: ReportFilter) =>
    invoke<SalesReportData>("report_sales", { filter }),
  reportGrossProfit: (filter: ReportFilter) =>
    invoke<GrossProfitReportData>("report_gross_profit", { filter }),
  reportInventoryValuation: (filter: ReportFilter) =>
    invoke<InventoryValuationData>("report_inventory_valuation", { filter }),
  reportStockCard: (filter: StockCardFilter) =>
    invoke<StockCardReportData>("report_stock_card", { filter }),
  reportLowStockExpiry: (filter: LowStockExpiryFilter) =>
    invoke<LowStockExpiryData>("report_low_stock_expiry", { filter }),
  reportAgingArAp: (filter: AgingFilter) =>
    invoke<AgingArApData>("report_aging_ar_ap", { filter }),
  reportAuditTrail: (filter: AuditTrailFilter) =>
    invoke<AuditTrailData>("report_audit_trail", { filter }),
  reportExportExcel: (reportType: string, filter: Record<string, unknown>) =>
    invoke<number[]>("report_export_excel", { reportType, filter }),
  reportExportExcelSaveAs: (
    reportType: string,
    filter: Record<string, unknown>,
    defaultFilename: string
  ) =>
    invoke<string | null>("report_export_excel_save_as", {
      reportType,
      filter,
      defaultFilename,
    }),
};
