import type { QueryClient } from "@tanstack/react-query";

const invalidateKeys = (qc: QueryClient, keys: readonly (readonly string[])[]) =>
  Promise.all(keys.map((queryKey) => qc.invalidateQueries({ queryKey })));

export const invalidatePosCheckout = (qc: QueryClient) =>
  invalidateKeys(qc, [
    ["pos-products"],
    ["pos-sales"],
    ["ar-ap-list"],
    ["ar-ap-kpis"],
    ["inventory-summary"],
    ["inventory-batches"],
    ["inventory-alerts"],
    ["report"],
  ]);

export const invalidatePosVoid = (qc: QueryClient) =>
  invalidateKeys(qc, [
    ["pos-sales"],
    ["pos-sale-detail"],
    ["pos-products"],
    ["ar-ap-list"],
    ["ar-ap-kpis"],
    ["ar-ap-detail"],
    ["inventory-summary"],
    ["inventory-batches"],
    ["inventory-alerts"],
    ["report"],
  ]);

export const invalidateStockReceipt = (qc: QueryClient) =>
  invalidateKeys(qc, [
    ["inventory-summary"],
    ["inventory-batches"],
    ["inventory-alerts"],
    ["pos-products"],
    ["ar-ap-list"],
    ["ar-ap-kpis"],
    ["report"],
  ]);

export const invalidateStockMovement = (qc: QueryClient) =>
  invalidateKeys(qc, [
    ["inventory-summary"],
    ["inventory-batches"],
    ["inventory-alerts"],
    ["pos-products"],
    ["report"],
  ]);

export const invalidateArApSettlement = (qc: QueryClient) =>
  invalidateKeys(qc, [
    ["ar-ap-list"],
    ["ar-ap-kpis"],
    ["ar-ap-detail"],
    ["report"],
  ]);

export const invalidateArApManual = (qc: QueryClient) =>
  invalidateKeys(qc, [["ar-ap-list"], ["ar-ap-kpis"], ["report"]]);

export const invalidateLocations = (qc: QueryClient) =>
  invalidateKeys(qc, [
    ["locations"],
    ["pos-default-location"],
    ["pos-locations"],
    ["pos-products"],
    ["pos-sales"],
    ["pos-sale-detail"],
    ["inventory-summary"],
    ["inventory-batches"],
    ["report-filter-options"],
    ["report"],
  ]);

export const invalidateProducts = (qc: QueryClient) =>
  invalidateKeys(qc, [
    ["products"],
    ["pos-products"],
    ["pos-sale-detail"],
    ["inventory-summary"],
    ["inventory-batches"],
    ["inventory-alerts"],
    ["report-filter-options"],
    ["report"],
  ]);

export const invalidateCategories = (qc: QueryClient) =>
  invalidateKeys(qc, [
    ["categories"],
    ["products"],
    ["pos-products"],
    ["inventory-summary"],
    ["report-filter-options"],
    ["report"],
  ]);

export const invalidateUnits = (qc: QueryClient) =>
  invalidateKeys(qc, [
    ["units"],
    ["products"],
    ["pos-products"],
    ["pos-sale-detail"],
    ["inventory-summary"],
    ["inventory-batches"],
    ["inventory-alerts"],
    ["report-filter-options"],
    ["report"],
  ]);

export const invalidateRbacUsers = (qc: QueryClient) =>
  invalidateKeys(qc, [
    ["rbac-users"],
    ["rbac-roles"],
    ["report-filter-options"],
    ["report"],
  ]);

export const invalidateStoreSettings = (qc: QueryClient) =>
  invalidateKeys(qc, [
    ["store-settings"],
    ["pos-store-config"],
    ["report"],
  ]);
