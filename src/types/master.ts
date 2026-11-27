export interface Category {
  id: string;
  name: string;
  description: string | null;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface CategoryInput {
  name: string;
  description?: string | null;
  is_active?: boolean;
}

export type MeasurementType =
  | "COUNT"
  | "WEIGHT"
  | "VOLUME"
  | "LENGTH"
  | "AREA"
  | "PACKAGING"
  | "OTHER";

export interface Unit {
  id: string;
  name: string;
  symbol: string;
  measurement_type: MeasurementType;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface UnitInput {
  name: string;
  symbol: string;
  measurement_type: MeasurementType;
  is_active?: boolean;
}

export interface StorageLocation {
  id: string;
  name: string;
  location: string;
  description: string | null;
  is_default_pos: boolean;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface StorageLocationInput {
  name: string;
  location: string;
  description?: string | null;
  is_default_pos: boolean;
  is_active?: boolean;
}

export interface Product {
  id: string;
  sku: string;
  name: string;
  description: string | null;
  category_id: string;
  base_unit_id: string;
  min_stock_qty: number;
  min_stock_unit_id: string;
  reorder_point_qty: number;
  reorder_point_unit_id: string;
  is_active: boolean;
  created_at: string;
  updated_at: string;
}

export interface ProductUnitDetail {
  id: string;
  product_id: string;
  from_unit_id: string;
  from_unit_name: string;
  from_unit_symbol: string;
  to_unit_id: string;
  to_unit_symbol: string;
  conversion_factor: number;
  factor_to_base: number;
  barcode: string | null;
  selling_price: number;
  is_base_unit: boolean;
  is_active: boolean;
}

export interface ProductWithUnits {
  product: Product;
  category_name: string;
  base_unit_symbol: string;
  units: ProductUnitDetail[];
}

export interface ProductUnitInput {
  id?: string | null;
  from_unit_id: string;
  to_unit_id: string;
  conversion_factor: number;
  barcode?: string | null;
  selling_price: number;
  is_base_unit: boolean;
}

export interface ProductCreateInput {
  sku: string;
  name: string;
  description?: string | null;
  category_id: string;
  base_unit_id: string;
  min_stock_qty: number;
  min_stock_unit_id: string;
  reorder_point_qty: number;
  reorder_point_unit_id: string;
  units: ProductUnitInput[];
}

export interface ProductUpdateInput {
  sku: string;
  name: string;
  description?: string | null;
  category_id: string;
  base_unit_id: string;
  min_stock_qty: number;
  min_stock_unit_id: string;
  reorder_point_qty: number;
  reorder_point_unit_id: string;
  is_active: boolean;
  units: ProductUnitInput[];
}

export interface UnitConversionInput {
  from_unit_id: string;
  to_unit_id: string;
  conversion_factor: number;
  is_base_unit: boolean;
}

export interface ResolvedUnitOutput {
  from_unit_id: string;
  to_unit_id: string;
  conversion_factor: number;
  factor_to_base: number;
  is_base_unit: boolean;
}
