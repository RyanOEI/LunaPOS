import React, { useEffect, useMemo, useRef, useState } from "react";
import { Barcode, ChevronDown, Search, X } from "lucide-react";
import type { ProductWithUnits } from "../../types/master";
import {
  filterProductsByQuery,
  formatProductOptionLabel,
  resolveExactBarcodeOrSingleMatch,
} from "./productSearchUtils";

interface ProductSearchSelectProps {
  products: ProductWithUnits[];
  value: string;
  onSelect: (productId: string, matchedUnitId?: string) => void;
  placeholder?: string;
  disabled?: boolean;
  autoFocus?: boolean;
}

export const ProductSearchSelect: React.FC<ProductSearchSelectProps> = ({
  products,
  value,
  onSelect,
  placeholder = "Cari nama, SKU, atau scan barcode...",
  disabled = false,
  autoFocus = false,
}) => {
  const containerRef = useRef<HTMLDivElement>(null);
  const inputRef = useRef<HTMLInputElement>(null);

  const selectedProduct = useMemo(
    () => products.find((p) => p.product.id === value) || null,
    [products, value]
  );

  const [isOpen, setIsOpen] = useState(false);
  const [query, setQuery] = useState("");
  const [highlightedIndex, setHighlightedIndex] = useState(0);

  const filteredProducts = useMemo(
    () => filterProductsByQuery(products, query),
    [products, query]
  );

  useEffect(() => {
    setHighlightedIndex(0);
  }, [query, isOpen]);

  useEffect(() => {
    const handleClickOutside = (e: MouseEvent) => {
      if (
        containerRef.current &&
        !containerRef.current.contains(e.target as Node)
      ) {
        setIsOpen(false);
        setQuery("");
      }
    };
    document.addEventListener("mousedown", handleClickOutside);
    return () => document.removeEventListener("mousedown", handleClickOutside);
  }, []);

  const commitSelection = (productId: string, matchedUnitId?: string) => {
    onSelect(productId, matchedUnitId);
    setIsOpen(false);
    setQuery("");
  };

  const handleKeyDown = (e: React.KeyboardEvent<HTMLInputElement>) => {
    if (e.key === "ArrowDown") {
      e.preventDefault();
      if (!isOpen) setIsOpen(true);
      setHighlightedIndex((prev) =>
        filteredProducts.length === 0
          ? 0
          : Math.min(prev + 1, filteredProducts.length - 1)
      );
      return;
    }

    if (e.key === "ArrowUp") {
      e.preventDefault();
      setHighlightedIndex((prev) => Math.max(prev - 1, 0));
      return;
    }

    if (e.key === "Escape") {
      e.preventDefault();
      setIsOpen(false);
      setQuery("");
      inputRef.current?.blur();
      return;
    }

    if (e.key === "Enter") {
      // Prevent accidental parent form submission on barcode scanner Enter
      e.preventDefault();
      e.stopPropagation();

      const exact = resolveExactBarcodeOrSingleMatch(products, query);
      if (exact) {
        commitSelection(exact.product.product.id, exact.matchedUnitId);
        return;
      }

      if (isOpen && filteredProducts[highlightedIndex]) {
        commitSelection(filteredProducts[highlightedIndex].product.id);
      }
    }
  };

  const displayText = isOpen
    ? query
    : selectedProduct
    ? formatProductOptionLabel(selectedProduct)
    : "";

  return (
    <div ref={containerRef} className="relative">
      <div className="relative flex items-center">
        <Search className="w-3.5 h-3.5 text-slate-500 absolute left-3 pointer-events-none" />
        <input
          ref={inputRef}
          type="text"
          disabled={disabled}
          autoFocus={autoFocus}
          value={displayText}
          placeholder={
            selectedProduct
              ? formatProductOptionLabel(selectedProduct)
              : placeholder
          }
          onFocus={() => {
            if (!disabled) {
              setIsOpen(true);
              setQuery("");
            }
          }}
          onChange={(e) => {
            setIsOpen(true);
            setQuery(e.target.value);
          }}
          onKeyDown={handleKeyDown}
          className={`w-full pl-8 pr-14 py-2 rounded-xl bg-slate-900 border text-xs transition focus:outline-none ${
            isOpen
              ? "border-indigo-500 text-white"
              : selectedProduct
              ? "border-slate-700 text-white font-medium"
              : "border-slate-800 text-slate-200 placeholder-slate-500"
          } disabled:opacity-50`}
        />

        <div className="absolute right-2 flex items-center gap-1">
          {selectedProduct && !disabled && (
            <button
              type="button"
              tabIndex={-1}
              title="Kosongkan pilihan produk"
              onClick={() => {
                onSelect("", undefined);
                setQuery("");
                setIsOpen(true);
                inputRef.current?.focus();
              }}
              className="p-1 rounded-md text-slate-400 hover:text-white hover:bg-slate-800 cursor-pointer"
            >
              <X className="w-3.5 h-3.5" />
            </button>
          )}
          <button
            type="button"
            tabIndex={-1}
            disabled={disabled}
            onClick={() => {
              if (isOpen) {
                setIsOpen(false);
                setQuery("");
              } else {
                setIsOpen(true);
                inputRef.current?.focus();
              }
            }}
            className="p-1 rounded-md text-slate-500 hover:text-slate-300 cursor-pointer"
          >
            <ChevronDown className="w-3.5 h-3.5" />
          </button>
        </div>
      </div>

      {isOpen && !disabled && (
        <div className="absolute z-40 mt-1.5 w-full max-h-60 overflow-y-auto rounded-xl bg-slate-900 border border-slate-700 shadow-2xl divide-y divide-slate-800/60">
          {filteredProducts.length === 0 ? (
            <div className="px-3.5 py-3 text-xs text-slate-500 text-center">
              Tidak ada produk yang cocok dengan &ldquo;{query}&rdquo;
            </div>
          ) : (
            filteredProducts.slice(0, 60).map((p, idx) => {
              const isSelected = p.product.id === value;
              const isHighlighted = idx === highlightedIndex;
              const barcodes = p.units
                .filter((u) => u.is_active && u.barcode)
                .map((u) => `${u.from_unit_symbol}: ${u.barcode}`);

              return (
                <button
                  key={p.product.id}
                  type="button"
                  onMouseDown={(e) => {
                    // Use onMouseDown so blur/click-outside doesn't race selection
                    e.preventDefault();
                    commitSelection(p.product.id);
                  }}
                  onMouseEnter={() => setHighlightedIndex(idx)}
                  className={`w-full text-left px-3.5 py-2 text-xs transition cursor-pointer flex items-start justify-between gap-2 ${
                    isHighlighted
                      ? "bg-indigo-600/20 text-white"
                      : isSelected
                      ? "bg-slate-800/80 text-indigo-300"
                      : "text-slate-200 hover:bg-slate-800/60"
                  }`}
                >
                  <div className="min-w-0">
                    <div className="font-medium truncate">
                      <span className="font-mono text-indigo-400 mr-1.5">
                        [{p.product.sku}]
                      </span>
                      {p.product.name}
                    </div>
                    {barcodes.length > 0 && (
                      <div className="text-[10px] text-slate-400 font-mono flex items-center gap-1 mt-0.5 truncate">
                        <Barcode className="w-3 h-3 shrink-0 text-slate-500" />
                        <span>{barcodes.join(" • ")}</span>
                      </div>
                    )}
                  </div>
                  <span className="text-[10px] px-1.5 py-0.5 rounded bg-slate-800 text-slate-400 shrink-0">
                    {p.base_unit_symbol}
                  </span>
                </button>
              );
            })
          )}
        </div>
      )}
    </div>
  );
};
