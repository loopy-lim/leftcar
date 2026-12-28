import { useId, useState } from "react";
import KmConsentPanel from "./KmConsentPanel";
import { ChevronDown, Laptop, Smartphone } from "lucide-react";
import {
  cn,
  interpolate,
  type SupportedLanguage,
  type TranslationSchema,
} from "@leftcar/ui-tokens";
import type { PairedDevice } from "../paired-device-state";
import { Text, View } from "react-native-web";
import { body, caption, row } from "../ui/nativeStyles";
import { Button, Notice } from "../ui/primitives";
function formatPairedAt(pairedAt: string, language: SupportedLanguage): string {
  const secs = Number(pairedAt.replace(/^unix:/, ""));
  if (!Number.isFinite(secs) || secs <= 0) return pairedAt;
  return new Date(secs * 1000).toLocaleString(
    language === "ko" ? "ko-KR" : "en-US",
    { month: "numeric", day: "numeric", hour: "2-digit", minute: "2-digit" },
  );
}
function grantsSummary(
  grants: PairedDevice["source_grants"],
  t: TranslationSchema,
): string {
  const screens = grants.reviewRequired
    ? t.host.deviceGrantsPending
    : grants.sourceIds.length > 0
      ? interpolate(t.host.deviceGrantsScreens, {
          count: grants.sourceIds.length,
        })
      : t.host.deviceGrantsNone;
  return grants.input ? `${screens} · ${t.host.deviceGrantsInputOn}` : screens;
}
interface PairedDeviceRowProps {
  disabled?: boolean;
  device: PairedDevice;
  language: SupportedLanguage;
  t: TranslationSchema;
  revoking: string | null;
  approvingScreens: string | null;
  onRevoke: (deviceId: string) => void;
  onApproveScreens: (device: PairedDevice) => void;
}
export default function PairedDeviceRow({
  device,
  language,
  t,
  revoking,
  approvingScreens,
  disabled = false,
  onRevoke,
  onApproveScreens,
}: PairedDeviceRowProps) {
  const [showInputSharing, setShowInputSharing] = useState(false);
  const inputPanelId = useId();
  const isComputer =
    device.name.toLowerCase().includes("pc") ||
    device.name.toLowerCase().includes("mac");
  const busy = disabled || revoking !== null || approvingScreens !== null;
  return (
    <li className="flex flex-wrap items-center gap-3 p-4">
      <View style={{ flexDirection: "row", alignItems: "flex-start", flexGrow: 1, flexBasis: 144, gap: 12 }}>
        {isComputer ? (
          <Laptop size={20} className="shrink-0 text-muted-foreground" />
        ) : (
          <Smartphone size={20} className="shrink-0 text-muted-foreground" />
        )}
        <View style={{ flexShrink: 1, gap: 4 }}>
          <View style={[row, { alignItems: "baseline", columnGap: 12, rowGap: 4 }]}>
            <Text style={[body, { fontWeight: "600" }]}>{device.name}</Text>
            {device.connected && <Text style={caption}>{t.host.deviceLiveLabel}</Text>}
          </View>
          <Text style={caption}>{formatPairedAt(device.paired_at, language)}</Text>
          <Text style={caption}>{grantsSummary(device.source_grants, t)}</Text>
        </View>
      </View>
      <View style={[row, { maxWidth: "100%" }]}>
        <Button
          variant="secondary"
          size="compact"
          aria-expanded={showInputSharing}
          aria-controls={inputPanelId}
          onClick={() => setShowInputSharing((previous) => !previous)}
        >
          {t.km.title}
          <ChevronDown
            size={16}
            className={cn(showInputSharing && "rotate-180")}
          />
        </Button>
        {device.source_grants.reviewRequired && (
          <Button
            variant="secondary"
            size="compact"
            busy={approvingScreens === device.device_id}
            disabled={busy}
            onClick={() => onApproveScreens(device)}
            title={t.host.sourceReviewRequired}
            aria-label={`${device.name}: ${t.host.deviceGrantsApprove}`}
          >
            {approvingScreens === device.device_id
              ? t.host.remoteInputProcessing
              : t.host.deviceGrantsApprove}
          </Button>
        )}
        <Button
          variant="ghost"
          size="compact"
          className="-mr-2.5"
          busy={revoking === device.device_id || revoking === "all"}
          disabled={busy}
          onClick={() => onRevoke(device.device_id)}
          aria-label={`${device.name}: ${t.host.revoke}`}
        >
          {revoking === device.device_id || revoking === "all"
            ? t.host.revoking
            : t.host.revoke}
        </Button>
      </View>
      {device.source_grants.persistenceError && (
        <Notice tone="error" className="w-full">
          <Text style={[caption, { color: "inherit" }]}>{device.source_grants.persistenceError}</Text>
        </Notice>
      )}
      {showInputSharing && <div id={inputPanelId} className="w-full"><KmConsentPanel deviceId={device.device_id} t={t} /></div>}
    </li>
  );
}
