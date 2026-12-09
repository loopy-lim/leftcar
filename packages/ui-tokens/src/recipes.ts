import { cva, type VariantProps } from "class-variance-authority";

/** Utilities compile on both Tailwind DOM and Uniwind native renderers. */
export const actionVariants = cva("flex flex-row items-center justify-center gap-1.5 rounded-md border border-transparent", {
  variants: {
    variant: {
      primary: "bg-action text-action-ink",
      secondary: "bg-subtle text-ink border-line",
      ghost: "bg-transparent text-ink",
      danger: "bg-danger-subtle text-ink border-danger",
    },
    target: { desktop: "", touch: "" },
    size: {
      default: "min-h-11 min-w-11 px-3 py-2",
      compact: "min-h-11 min-w-11 px-2.5 py-1.5",
      icon: "h-11 w-11 p-2",
    },
    disabled: { true: "bg-subtle text-muted-foreground border-outline", false: "active:opacity-80" },
  },
  compoundVariants: [
    { target: "touch", size: ["default", "compact"], className: "min-h-12 min-w-12" },
    { target: "touch", size: "icon", className: "h-12 w-12" },
  ],
  defaultVariants: { variant: "primary", size: "default", target: "desktop", disabled: false },
});
export type ActionVariantProps = VariantProps<typeof actionVariants>;

export const actionLabelVariants = cva("text-body font-semibold text-center", {
  variants: {
    variant: { primary: "text-action-ink", secondary: "text-ink", ghost: "text-ink", danger: "text-ink" },
    disabled: { true: "text-muted-foreground", false: "" },
  },
  defaultVariants: { variant: "primary", disabled: false },
});

export const textVariants = cva("text-ink", {
  variants: {
    variant: {
      caption: "text-caption", body: "text-body", title: "text-title font-semibold",
      heading: "text-heading font-semibold", code: "text-code font-mono tabular-nums",
    },
    tone: { ink: "text-ink", muted: "text-muted-foreground" },
  },
  defaultVariants: { variant: "body", tone: "ink" },
});
export type TextVariantProps = VariantProps<typeof textVariants>;

export const surfaceVariants = cva("gap-2", {
  variants: { variant: {
    plain: "bg-transparent", card: "rounded-lg border border-outline bg-surface p-3",
    inset: "rounded-md border border-line bg-subtle p-2.5",
  } },
  defaultVariants: { variant: "plain" },
});
export type SurfaceVariantProps = VariantProps<typeof surfaceVariants>;

export const inputVariants = cva("min-h-11 rounded-md border bg-surface px-3 py-2 text-body text-ink", {
  variants: { invalid: { true: "border-danger", false: "border-outline" }, target: { desktop: "", touch: "min-h-12" } },
  defaultVariants: { invalid: false },
});

/**
 * Custom-rendered slots (OTP cells, PIN boxes) draw the value; the real input
 * sits on top of them and only forwards touch, focus, autofill and paste.
 * Android EditText paints `color: #00000000` as black, so the text is hidden
 * with view opacity. RN parses only solid/dotted/dashed outline styles, so
 * `outline-none` leaves the inherited 2px focus outline in place; the outline
 * is cleared by width and offset instead.
 */
export const overlayInputClass =
  "absolute inset-0 h-full w-full border-transparent bg-transparent opacity-0 dark:bg-transparent " +
  "focus:border-transparent focus:ring-0 focus:outline-0 focus:outline-offset-0 " +
  "web:focus:outline-none web:focus:outline-0 web:focus:outline-offset-0";

export const noticeVariants = cva("gap-2 rounded-md border bg-subtle p-3", {
  variants: { tone: { info: "border-line bg-subtle", error: "border-danger bg-danger-subtle" } },
  defaultVariants: { tone: "info" },
});
