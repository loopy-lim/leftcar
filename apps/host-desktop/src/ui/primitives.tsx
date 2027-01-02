import {
  Children,
  type ButtonHTMLAttributes,
  type HTMLAttributes,
  type InputHTMLAttributes,
  type MouseEvent,
} from "react";
import {
  actionLabelVariants,
  actionVariants,
  cn,
  inputVariants,
  noticeVariants,
  surfaceVariants,
  textVariants,
  type ActionVariantProps,
  type SurfaceVariantProps,
  type TextVariantProps,
} from "@leftcar/ui-tokens";
import {
  Alert,
  Badge,
  Button as UniKitButton,
  Card,
  CardContent,
  CardDescription,
  CardFooter,
  CardHeader,
  CardTitle,
  Input as UniKitInput,
  Label as UniKitLabel,
  Separator,
  Switch as UniKitSwitch,
} from "@unikit-bridge/ui";
import {
  Text as UniKitText,
  View as UniKitView,
  type BridgeRole,
} from "@unikit-bridge/ui/primitives";

export {
  Alert,
  Badge,
  Card,
  CardHeader,
  CardTitle,
  CardDescription,
  CardContent,
  CardFooter,
  Separator,
  UniKitButton,
  UniKitInput,
  UniKitLabel,
  UniKitSwitch,
};

type ButtonProps = ButtonHTMLAttributes<HTMLButtonElement> &
  ActionVariantProps & { busy?: boolean };

export function Button({
  variant,
  size,
  busy = false,
  disabled = false,
  className,
  type = "button",
  id,
  "aria-label": ariaLabel,
  children,
  ...props
}: ButtonProps) {
  const blocked = disabled || busy;
  const hoverClass =
    variant === "ghost" || variant === "secondary"
      ? "hover:bg-hover"
      : "hover:opacity-90";
  const unikitVariant =
    variant === "danger"
      ? "destructive"
      : variant === "primary" || !variant
        ? "default"
        : variant;
  const unikitSize = size === "compact" ? "sm" : (size ?? "default");
  const labelClass = cn(
    actionLabelVariants({ variant, disabled: blocked }),
    "text-body font-semibold",
  );
  const content = Children.map(children, (child) =>
    typeof child === "string" || typeof child === "number" ? (
      <UniKitText className={labelClass}>{child}</UniKitText>
    ) : (
      child
    ),
  );
  const htmlProps = { ...props, type } as Record<string, unknown>;

  return (
    <UniKitButton
      {...htmlProps}
      nativeID={id}
      accessibilityLabel={ariaLabel}
      variant={unikitVariant}
      size={unikitSize}
      disabled={blocked}
      aria-busy={busy || undefined}
      className={cn(
        actionVariants({ variant, size, disabled: blocked }),
        size !== "icon" && "h-auto",
        "cursor-pointer text-body font-semibold web:transition-colors focus-visible:outline-2 focus-visible:outline-offset-1 focus-visible:outline-focus web:focus-visible:outline-solid web:focus-visible:outline-2 disabled:cursor-default",
        !blocked && hoverClass,
        className,
      )}
    >
      {content}
    </UniKitButton>
  );
}

export function Field({
  invalid = false,
  className,
  id,
  "aria-label": ariaLabel,
  value,
  defaultValue,
  ...props
}: InputHTMLAttributes<HTMLInputElement> & { invalid?: boolean }) {
  const htmlProps = props as Record<string, unknown>;
  return (
    <UniKitInput
      {...htmlProps}
      nativeID={id}
      accessibilityLabel={ariaLabel}
      value={value !== undefined ? String(value) : undefined}
      defaultValue={defaultValue !== undefined ? String(defaultValue) : undefined}
      aria-invalid={invalid || undefined}
      className={cn(
        inputVariants({ invalid }),
        "h-auto web:transition-colors focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus web:focus-visible:outline-solid web:focus-visible:outline-2 disabled:bg-subtle",
        className,
      )}
    />
  );
}

export function Text({
  variant,
  tone,
  className,
  id,
  role,
  "aria-label": ariaLabel,
  ...props
}: HTMLAttributes<HTMLSpanElement> & TextVariantProps) {
  const htmlProps = props as Record<string, unknown>;
  return (
    <UniKitText
      {...htmlProps}
      nativeID={id}
      accessibilityRole={role as BridgeRole | undefined}
      accessibilityLabel={ariaLabel}
      className={cn(textVariants({ variant, tone }), className)}
    />
  );
}

export function Surface({
  variant,
  className,
  id,
  "aria-label": ariaLabel,
  ...props
}: HTMLAttributes<HTMLDivElement> & SurfaceVariantProps) {
  const htmlProps = props as Record<string, unknown>;
  const resolvedClass = cn(surfaceVariants({ variant }), className);
  if (variant === "card") {
    return (
      <Card
        {...htmlProps}
        nativeID={id}
        accessibilityLabel={ariaLabel}
        className={resolvedClass}
      />
    );
  }
  return (
    <UniKitView
      {...htmlProps}
      nativeID={id}
      accessibilityLabel={ariaLabel}
      className={resolvedClass}
    />
  );
}

export function Notice({
  tone = "info",
  className,
  id,
  "aria-label": ariaLabel,
  ...props
}: HTMLAttributes<HTMLDivElement> & { tone?: "info" | "error" }) {
  return (
    <div
      {...props}
      id={id}
      aria-label={ariaLabel}
      role={tone === "error" ? "alert" : "status"}
      className={cn(noticeVariants({ tone }), "text-body text-foreground [overflow-wrap:anywhere]", className)}
    />
  );
}

export function Toggle({
  checked,
  busy = false,
  disabled = false,
  className,
  id,
  "aria-label": ariaLabel,
  onClick,
  ...props
}: ButtonHTMLAttributes<HTMLButtonElement> & { checked: boolean; busy?: boolean }) {
  const blocked = disabled || busy;
  const htmlProps = props as Record<string, unknown>;
  return (
    <UniKitSwitch
      {...htmlProps}
      nativeID={id}
      accessibilityLabel={ariaLabel}
      checked={checked}
      disabled={blocked}
      aria-busy={busy || undefined}
      onCheckedChange={
        onClick
          ? () => onClick({} as MouseEvent<HTMLButtonElement>)
          : undefined
      }
      className={cn(
        "h-11 min-w-11 cursor-pointer border-x-[6px] border-y-[13px] border-transparent bg-clip-padding focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus web:focus-visible:outline-solid web:focus-visible:outline-2 disabled:cursor-default",
        className,
      )}
    />
  );
}
