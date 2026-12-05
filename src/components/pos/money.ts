interface ScaledDec {
  coeff: bigint;
  scale: number;
}

const DEC_REGEX = /^([+-])?(\d+(?:\.\d*)?|\.\d+)(?:[eE]([+-]?\d+))?$/;

function parseDec(input: number | string): ScaledDec {
  const raw =
    typeof input === "number"
      ? Number.isFinite(input)
        ? input.toString()
        : "0"
      : input.trim();

  if (!raw) return { coeff: 0n, scale: 0 };

  const match = DEC_REGEX.exec(raw);
  if (!match) return { coeff: 0n, scale: 0 };

  const sign = match[1] === "-" ? -1n : 1n;
  const mantissa = match[2];
  const exp = match[3] ? parseInt(match[3], 10) : 0;

  const dotIdx = mantissa.indexOf(".");
  const intPart = dotIdx >= 0 ? mantissa.slice(0, dotIdx) : mantissa;
  const fracPart = dotIdx >= 0 ? mantissa.slice(dotIdx + 1) : "";
  const digits = `${intPart}${fracPart}`.replace(/^0+(?=\d)/, "");

  let coeff = sign * BigInt(digits || "0");
  let scale = fracPart.length - exp;

  if (scale < 0) {
    coeff *= 10n ** BigInt(-scale);
    scale = 0;
  }

  return { coeff, scale };
}

function roundHalfUp(dec: ScaledDec, dp: number): ScaledDec {
  if (dec.scale === dp) return dec;
  if (dec.scale < dp) {
    return {
      coeff: dec.coeff * 10n ** BigInt(dp - dec.scale),
      scale: dp,
    };
  }

  const diff = dec.scale - dp;
  const divisor = 10n ** BigInt(diff);
  const quotient = dec.coeff / divisor;
  const remainder = dec.coeff % divisor;
  const absRem = remainder < 0n ? -remainder : remainder;
  const half = divisor / 2n;

  let rounded = quotient;
  if (absRem >= half && absRem > 0n) {
    rounded += dec.coeff >= 0n ? 1n : -1n;
  }

  return { coeff: rounded, scale: dp };
}

function decToNumber(dec: ScaledDec): number {
  if (dec.coeff === 0n) return 0;
  if (dec.scale <= 0) {
    return Number(dec.coeff * 10n ** BigInt(-dec.scale));
  }
  const sign = dec.coeff < 0n ? "-" : "";
  const absStr = (dec.coeff < 0n ? -dec.coeff : dec.coeff)
    .toString()
    .padStart(dec.scale + 1, "0");
  const splitIdx = absStr.length - dec.scale;
  return Number(`${sign}${absStr.slice(0, splitIdx)}.${absStr.slice(splitIdx)}`);
}

function alignAddSub(a: ScaledDec, b: ScaledDec): [bigint, bigint, number] {
  const scale = Math.max(a.scale, b.scale);
  const aCoeff =
    a.scale < scale ? a.coeff * 10n ** BigInt(scale - a.scale) : a.coeff;
  const bCoeff =
    b.scale < scale ? b.coeff * 10n ** BigInt(scale - b.scale) : b.coeff;
  return [aCoeff, bCoeff, scale];
}

export function roundMoney(val: number | string): number {
  return decToNumber(roundHalfUp(parseDec(val), 2));
}

export function roundQty(val: number | string): number {
  return decToNumber(roundHalfUp(parseDec(val), 4));
}

export function addQty(a: number | string, b: number | string): number {
  const [ac, bc, scale] = alignAddSub(parseDec(a), parseDec(b));
  return decToNumber(roundHalfUp({ coeff: ac + bc, scale }, 4));
}

export function mulQty(qty: number | string, factor: number | string): number {
  const q = roundHalfUp(parseDec(qty), 4);
  const f = roundHalfUp(parseDec(factor), 4);
  return decToNumber(
    roundHalfUp({ coeff: q.coeff * f.coeff, scale: q.scale + f.scale }, 4)
  );
}

export function compareQty(a: number | string, b: number | string): number {
  const ac = roundHalfUp(parseDec(a), 4).coeff;
  const bc = roundHalfUp(parseDec(b), 4).coeff;
  return ac < bc ? -1 : ac > bc ? 1 : 0;
}

export function toCents(val: number | string): bigint {
  return roundHalfUp(parseDec(val), 2).coeff;
}

export function addMoney(a: number | string, b: number | string): number {
  const [ac, bc, scale] = alignAddSub(parseDec(a), parseDec(b));
  return decToNumber(roundHalfUp({ coeff: ac + bc, scale }, 2));
}

export function subMoney(a: number | string, b: number | string): number {
  const [ac, bc, scale] = alignAddSub(parseDec(a), parseDec(b));
  return decToNumber(roundHalfUp({ coeff: ac - bc, scale }, 2));
}

export function calcLineGross(
  qtyInput: number | string,
  unitPrice: number | string
): number {
  const q = roundHalfUp(parseDec(qtyInput), 4);
  const p = roundHalfUp(parseDec(unitPrice), 2);
  return decToNumber(
    roundHalfUp({ coeff: q.coeff * p.coeff, scale: q.scale + p.scale }, 2)
  );
}

/**
 * Divide a total monetary amount by a quantity (4dp) and round half-up to 2dp.
 */
export function divMoney(
  totalAmount: number | string,
  qtyInput: number | string
): number {
  const total = roundHalfUp(parseDec(totalAmount), 2);
  const qty = roundHalfUp(parseDec(qtyInput), 4);
  if (qty.coeff <= 0n || total.coeff === 0n) return 0;

  // We want (total.coeff / 10^2) / (qty.coeff / 10^4) rounded half-up to 2dp (scale = 2).
  // Scaled by 10^2 => quotient of (total.coeff * 10^4 * 10^2) / (qty.coeff * 10^2) = (total.coeff * 10^4) / qty.coeff,
  // with half-up tie break: remainder * 2 >= qty.coeff.
  const scaleFactor = 10n ** BigInt(qty.scale); // 10^4
  const numerator = total.coeff * scaleFactor;
  const quotient = numerator / qty.coeff;
  const remainder = numerator % qty.coeff;
  const absRem = remainder < 0n ? -remainder : remainder;
  const rounded =
    absRem * 2n >= qty.coeff ? quotient + (numerator >= 0n ? 1n : -1n) : quotient;
  return decToNumber({ coeff: rounded, scale: 2 });
}

export function calcPercentAmount(
  baseAmount: number | string,
  percent: number | string
): number {
  const base = roundHalfUp(parseDec(baseAmount), 2);
  const pct = parseDec(percent);
  return decToNumber(
    roundHalfUp(
      { coeff: base.coeff * pct.coeff, scale: base.scale + pct.scale + 2 },
      2
    )
  );
}

export function formatCurrency(
  val: number,
  currencyCode = "IDR"
): string {
  const code = (currencyCode || "IDR").trim().toUpperCase();
  try {
    return new Intl.NumberFormat("id-ID", {
      style: "currency",
      currency: code,
      maximumFractionDigits: code === "IDR" ? 0 : 2,
    }).format(val);
  } catch {
    return `${code} ${val.toLocaleString("id-ID")}`;
  }
}
