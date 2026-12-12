// PIN length — single frontend source of truth (M8).
//
// The backend enforces the same length in kasir-core/src/auth.rs
// (PIN_LENGTH = 6, validate_pin_format). The two values must stay in
// sync: a PIN the frontend accepts must never be rejected by the
// backend, and vice versa. DESIGN.md §3.2 already says 6 digits;
// §5.1 used to say "4–6 digits" — corrected to 6 in M8, because the
// 4-digit PINs (1234 Owner / 1111 Kasir) existed only in the UI
// prototype's demo login, never in the real app.
export const PIN_LENGTH = 6;

export function isValidPinFormat(pin: string): boolean {
  return pin.length === PIN_LENGTH && /^\d+$/.test(pin);
}

export const PIN_ERROR_MESSAGE = `PIN harus ${PIN_LENGTH} digit angka.`;
