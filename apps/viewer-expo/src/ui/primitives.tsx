import {
  createContext,
  forwardRef,
  useContext,
  useMemo,
  type ComponentProps,
  type ReactNode,
  type Ref,
} from "react";
import {
  ActivityIndicator,
  TextInput,
  View,
  useWindowDimensions,
  type Insets,
  type PressableProps,
  type StyleProp,
  type TextInputProps,
  type TextProps,
  type TextStyle,
  type ViewProps,
} from "react-native";
import {
  actionLabelVariants,
  actionVariants,
  cn,
  inputVariants,
  noticeVariants,
  surfaceVariants,
  textVariants,
  typography,
  TEXT_VARIANT_TYPE_ROLES,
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
  Separator,
  Switch as UniKitSwitch,
} from "@unikit-bridge/ui";
import {
  Platform,
  Text as UniKitText,
  View as UniKitView,
  type BridgeKeyEvent,
  type BridgeRole,
  type BridgeStyle,
  type BridgeTextInputRef,
  type TextInputProps as BridgeTextInputProps,
} from "@unikit-bridge/ui/primitives";
import type { LucideIcon } from "lucide-react-native";
import { useAppTheme } from "../theme";
import { panelDensityScale } from "../panel-density";
import { SafeAreaView } from "react-native-safe-area-context";
import { withUniwind } from "uniwind";

// The Fabric safe-area component is not a core React Native style target.
const StyledSafeArea = withUniwind(SafeAreaView);

/**
 * 패널 밀도 배율(XR 리뷰 §B). 72ff990에서 유틸리티 클래스 전환으로 스타일
 * 객체 변환(applyPanelDensity) 호출이 사라진 것을 이 계층에서 복원한다 —
 * SafeArea가 화면 폭으로 배율을 정해 내려보내고, 텍스트 프리미티브가
 * 변형별 토큰 크기에 배율을 곱한다. 네이티브 HUD(StreamPanelDensity.kt)와
 * 같은 곡선(panel-density.ts)을 쓴다.
 */
const PanelDensityContext = createContext(1);

export function PanelDensityProvider({ children }: { children: ReactNode }) {
  const { width } = useWindowDimensions();
  const scale = panelDensityScale(width);
  return (
    <PanelDensityContext.Provider value={scale}>
      {children}
    </PanelDensityContext.Provider>
  );
}

const BASE_TEXT_VARIANT = "body" as const;

const UNIKIT_VARIANT_MAP = {
  primary: "default",
  secondary: "secondary",
  ghost: "ghost",
  danger: "destructive",
} as const;

const UNIKIT_SIZE_MAP = {
  default: "default",
  compact: "sm",
  icon: "icon",
} as const;

const KEYBOARD_TO_INPUT_MODE: Partial<
  Record<
    NonNullable<TextInputProps["keyboardType"]>,
    BridgeTextInputProps["inputMode"]
  >
> = {
  "number-pad": "numeric",
  numeric: "numeric",
  "email-address": "email",
  "phone-pad": "tel",
  url: "url",
  "decimal-pad": "decimal",
};

function flattenStyle(style: unknown): BridgeStyle | undefined {
  if (!style || typeof style === "function") return undefined;
  const flattened = Array.isArray(style)
    ? Object.assign({}, ...style.filter(Boolean))
    : style;
  return flattened as BridgeStyle;
}

function normalizeHitSlop(
  hitSlop: number | Insets | null | undefined,
): number | { top: number; bottom: number; left: number; right: number } | undefined {
  if (typeof hitSlop === "number") return hitSlop;
  if (!hitSlop) return undefined;
  return {
    top: hitSlop.top ?? 0,
    bottom: hitSlop.bottom ?? 0,
    left: hitSlop.left ?? 0,
    right: hitSlop.right ?? 0,
  };
}

function resolveInputMode(
  inputMode: TextInputProps["inputMode"],
  keyboardType: TextInputProps["keyboardType"],
): BridgeTextInputProps["inputMode"] {
  if (inputMode && inputMode !== "none") return inputMode;
  return keyboardType ? KEYBOARD_TO_INPUT_MODE[keyboardType] : undefined;
}

function wrapCallback<T extends unknown[]>(
  fn: ((...args: T) => void) | null | undefined,
): (() => void) | undefined {
  return fn ? () => fn(...([] as unknown as T)) : undefined;
}

function buildFieldExtraProps({
  mutedColor,
  keyboardType,
  returnKeyType,
  autoCapitalize,
  autoCorrect,
  onSubmitEditing,
  rest,
}: {
  mutedColor: TextInputProps["placeholderTextColor"];
  keyboardType: TextInputProps["keyboardType"];
  returnKeyType: TextInputProps["returnKeyType"];
  autoCapitalize: TextInputProps["autoCapitalize"];
  autoCorrect: TextInputProps["autoCorrect"];
  onSubmitEditing: TextInputProps["onSubmitEditing"];
  rest: Record<string, unknown>;
}): Record<string, unknown> {
  if (Platform.OS === "web") {
    if (!onSubmitEditing) return {};
    return {
      onKeyDown: (event: BridgeKeyEvent) => {
        if (event.key === "Enter") onSubmitEditing({} as never);
      },
    };
  }
  return {
    ...rest,
    placeholderTextColor: mutedColor,
    ...(keyboardType !== undefined ? { keyboardType } : {}),
    ...(returnKeyType !== undefined ? { returnKeyType } : {}),
    ...(autoCapitalize !== undefined ? { autoCapitalize } : {}),
    ...(autoCorrect !== undefined ? { autoCorrect } : {}),
    ...(onSubmitEditing !== undefined ? { onSubmitEditing } : {}),
  };
}

/** 변형의 토큰 크기에 밀도 배율을 곱한 인라인 스타일. 배율 1이면 원본이다. */
function useScaledTextStyle(
  variant: TextVariantProps["variant"],
  style?: StyleProp<TextStyle>,
): BridgeStyle | undefined {
  const scale = useContext(PanelDensityContext);
  return useMemo(() => {
    const flattened = flattenStyle(style);
    if (scale === 1) return flattened;
    const role = TEXT_VARIANT_TYPE_ROLES[variant ?? BASE_TEXT_VARIANT];
    const lineHeight = Math.round(typography.lineHeight[role] * scale);
    return {
      ...flattened,
      fontSize: Math.round(typography.fontSize[role] * scale),
      lineHeight: Platform.OS === "web" ? `${lineHeight}px` : lineHeight,
    };
  }, [scale, style, variant]);
}

export function SafeArea(props: ComponentProps<typeof StyledSafeArea>) {
  // 화면 진입점에서 패널 밀도를 한 번 정의한다 — 4개 화면(index/catalog/
  // host/pairing)이 전부 SafeArea를 쓰므로 여기만 고치면 XR 대형 패널의
  // 폰 정체감(§B)이 함께 풀린다.
  return (
    <PanelDensityProvider>
      <StyledSafeArea {...props} />
    </PanelDensityProvider>
  );
}

type ActionProps = PressableProps & ActionVariantProps & {
  label: string;
  icon?: LucideIcon;
  className?: string;
  busy?: boolean;
  descriptionId?: string;
};

export function VisualIcon({ icon: Icon, color, size = 20 }: { icon: LucideIcon; color?: string; size?: number }) {
  const { colors } = useAppTheme();
  return (
    <View accessibilityElementsHidden importantForAccessibility="no-hide-descendants" className="shrink-0">
      <Icon color={color ?? colors.textMuted} size={size} />
    </View>
  );
}

export function Action({
  label,
  icon,
  variant,
  size,
  busy = false,
  disabled = false,
  accessibilityState,
  accessibilityRole = "button",
  accessibilityLabel,
  accessibilityHint,
  descriptionId,
  className,
  children,
  onPress,
  onLongPress,
  onFocus,
  onBlur,
  nativeID,
  testID,
  hitSlop,
  style,
}: ActionProps) {
  const blocked = disabled || busy;
  const unikitVariant = UNIKIT_VARIANT_MAP[variant ?? "primary"];
  const unikitSize = UNIKIT_SIZE_MAP[size ?? "default"];
  const webButton = Platform.OS === "web" && accessibilityRole === "button";
  const nativeHint = Platform.OS === "web" ? {} : { accessibilityHint };
  const extraChildren =
    typeof children === "function" ? children({ pressed: false }) : children;

  return (
    <UniKitButton
      variant={unikitVariant}
      size={unikitSize}
      nativeID={nativeID}
      testID={testID}
      accessibilityRole={accessibilityRole as BridgeRole}
      accessibilityLabel={accessibilityLabel ?? label}
      {...nativeHint}
      aria-describedby={descriptionId}
      aria-disabled={blocked}
      aria-busy={busy || accessibilityState?.busy || undefined}
      aria-checked={accessibilityState?.checked}
      aria-pressed={webButton ? accessibilityState?.selected : undefined}
      aria-selected={webButton ? undefined : accessibilityState?.selected}
      aria-expanded={accessibilityState?.expanded}
      disabled={blocked}
      hitSlop={normalizeHitSlop(hitSlop)}
      onPress={wrapCallback(onPress)}
      onLongPress={wrapCallback(onLongPress)}
      onFocus={wrapCallback(onFocus)}
      onBlur={wrapCallback(onBlur)}
      style={flattenStyle(style)}
      className={cn(
        actionVariants({ variant, size, disabled: blocked, target: "touch" }),
        size !== "icon" && "h-auto",
        "web:transition-colors focus:outline-2 focus:outline-offset-2 focus:outline-focus web:focus:outline-solid web:focus:outline-2 web:focus:outline-offset-2 web:focus:outline-focus",
        className,
      )}
    >
      <ActionContent label={label} variant={variant} size={size} icon={icon} busy={busy} disabled={blocked} />
      {extraChildren}
    </UniKitButton>
  );
}

function ActionContent({ label, variant = "primary", size, icon, busy, disabled }: Pick<ActionProps, "label" | "variant" | "size" | "icon" | "busy" | "disabled">) {
  const { colors } = useAppTheme();
  const iconOnly = Boolean(icon && size === "icon");
  const foreground = variant === "primary" ? colors.btnPrimaryText : colors.textPrimary;
  return (
    <>
      {busy ? <ActivityIndicator size="small" color={colors.textMuted} /> : icon && (
        <VisualIcon icon={icon} size={iconOnly ? 18 : 16} color={disabled ? colors.textMuted : foreground} />
      )}
      {!iconOnly && (
        <ActionLabelText variant={variant} blocked={Boolean(disabled)} className="min-w-0 shrink text-center">
          {label}
        </ActionLabelText>
      )}
    </>
  );
}

/** 액션 라벨은 항상 body 크기다(actionLabelVariants 기본). 밀도 배율을 같이 적용한다. */
function ActionLabelText({
  variant,
  blocked,
  children,
  className,
}: {
  variant: ActionVariantProps["variant"];
  blocked: boolean;
  children: ReactNode;
  className?: string;
}) {
  const scaledStyle = useScaledTextStyle(BASE_TEXT_VARIANT, undefined);
  return (
    <UniKitText
      style={scaledStyle}
      className={cn(
        actionLabelVariants({ variant, disabled: blocked }),
        className,
      )}
    >
      {children}
    </UniKitText>
  );
}

export function Label({
  variant,
  tone,
  className,
  style,
  nativeID,
  testID,
  onPress,
  accessibilityRole,
  accessibilityLabel,
  accessibilityElementsHidden,
  importantForAccessibility,
  accessibilityLiveRegion,
  numberOfLines,
  selectable,
  children,
  ...rest
}: TextProps & TextVariantProps & { className?: string }) {
  // 인라인 스타일이 변형 클래스 뒤에 와야 밀도 배율이 이긴다.
  const scaledStyle = useScaledTextStyle(variant, style);
  const ariaHidden =
    accessibilityElementsHidden ||
    importantForAccessibility === "no-hide-descendants" ||
    undefined;
  const extraProps: Record<string, unknown> =
    Platform.OS === "web"
      ? {
          ...(accessibilityLiveRegion ? { "aria-live": accessibilityLiveRegion } : {}),
        }
      : {
          ...rest,
          ...(selectable !== undefined ? { selectable } : {}),
          ...(accessibilityLiveRegion !== undefined
            ? { accessibilityLiveRegion }
            : {}),
          ...(importantForAccessibility !== undefined
            ? { importantForAccessibility }
            : {}),
        };

  return (
    <UniKitText
      {...extraProps}
      nativeID={nativeID}
      testID={testID}
      onPress={wrapCallback(onPress)}
      accessibilityRole={accessibilityRole as BridgeRole | undefined}
      accessibilityLabel={accessibilityLabel}
      aria-hidden={ariaHidden}
      numberOfLines={numberOfLines}
      style={scaledStyle}
      className={cn(textVariants({ variant, tone }), className)}
    >
      {children}
    </UniKitText>
  );
}

type FieldProps = TextInputProps & { invalid?: boolean; className?: string; descriptionId?: string };

export const Field = forwardRef<TextInput, FieldProps>(function Field(
  {
    invalid = false,
    className,
    placeholderTextColor,
    style,
    nativeID,
    testID,
    value,
    defaultValue,
    placeholder,
    editable,
    onChangeText,
    accessibilityLabel,
    accessibilityLabelledBy,
    descriptionId,
    autoComplete,
    autoFocus,
    secureTextEntry,
    inputMode,
    keyboardType,
    multiline,
    maxLength,
    onFocus,
    onBlur,
    onSubmitEditing,
    returnKeyType,
    autoCapitalize,
    autoCorrect,
    ...rest
  },
  ref,
) {
  const { colors } = useAppTheme();
  const scaledStyle = useScaledTextStyle(BASE_TEXT_VARIANT, style);
  const extraProps = buildFieldExtraProps({
    mutedColor: placeholderTextColor ?? colors.textMuted,
    keyboardType,
    returnKeyType,
    autoCapitalize,
    autoCorrect,
    onSubmitEditing,
    rest,
  });

  return (
    <UniKitInput
      {...extraProps}
      ref={ref as unknown as Ref<BridgeTextInputRef>}
      nativeID={nativeID}
      testID={testID}
      value={value}
      defaultValue={defaultValue}
      placeholder={placeholder}
      editable={editable}
      onChangeText={onChangeText}
      accessibilityLabel={accessibilityLabel}
      accessibilityLabelledBy={
        Array.isArray(accessibilityLabelledBy)
          ? accessibilityLabelledBy.join(" ")
          : accessibilityLabelledBy
      }
      {...(autoComplete === undefined ? {} : { autoComplete })}
      autoFocus={autoFocus}
      secureTextEntry={secureTextEntry}
      inputMode={resolveInputMode(inputMode, keyboardType)}
      multiline={multiline}
      maxLength={maxLength}
      onFocus={wrapCallback(onFocus)}
      onBlur={wrapCallback(onBlur)}
      style={scaledStyle}
      aria-invalid={invalid || undefined}
      aria-describedby={descriptionId}
      className={cn(
        inputVariants({ invalid, target: "touch" }),
        "h-auto web:transition-colors focus:outline-2 focus:outline-offset-2 focus:outline-focus web:focus:outline-solid web:focus:outline-2 web:focus:outline-offset-2 web:focus:outline-focus",
        className,
      )}
    />
  );
});

export function Surface({
  variant,
  className,
  style,
  nativeID,
  testID,
  accessibilityRole,
  accessibilityLabel,
  pointerEvents,
  children,
  ...rest
}: ViewProps & SurfaceVariantProps & { className?: string }) {
  const resolvedStyle = flattenStyle(style);
  const resolvedClass = cn(surfaceVariants({ variant }), className);
  const extraProps: Record<string, unknown> =
    Platform.OS === "web" ? {} : rest;

  if (variant === "card") {
    return (
      <Card
        {...extraProps}
        nativeID={nativeID}
        testID={testID}
        accessibilityRole={accessibilityRole as BridgeRole | undefined}
        accessibilityLabel={accessibilityLabel}
        pointerEvents={pointerEvents}
        style={resolvedStyle}
        className={resolvedClass}
      >
        {children}
      </Card>
    );
  }
  return (
    <UniKitView
      {...extraProps}
      nativeID={nativeID}
      testID={testID}
      accessibilityRole={accessibilityRole as BridgeRole | undefined}
      accessibilityLabel={accessibilityLabel}
      pointerEvents={pointerEvents}
      style={resolvedStyle}
      className={resolvedClass}
    >
      {children}
    </UniKitView>
  );
}

export function Notice({
  tone = "info",
  className,
  style,
  nativeID,
  testID,
  accessibilityLabel,
  children,
  ...rest
}: ViewProps & { tone?: "info" | "error"; className?: string }) {
  const resolvedStyle = flattenStyle(style);
  const extraProps: Record<string, unknown> =
    Platform.OS === "web" ? {} : rest;
  return (
    <Alert
      {...extraProps}
      nativeID={nativeID}
      testID={testID}
      accessibilityLabel={accessibilityLabel}
      variant={tone === "error" ? "destructive" : "default"}
      accessibilityRole={tone === "error" ? "alert" : "status"}
      style={resolvedStyle}
      className={cn(noticeVariants({ tone }), className)}
    >
      <UniKitView className="gap-2">{children}</UniKitView>
    </Alert>
  );
}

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
  UniKitSwitch,
};
