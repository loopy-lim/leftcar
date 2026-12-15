import type { InputRef, JSX, ViewRef } from "nsh";
import { Canvas, platform, signal, Text, token, View } from "nsh";
import {
  Button as BaseButton,
  Dialog as BaseDialog,
  Input as BaseInput,
  Switch as BaseSwitch,
} from "nsh/base";
import { Icon, type IconName, type IconTone } from "./icons";

export type ButtonVariant = "selected" | "primary" | "secondary" | "ghost" | "danger";
export type ButtonSize = "default" | "compact" | "icon";

function buttonContainerClass(variant: ButtonVariant, size: ButtonSize): string {
  const base =
    "flex-row items-center justify-center gap-2 rounded-(--radius) transition-colors duration-150 focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-45";
  const sizing =
    size === "icon"
      ? "h-8 w-8 p-0"
      : size === "compact"
        ? "h-8 px-3"
        : "h-9 px-3.5";
  switch (variant) {
    case "selected":
      return `${base} ${sizing} bg-accent active:bg-active`;
    case "primary":
      return `${base} ${sizing} bg-primary hover:opacity-90 active:opacity-80`;
    case "danger":
      return `${base} ${sizing} bg-destructive hover:opacity-90 active:opacity-80`;
    case "ghost":
      return `${base} ${sizing} bg-transparent hover:bg-accent active:bg-active`;
    default:
      return `${base} ${sizing} border border-line bg-secondary hover:bg-accent active:bg-active`;
  }
}

function buttonTextClass(variant: ButtonVariant, size: ButtonSize): string {
  const font = size === "compact" ? "text-xs font-semibold" : "text-sm font-semibold";
  switch (variant) {
    case "primary":
      return `${font} text-primary-foreground`;
    case "danger":
      return `${font} text-destructive-foreground`;
    default:
      return `${font} text-foreground`;
  }
}

function buttonIconTone(variant: ButtonVariant): IconTone {
  if (variant === "danger") return "onDanger";
  if (variant === "primary") return "onPrimary";
  return "default";
}

export function Button(props: {
  variant?: ButtonVariant;
  size?: ButtonSize;
  icon?: IconName;
  label?: string;
  accessibilityLabel?: string;
  disabled?: boolean;
  busy?: boolean;
  testID?: string;
  class?: string;
  onPress?: () => void;
  children?: JSX.Element;
}) {
  const variant = () => props.variant ?? "secondary";
  const size = () => props.size ?? "default";
  return (
    <BaseButton
      testID={props.testID}
      disabled={Boolean(props.disabled || props.busy)}
      busy={props.busy}
      accessibilityLabel={props.accessibilityLabel ?? props.label}
      onPress={props.onPress}
      class={`${buttonContainerClass(variant(), size())} ${props.class ?? ""}`}
    >
      <If when={props.icon}>
        {(name) => (
          <Icon
            name={name()}
            size={size() === "compact" ? 14 : 16}
            tone={buttonIconTone(variant())}
          />
        )}
      </If>
      <If when={props.label && size() !== "icon"}>
        <Text class={buttonTextClass(variant(), size())}>{props.label}</Text>
      </If>
      {props.children}
    </BaseButton>
  );
}

export function Stage(props: {
  wide: boolean;
  title: string;
  description: string;
  children: JSX.Element;
}) {
  return (
    <View class={props.wide ? "flex-row items-center gap-6 py-3" : "items-start gap-4 py-2"}>
      <View class={props.wide ? "min-w-0 flex-1 gap-1.5" : "w-full gap-1.5"}>
        <Text role="header" class="text-xl font-semibold text-foreground">{props.title}</Text>
        <Text class="text-sm leading-5 text-muted-foreground">{props.description}</Text>
      </View>
      {props.children}
    </View>
  );
}

export function Card(props: {
  variant?: "card" | "subtle" | "plain";
  class?: string;
  testID?: string;
  children?: JSX.Element;
}) {
  const variantClass = () => {
    switch (props.variant ?? "card") {
      case "subtle":
        return "rounded-(--radius) bg-subtle p-3";
      case "plain":
        return "p-0";
      default:
        return "rounded-(--radius-card) border border-border bg-card p-4";
    }
  };
  return (
    <View testID={props.testID} class={`${variantClass()} ${props.class ?? ""}`}>
      {props.children}
    </View>
  );
}

export function Badge(props: {
  label: string;
  tone?: "neutral" | "live" | "warning" | "danger";
  dot?: boolean;
  class?: string;
}) {
  const toneClass = () => {
    switch (props.tone ?? "neutral") {
      case "live":
        return "border border-live-border bg-live-subtle";
      case "warning":
        return "border border-line bg-warning-subtle";
      case "danger":
        return "border border-line bg-danger-subtle";
      default:
        return "border border-line bg-subtle";
    }
  };
  const labelClass = () => {
    switch (props.tone ?? "neutral") {
      case "live":
        return "text-live";
      case "warning":
        return "text-warning";
      case "danger":
        return "text-destructive";
      default:
        return "text-muted-foreground";
    }
  };
  const dotClass = () => {
    switch (props.tone ?? "neutral") {
      case "live":
        return "bg-live";
      case "warning":
        return "bg-warning";
      case "danger":
        return "bg-destructive";
      default:
        return "bg-dim";
    }
  };
  return (
    <View
      class={`flex-row items-center gap-1.5 rounded-full px-2.5 py-1 ${toneClass()} ${props.class ?? ""}`}
    >
      <If when={props.dot}>
        <View class={`h-2 w-2 rounded-full ${dotClass()}`} />
      </If>
      <Text class={`text-xs font-medium tabular-nums ${labelClass()}`}>{props.label}</Text>
    </View>
  );
}

export function Notice(props: {
  tone?: "info" | "warning" | "error" | "live";
  title?: string;
  body?: string;
  action?: JSX.Element;
  class?: string;
  testID?: string;
}) {
  const containerClass = () => {
    switch (props.tone ?? "info") {
      case "error":
        return "border border-line bg-danger-subtle";
      case "warning":
        return "border border-line bg-warning-subtle";
      case "live":
        return "border border-live-border bg-live-subtle";
      default:
        return "border border-line bg-subtle";
    }
  };
  const titleClass = () => {
    switch (props.tone ?? "info") {
      case "error":
        return "text-destructive";
      case "warning":
        return "text-warning";
      case "live":
        return "text-live";
      default:
        return "text-foreground";
    }
  };
  return (
    <View
      testID={props.testID}
      role={props.tone === "error" ? "alert" : undefined}
      class={`gap-2 rounded-(--radius) p-3 ${containerClass()} ${props.class ?? ""}`}
    >
      <If when={props.title}>
        <Text class={`text-sm font-semibold ${titleClass()}`}>{props.title}</Text>
      </If>
      <If when={props.body}>
        <Text class="text-xs leading-5 text-muted-foreground">{props.body}</Text>
      </If>
      <If when={props.action}>
        <View class="flex-row flex-wrap items-center gap-2 pt-0.5">{props.action}</View>
      </If>
    </View>
  );
}

export function Toggle(props: {
  checked: boolean;
  disabled?: boolean;
  accessibilityLabel: string;
  testID?: string;
  onChange: (checked: boolean) => void;
}) {
  return (
    <BaseSwitch
      testID={props.testID}
      checked={props.checked}
      disabled={props.disabled}
      accessibilityLabel={props.accessibilityLabel}
      onChange={({ checked }) => props.onChange(checked)}
      trackClass="h-6 w-11 rounded-full bg-subtle border border-line p-0.5 transition-colors duration-150 checked:bg-primary checked:border-primary disabled:opacity-45"
      thumbClass="h-4.5 w-4.5 rounded-full bg-card transition-transform duration-150 checked:bg-primary-foreground"
    />
  );
}

export function Field(props: {
  label: string;
  value: string;
  placeholder?: string;
  help?: string;
  error?: string | null;
  disabled?: boolean;
  testID?: string;
  keyboardType?: "default" | "decimal-pad" | "email-address" | "url";
  returnKeyType?: "next" | "done";
  onChange: (value: string) => void;
  onSubmit?: () => void;
  ref?: (input: InputRef) => void;
}) {
  const hintRef = signal<ViewRef>();
  const message = () => props.error ?? props.help;
  return (
    <View class="gap-1.5">
      <Text class="text-xs font-medium text-muted-foreground">{props.label}</Text>
      <BaseInput
        ref={props.ref}
        testID={props.testID}
        value={props.value}
        placeholder={props.placeholder}
        style={{ placeholderColor: token("muted-foreground") }}
        disabled={props.disabled}
        accessibilityLabel={props.label}
        accessibilityState={{ invalid: Boolean(props.error) }}
        accessibilityDescribedBy={message() ? hintRef() ?? null : null}
        keyboardType={props.keyboardType}
        returnKeyType={props.returnKeyType}
        onChange={({ value }) => props.onChange(value)}
        onSubmit={() => props.onSubmit?.()}
        class={`h-11 rounded-(--radius) border bg-subtle px-3 text-sm text-foreground ${
          props.error ? "border-destructive" : "border-input focus-visible:border-ring"
        }`}
      />
      <If when={message()}>
        <Text
          ref={hintRef}
          class={`text-xs ${props.error ? "text-destructive" : "text-muted-foreground"}`}
        >
          {message()}
        </Text>
      </If>
    </View>
  );
}

export function AppDialog(props: {
  open: boolean;
  title: string;
  description?: string;
  closeLabel: string;
  testID?: string;
  widthClass?: string;
  onOpenChange: (open: boolean) => void;
  children?: JSX.Element;
  footer?: JSX.Element;
}) {
  return (
    <BaseDialog
      testID={props.testID}
      open={props.open}
      onOpenChange={(e) => props.onOpenChange(e.open)}
      accessibilityLabel={props.title}
      accessibilityDescription={props.description}
      animation="fade"
      backdropClass={platform.desktop ? "bg-transparent" : "bg-black/45"}
      class={`m-auto max-h-[88%] max-w-[92%] overflow-hidden rounded-(--radius-card) border border-border bg-card shadow-lg ${props.widthClass ?? "w-[480px]"}`}
    >
      <View class="flex-row items-center justify-between gap-3 border-b border-line bg-card px-5 py-4">
        <View class="min-w-0 flex-1 gap-1">
          <Text role="header" class="text-lg font-semibold text-foreground">
            {props.title}
          </Text>
          <If when={props.description}>
            <Text class="text-xs leading-5 text-muted-foreground">{props.description}</Text>
          </If>
        </View>
        <Button
          variant="secondary"
          size="icon"
          icon="x"
          accessibilityLabel={props.closeLabel}
          onPress={() => props.onOpenChange(false)}
        />
      </View>
      <View class="min-h-0 flex-1 gap-3 p-4">{props.children}</View>
      <If when={props.footer}>
        <View class="flex-row flex-wrap justify-end gap-2 border-t border-line bg-subtle px-4 py-3">
          {props.footer}
        </View>
      </If>
    </BaseDialog>
  );
}

export function DisplayMiniature(props: {
  width: number;
  height: number;
  active?: boolean;
}) {
  return (
    <Canvas
      style={{ width: 52, height: 34, pointerEvents: "none" }}
      draw={(cx, { width: cw, height: ch }) => {
        const aspect = props.width > 0 && props.height > 0 ? props.width / props.height : 16 / 9;
        const clamped = Math.max(1.2, Math.min(2.4, aspect));
        const maxW = cw - 8;
        const maxH = ch - 10;
        let rectW = maxW;
        let rectH = rectW / clamped;
        if (rectH > maxH) {
          rectH = maxH;
          rectW = rectH * clamped;
        }
        const x = (cw - rectW) / 2;
        const y = (maxH - rectH) / 2 + 2;

        cx.strokeStyle = props.active ? token("live") : token("muted-foreground");
        cx.lineWidth = 1.6;
        cx.beginPath();
        cx.roundRect(x, y, rectW, rectH, 3);
        cx.stroke();

        // Stand neck + base
        const midX = cw / 2;
        const neckTop = y + rectH;
        const baseY = ch - 3;
        cx.beginPath();
        cx.moveTo(midX, neckTop);
        cx.lineTo(midX, baseY);
        cx.moveTo(midX - 8, baseY);
        cx.lineTo(midX + 8, baseY);
        cx.stroke();
      }}
    />
  );
}

export function QrCodeView(props: { size: number; modules: boolean[]; pixelSize?: number }) {
  const dim = () => props.pixelSize ?? 192;
  return (
    <View class="items-center justify-center rounded-(--radius) border border-line bg-white p-3">
      <Canvas
        style={{ width: dim(), height: dim(), pointerEvents: "none" }}
        draw={(cx, { width, height }) => {
          const n = props.size;
          if (n <= 0 || props.modules.length < n * n) return;
          cx.fillStyle = "#FFFFFF";
          cx.fillRect(0, 0, width, height);
          const cell = Math.min(width, height) / n;
          cx.fillStyle = "#09090B";
          for (let row = 0; row < n; row++) {
            for (let col = 0; col < n; col++) {
              if (props.modules[row * n + col]) {
                cx.fillRect(col * cell, row * cell, Math.ceil(cell), Math.ceil(cell));
              }
            }
          }
        }}
      />
    </View>
  );
}
