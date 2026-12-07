import type { ButtonHTMLAttributes, ReactNode } from "react";

interface HardwareButtonProps extends ButtonHTMLAttributes<HTMLButtonElement> {
  label?: string;
  active?: boolean;
  variant?: "satellite" | "micro" | "pill";
  children: ReactNode;
}

export function triggerHaptic(ms = 8) {
  try {
    if (typeof navigator !== "undefined" && "vibrate" in navigator) {
      navigator.vibrate(ms);
    }
  } catch {
    // ignore unsupported environments
  }
}

export function HardwareButton({
  label,
  active = false,
  variant = "satellite",
  className = "",
  onClick,
  children,
  ...rest
}: HardwareButtonProps) {
  return (
    <div className={`hw-btn-slot hw-variant-${variant}`}>
      {label && variant === "satellite" && <span className="hw-engraved-label">{label}</span>}
      <button
        type="button"
        className={`hw-btn hw-btn-${variant} ${className}`}
        data-active={active}
        onClick={(e) => {
          triggerHaptic(8);
          onClick?.(e);
        }}
        {...rest}
      >
        {children}
      </button>
      {label && variant === "micro" && <span className="hw-engraved-label">{label}</span>}
    </div>
  );
}
