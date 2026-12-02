export interface PosShortcutContext {
  canAccessPos: boolean;
  cartLength: number;
  paymentModalOpen: boolean;
  historyOpen: boolean;
  receiptOpen: boolean;
}

export type PosShortcutResolution =
  | { action: "FOCUS_SEARCH" }
  | { action: "FOCUS_QTY" }
  | { action: "CYCLE_UNIT" }
  | { action: "OPEN_PAYMENT" }
  | { action: "EMPTY_CART_ERROR" }
  | { action: "OPEN_DRAWER" }
  | { action: "REPRINT_LAST" }
  | { action: "BLOCKED_BY_MODAL" }
  | { action: "NONE" };

export function resolvePosShortcut(
  key: string,
  ctx: PosShortcutContext
): PosShortcutResolution {
  if (!ctx.canAccessPos) return { action: "NONE" };

  const isFunctionShortcut =
    key === "F1" ||
    key === "F2" ||
    key === "F4" ||
    key === "F8" ||
    key === "F9" ||
    key === "F10";
  if (!isFunctionShortcut) return { action: "NONE" };

  if (ctx.paymentModalOpen || ctx.historyOpen || ctx.receiptOpen) {
    return { action: "BLOCKED_BY_MODAL" };
  }

  switch (key) {
    case "F1":
      return { action: "FOCUS_SEARCH" };
    case "F2":
      return { action: "FOCUS_QTY" };
    case "F4":
      return { action: "CYCLE_UNIT" };
    case "F8":
      return ctx.cartLength > 0
        ? { action: "OPEN_PAYMENT" }
        : { action: "EMPTY_CART_ERROR" };
    case "F9":
      return { action: "OPEN_DRAWER" };
    case "F10":
      return { action: "REPRINT_LAST" };
    default:
      return { action: "NONE" };
  }
}
