import type { InputRef, JSX, ViewRef } from "nsh";
import { Canvas, signal, Text, token, View } from "nsh";
import {
  Button as BaseButton,
  Input as BaseInput,
  Sheet as BaseSheet,
  Switch as BaseSwitch,
} from "nsh/base";
import { Icon, type IconName, type IconTone } from "./icons";

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";
export type ButtonSize = "default" | "compact" | "icon";

function buttonContainerClass(variant: ButtonVariant, size: ButtonSize): string {
  const base =
    "flex-row items-center justify-center gap-2 rounded-(--radius) transition-colors duration-150 focus-visible:outline-2 focus-visible:outline-ring disabled:opacity-45";
  const sizing =
    size === "icon"
      ? "h-11 w-11 p-0"
      : size === "compact"
        ? "min-h-11 px-3"
        : "min-h-11 px-4";
  switch (variant) {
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
  if (variant === "primary") return `${font} text-primary-foreground`;
  if (variant === "danger") return `${font} text-destructive-foreground`;
  return `${font} text-foreground`;
}

function buttonIconTone(variant: ButtonVariant): IconTone {
  if (variant === "danger") return "destructive-foreground";
  return variant === "primary" ? "onPrimary" : "default";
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
            size={size() === "compact" ? 16 : 18}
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

export function Card(props: {
  variant?: "card" | "subtle";
  class?: string;
  testID?: string;
  children?: JSX.Element;
}) {
  const cls = () =>
    (props.variant ?? "card") === "subtle"
      ? "rounded-(--radius) bg-subtle p-3.5"
      : "rounded-(--radius-card) border border-border bg-card p-4";
  return (
    <View testID={props.testID} class={`${cls()} ${props.class ?? ""}`}>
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
  const box = () => {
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
  const ink = () => {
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
  const dot = () => {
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
    <View class={`flex-row items-center gap-1.5 rounded-full px-2.5 py-1 ${box()} ${props.class ?? ""}`}>
      <If when={props.dot}>
        <View class={`h-2 w-2 rounded-full ${dot()}`} />
      </If>
      <Text class={`text-xs font-medium tabular-nums ${ink()}`}>{props.label}</Text>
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
  const box = () => {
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
  const heading = () => {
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
      class={`gap-2 rounded-(--radius) p-3.5 ${box()} ${props.class ?? ""}`}
    >
      <If when={props.title}>
        <Text class={`text-sm font-semibold ${heading()}`}>{props.title}</Text>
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
      trackClass="h-7 w-12 rounded-full bg-subtle border border-line p-0.5 transition-colors duration-150 checked:bg-primary checked:border-primary disabled:opacity-45"
      thumbClass="h-5.5 w-5.5 rounded-full bg-card transition-transform duration-150 checked:bg-primary-foreground"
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
  const hint = signal<ViewRef>();
  const msg = () => props.error ?? props.help;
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
        accessibilityDescribedBy={msg() ? hint() ?? null : null}
        keyboardType={props.keyboardType}
        returnKeyType={props.returnKeyType}
        onChange={({ value }) => props.onChange(value)}
        onSubmit={() => props.onSubmit?.()}
        class={`h-11 rounded-(--radius) border bg-card px-3.5 text-sm text-foreground ${
          props.error ? "border-destructive" : "border-input focus-visible:border-ring"
        }`}
      />
      <If when={msg()}>
        <Text
          ref={hint}
          class={`text-xs ${props.error ? "text-destructive" : "text-muted-foreground"}`}
        >
          {msg()}
        </Text>
      </If>
    </View>
  );
}

export function AppSheet(props: {
  open: boolean;
  title: string;
  closeLabel: string;
  testID?: string;
  onOpenChange: (open: boolean) => void;
  children?: JSX.Element;
}) {
  return (
    <BaseSheet
      open={props.open}
      onOpenChange={(e) => props.onOpenChange(e.open)}
      side="bottom"
      closeOnSwipe
      grabber
      grabberClass="mx-auto mt-2 h-1 w-10 rounded-full bg-strong"
      backdropClass="bg-black/45"
      popupClass="max-h-[85%] rounded-t-(--radius-card) border-t border-border bg-background pb-[env(safe-area-inset-bottom)]"
    >
      <View testID={props.testID}>
        <View class="flex-row items-center justify-between gap-3 border-b border-line px-4 py-3">
          <Text role="header" class="text-base font-semibold text-foreground">
            {props.title}
          </Text>
          <Button
            variant="ghost"
            size="icon"
            icon="x"
            accessibilityLabel={props.closeLabel}
            onPress={() => props.onOpenChange(false)}
          />
        </View>
        <View class="gap-3 p-4">{props.children}</View>
      </View>
    </BaseSheet>
  );
}

export function DisplayMiniature(props: {
  width: number;
  height: number;
  active?: boolean;
}) {
  return (
    <Canvas
      style={{ width: 64, height: 42, pointerEvents: "none" }}
      draw={(cx, { width: cw, height: ch }) => {
        const aspect = props.width > 0 && props.height > 0 ? props.width / props.height : 16 / 9;
        const clamped = Math.max(1.2, Math.min(2.4, aspect));
        const maxW = cw - 8;
        const maxH = ch - 12;
        let rectW = maxW;
        let rectH = rectW / clamped;
        if (rectH > maxH) {
          rectH = maxH;
          rectW = rectH * clamped;
        }
        const x = (cw - rectW) / 2;
        const y = (maxH - rectH) / 2 + 2;

        cx.strokeStyle = props.active ? token("live") : token("muted-foreground");
        cx.lineWidth = 1.7;
        cx.beginPath();
        cx.roundRect(x, y, rectW, rectH, 3.5);
        cx.stroke();

        const midX = cw / 2;
        const neckTop = y + rectH;
        const baseY = ch - 3;
        cx.beginPath();
        cx.moveTo(midX, neckTop);
        cx.lineTo(midX, baseY);
        cx.moveTo(midX - 10, baseY);
        cx.lineTo(midX + 10, baseY);
        cx.stroke();
      }}
    />
  );
}
