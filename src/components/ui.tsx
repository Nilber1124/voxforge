// Reusable UI primitives. Visual language: graphite surfaces, thin borders,
// violet/cyan accents reserved for active states.

import clsx from "clsx";
import { X } from "lucide-react";
import { useEffect, useId, useRef, useState, type ReactNode } from "react";

export function Card({ className, children }: { className?: string; children: ReactNode }) {
  return <section className={clsx("vf-card", className)}>{children}</section>;
}

export function CardHeader({
  icon,
  title,
  subtitle,
  right,
}: {
  icon?: ReactNode;
  title: string;
  subtitle?: string;
  right?: ReactNode;
}) {
  return (
    <header className="flex items-start justify-between gap-3 px-5 pt-4 pb-3">
      <div className="flex items-center gap-3 min-w-0">
        {icon && (
          <div className="grid size-8 shrink-0 place-items-center rounded-lg bg-surface-3 text-violet-soft">{icon}</div>
        )}
        <div className="min-w-0">
          <h3 className="text-[13px] font-semibold tracking-wide text-fg">{title}</h3>
          {subtitle && <p className="mt-0.5 text-xs text-muted">{subtitle}</p>}
        </div>
      </div>
      {right}
    </header>
  );
}

export function PageHeader({ title, subtitle, actions }: { title: string; subtitle?: string; actions?: ReactNode }) {
  return (
    <div className="mb-6 flex flex-wrap items-end justify-between gap-4">
      <div>
        <h1 className="text-[22px] font-semibold tracking-tight">{title}</h1>
        {subtitle && <p className="mt-1 max-w-2xl text-sm text-muted">{subtitle}</p>}
      </div>
      {actions && <div className="flex flex-wrap items-center gap-2">{actions}</div>}
    </div>
  );
}

type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";

export function Button({
  variant = "secondary",
  size = "md",
  icon,
  children,
  className,
  ...rest
}: React.ButtonHTMLAttributes<HTMLButtonElement> & {
  variant?: ButtonVariant;
  size?: "sm" | "md";
  icon?: ReactNode;
}) {
  return (
    <button
      type="button"
      {...rest}
      className={clsx(
        "inline-flex items-center justify-center gap-2 rounded-lg font-medium transition-[background,box-shadow,color,opacity] duration-150 disabled:pointer-events-none disabled:opacity-40",
        size === "sm" ? "h-8 px-3 text-xs" : "h-9 px-3.5 text-[13px]",
        variant === "primary" &&
          "bg-gradient-to-b from-violet-500 to-violet-600 text-white shadow-[0_0_0_1px_rgb(139_92_246/0.5),0_6px_18px_-8px_rgb(139_92_246/0.8)] hover:from-violet-400 hover:to-violet-500",
        variant === "secondary" && "border border-line-strong bg-surface-2 text-fg hover:bg-surface-3",
        variant === "ghost" && "text-muted hover:bg-surface-2 hover:text-fg",
        variant === "danger" && "border border-bad/30 bg-bad/10 text-bad hover:bg-bad/20",
        className,
      )}
    >
      {icon}
      {children}
    </button>
  );
}

export function IconButton({
  label,
  children,
  active,
  className,
  ...rest
}: React.ButtonHTMLAttributes<HTMLButtonElement> & { label: string; active?: boolean }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      {...rest}
      className={clsx(
        "grid size-8 place-items-center rounded-lg transition-colors disabled:opacity-40",
        active ? "bg-violet/15 text-violet-soft" : "text-muted hover:bg-surface-3 hover:text-fg",
        className,
      )}
    >
      {children}
    </button>
  );
}

export function Toggle({
  checked,
  onChange,
  label,
  disabled,
  accent = "violet",
}: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  disabled?: boolean;
  accent?: "violet" | "cyan";
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      title={label}
      disabled={disabled}
      onClick={() => onChange(!checked)}
      className={clsx(
        "relative h-5 w-9 shrink-0 rounded-full border transition-colors duration-200 disabled:opacity-40",
        checked
          ? accent === "violet"
            ? "border-violet/60 bg-violet/80"
            : "border-cyan/60 bg-cyan/70"
          : "border-line-strong bg-surface-3",
      )}
    >
      <span
        className={clsx(
          "absolute top-[2px] left-0 size-3.5 rounded-full bg-white shadow transition-transform duration-200",
          checked ? "translate-x-[17px]" : "translate-x-[1px]",
        )}
      />
    </button>
  );
}

/** Horizontal slider with label, live value and optional help tooltip. */
export function Slider({
  label,
  value,
  min,
  max,
  step = 1,
  format,
  onChange,
  help,
  disabled,
}: {
  label: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  format: (v: number) => string;
  onChange: (v: number) => void;
  help?: string;
  disabled?: boolean;
}) {
  const id = useId();
  const pct = ((value - min) / (max - min)) * 100;
  return (
    <div className={clsx("group", disabled && "opacity-45")}>
      <div className="mb-1.5 flex items-center justify-between text-xs">
        <label htmlFor={id} className="flex items-center gap-1.5 text-muted">
          {label}
          {help && <HelpTip text={help} />}
        </label>
        <span className="font-mono text-[11px] text-fg tabular">{format(value)}</span>
      </div>
      <input
        id={id}
        type="range"
        min={min}
        max={max}
        step={step}
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(Number(e.target.value))}
        className="vf-range w-full"
        style={{ "--vf-pct": `${pct}%` } as React.CSSProperties}
      />
    </div>
  );
}

export function HelpTip({ text }: { text: string }) {
  return (
    <span className="group/tip relative inline-flex">
      <span className="grid size-3.5 cursor-help place-items-center rounded-full border border-line-strong text-[9px] text-faint">
        ?
      </span>
      <span className="pointer-events-none absolute bottom-full left-1/2 z-50 mb-2 w-60 -translate-x-1/2 rounded-lg border border-line-strong bg-surface-3 px-3 py-2 text-[11px] leading-relaxed text-fg opacity-0 shadow-xl transition-opacity group-hover/tip:opacity-100">
        {text}
      </span>
    </span>
  );
}

export function Select({
  value,
  onChange,
  options,
  label,
  className,
  disabled,
}: {
  value: string;
  onChange: (v: string) => void;
  options: { value: string; label: string; disabled?: boolean }[];
  label: string;
  className?: string;
  disabled?: boolean;
}) {
  return (
    <select
      aria-label={label}
      value={value}
      disabled={disabled}
      onChange={(e) => onChange(e.target.value)}
      className={clsx(
        "h-9 w-full appearance-none rounded-lg border border-line-strong bg-surface-2 bg-[url('data:image/svg+xml;utf8,<svg xmlns=%22http://www.w3.org/2000/svg%22 width=%2212%22 height=%2212%22 viewBox=%220 0 24 24%22 fill=%22none%22 stroke=%22%239090a2%22 stroke-width=%222%22><path d=%22m6 9 6 6 6-6%22/></svg>')] bg-[length:12px] bg-[right_10px_center] bg-no-repeat pr-8 pl-3 text-[13px] text-fg outline-none transition-colors hover:border-white/20 focus:border-violet/60 disabled:opacity-50",
        className,
      )}
    >
      {options.map((o) => (
        <option key={o.value} value={o.value} disabled={o.disabled} className="bg-surface-2">
          {o.label}
        </option>
      ))}
    </select>
  );
}

export function TextInput({
  value,
  onChange,
  placeholder,
  label,
  autoFocus,
  onEnter,
  className,
  icon,
}: {
  value: string;
  onChange: (v: string) => void;
  placeholder?: string;
  label: string;
  autoFocus?: boolean;
  onEnter?: () => void;
  className?: string;
  icon?: ReactNode;
}) {
  return (
    <div className={clsx("relative", className)}>
      {icon && <span className="pointer-events-none absolute top-1/2 left-3 -translate-y-1/2 text-faint">{icon}</span>}
      <input
        aria-label={label}
        value={value}
        placeholder={placeholder}
        autoFocus={autoFocus}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => e.key === "Enter" && onEnter?.()}
        className={clsx(
          "h-9 w-full rounded-lg border border-line-strong bg-surface-2 pr-3 text-[13px] text-fg placeholder:text-faint outline-none transition-colors focus:border-violet/60",
          icon ? "pl-9" : "pl-3",
        )}
      />
    </div>
  );
}

export function Badge({
  tone = "neutral",
  children,
  pulse,
}: {
  tone?: "neutral" | "ok" | "warn" | "bad" | "violet" | "cyan";
  children: ReactNode;
  pulse?: boolean;
}) {
  return (
    <span
      className={clsx(
        "inline-flex items-center gap-1.5 rounded-full border px-2 py-0.5 text-[11px] font-medium",
        tone === "neutral" && "border-line-strong bg-surface-2 text-muted",
        tone === "ok" && "border-ok/25 bg-ok/10 text-ok",
        tone === "warn" && "border-warn/25 bg-warn/10 text-warn",
        tone === "bad" && "border-bad/25 bg-bad/10 text-bad",
        tone === "violet" && "border-violet/30 bg-violet/10 text-violet-soft",
        tone === "cyan" && "border-cyan/30 bg-cyan/10 text-cyan",
      )}
    >
      <span className={clsx("size-1.5 rounded-full bg-current", pulse && "animate-pulse-soft")} />
      {children}
    </span>
  );
}

export function Modal({
  open,
  onClose,
  title,
  children,
  footer,
  width = "max-w-lg",
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  children: ReactNode;
  footer?: ReactNode;
  width?: string;
}) {
  const ref = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);
  if (!open) return null;
  return (
    <div
      className="fixed inset-0 z-50 grid place-items-center bg-black/60 p-6 backdrop-blur-[2px] animate-fade-in"
      onMouseDown={(e) => e.target === e.currentTarget && onClose()}
    >
      <div
        ref={ref}
        role="dialog"
        aria-modal="true"
        aria-label={title}
        className={clsx("vf-card flex max-h-[85vh] w-full flex-col overflow-hidden", width)}
      >
        <div className="flex items-center justify-between border-b border-line px-5 py-3.5">
          <h2 className="text-sm font-semibold">{title}</h2>
          <IconButton label="Cerrar" onClick={onClose}>
            <X size={16} />
          </IconButton>
        </div>
        <div className="min-h-0 flex-1 overflow-y-auto px-5 py-4">{children}</div>
        {footer && <div className="flex justify-end gap-2 border-t border-line px-5 py-3">{footer}</div>}
      </div>
    </div>
  );
}

export function Field({ label, hint, children }: { label: string; hint?: string; children: ReactNode }) {
  return (
    <div className="space-y-1.5">
      <div className="text-xs font-medium text-muted">{label}</div>
      {children}
      {hint && <p className="text-[11px] leading-relaxed text-faint">{hint}</p>}
    </div>
  );
}

export function SettingRow({
  title,
  description,
  children,
}: {
  title: string;
  description?: string;
  children: ReactNode;
}) {
  return (
    <div className="flex items-center justify-between gap-6 py-3.5">
      <div className="min-w-0">
        <div className="text-[13px] font-medium">{title}</div>
        {description && <div className="mt-0.5 text-xs leading-relaxed text-muted">{description}</div>}
      </div>
      <div className="shrink-0">{children}</div>
    </div>
  );
}

export function EmptyState({
  icon,
  title,
  description,
  action,
}: {
  icon: ReactNode;
  title: string;
  description: string;
  action?: ReactNode;
}) {
  return (
    <div className="flex flex-col items-center justify-center rounded-2xl border border-dashed border-line-strong px-6 py-16 text-center">
      <div className="mb-4 grid size-12 place-items-center rounded-xl bg-surface-2 text-violet-soft">{icon}</div>
      <h3 className="text-sm font-semibold">{title}</h3>
      <p className="mt-1.5 max-w-sm text-xs leading-relaxed text-muted">{description}</p>
      {action && <div className="mt-5">{action}</div>}
    </div>
  );
}

/** Debounces rapid slider changes to the backend while keeping the UI instant. */
export function useDebouncedCallback<T>(fn: (v: T) => void, ms = 40) {
  const timer = useRef<number | null>(null);
  const latest = useRef(fn);
  latest.current = fn;
  return (v: T) => {
    if (timer.current) window.clearTimeout(timer.current);
    timer.current = window.setTimeout(() => latest.current(v), ms);
  };
}

/** Local state that follows an external value but can be edited instantly. */
export function useLiveValue<T>(external: T): [T, (v: T) => void] {
  const [v, setV] = useState(external);
  const editing = useRef(0);
  useEffect(() => {
    if (Date.now() - editing.current > 400) setV(external);
  }, [external]);
  return [
    v,
    (nv: T) => {
      editing.current = Date.now();
      setV(nv);
    },
  ];
}
