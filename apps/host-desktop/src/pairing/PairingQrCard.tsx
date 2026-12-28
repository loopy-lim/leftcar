import { Check, Clock, Copy, KeyRound, QrCode, RefreshCw } from "lucide-react";
import type { TranslationSchema } from "@leftcar/ui-tokens";
import { Text, View } from "react-native-web";
import { Button } from "../ui/primitives";
import { body, caption, code, muted, row } from "../ui/nativeStyles";
import { NativeAction } from "../ui/NativeAction";
export interface ActivePairingSession {
  offerId: string;
  qrDataUrl: string;
  code: string;
  expiresAt: number;
  durationMs: number;
}
function formatCountdown(remainingMs: number): string {
  const total = Math.max(0, Math.ceil(remainingMs / 1000));
  return `${String(Math.floor(total / 60)).padStart(2, "0")}:${String(total % 60).padStart(2, "0")}`;
}
interface PairingQrCardProps {
  session: ActivePairingSession | null;
  expired: boolean;
  starting: boolean;
  cancelling?: boolean;
  remainingMs: number;
  progressPercent: number;
  copiedCode: boolean;
  t: TranslationSchema;
  onStartPairing: () => void;
  onCancelPairing: () => void;
  onCopyCode: () => void;
}
function PairingIdleCard({
  expired,
  starting,
  cancelling = false,
  t,
  onStartPairing,
}: Pick<
  PairingQrCardProps,
  "expired" | "starting" | "cancelling" | "t" | "onStartPairing"
>) {
  const Icon = expired ? Clock : QrCode;
  // The panel around it is already the one outlined surface; content sits directly on it.
  return (
    <View style={{ alignItems: "center", gap: 12, paddingVertical: 16 }}>
      <Icon size={24} className="text-muted-foreground" />
      {expired && (
        <Text style={[body, { fontSize: 16, lineHeight: 22, textAlign: "center" }]}>{t.host.pairingExpiredTitle}</Text>
      )}
      <Text style={[muted, { width: "100%", maxWidth: 384, textAlign: "center" }]}>
        {expired ? t.host.pairingExpiredSub : t.host.idleHint}
      </Text>
      <NativeAction
        busy={starting}
        disabled={cancelling}
        onPress={onStartPairing}
        icon={expired ? <RefreshCw size={16} color="var(--ui-primary-foreground)" /> : <KeyRound size={16} color="var(--ui-primary-foreground)" />}
        label={starting ? t.host.pairingStarting : expired ? t.host.regenerateCode : t.host.btnCreatePairing}
      />
    </View>
  );
}
function ActivePairingCard({
  session,
  starting,
  cancelling = false,
  remainingMs,
  progressPercent,
  copiedCode,
  t,
  onStartPairing,
  onCancelPairing,
  onCopyCode,
}: Omit<PairingQrCardProps, "session" | "expired"> & {
  session: ActivePairingSession;
}) {
  return (
    <View style={{ alignItems: "center", gap: 12 }}>
      <View style={{ borderRadius: 8, backgroundColor: "var(--ui-qr)", padding: 8 }}>
        <img
          src={session.qrDataUrl}
          alt={t.host.pairingQrScanHint}
          width={190}
          height={190}
          className="block"
        />
      </View>
      <View style={[row, { maxWidth: "100%", justifyContent: "center", borderRadius: 8,
        backgroundColor: "var(--ui-subtle)", paddingHorizontal: 12, paddingVertical: 4 }]}>
        <Text style={caption}>
          {t.host.pairingCodeLabel}
        </Text>
        <Text
          style={[code, { color: "var(--ui-ink)", fontSize: 22, lineHeight: 28, letterSpacing: 2.2 }]}
          aria-label={`${t.host.pairingCodeLabel}: ${session.code.split("").join(" ")}`}
        >
          {session.code.replace(/(\d{3})(\d{3})/, "$1 $2")}
        </Text>
        <Button
          variant="ghost"
          size="compact"
          onClick={onCopyCode}
          aria-label={t.host.copyCode}
        >
          {copiedCode ? <Check size={16} /> : <Copy size={16} />}
          {copiedCode ? t.host.copied : t.host.copyCode}
        </Button>
        <span className="sr-only" role="status">
          {copiedCode ? t.host.copied : ""}
        </span>
      </View>
      <Text style={[caption, { textAlign: "center" }]}>{t.host.pairingQrScanHint}</Text>
      <View style={{ width: "100%", maxWidth: 224, gap: 8 }}>
        <View style={[row, { justifyContent: "center", gap: 4 }]}>
          <Clock size={16} color="var(--ui-muted-foreground)" aria-hidden="true" />
          <Text style={code}>{t.host.remainingTime} {formatCountdown(remainingMs)}</Text>
        </View>
        <View style={{ height: 4, overflow: "hidden", borderRadius: 6, backgroundColor: "var(--ui-line)" }} aria-hidden={true}>
          <View style={{ height: "100%", backgroundColor: "var(--ui-ink)", width: `${progressPercent}%` }} />
        </View>
      </View>
      <View style={[row, { justifyContent: "center" }]}>
        <Button
          variant="secondary"
          size="compact"
          busy={starting}
          disabled={cancelling}
          onClick={onStartPairing}
        >
          <RefreshCw size={16} />
          {starting ? t.host.pairingStarting : t.host.pairingNewCode}
        </Button>
        <Button
          variant="ghost"
          size="compact"
          busy={cancelling}
          disabled={starting}
          onClick={onCancelPairing}
        >
          {cancelling ? t.host.remoteInputProcessing : t.host.pairingCancel}
        </Button>
      </View>
    </View>
  );
}
export default function PairingQrCard(props: PairingQrCardProps) {
  if (!props.session || props.expired) return <PairingIdleCard {...props} />;
  return <ActivePairingCard {...props} session={props.session} />;
}
